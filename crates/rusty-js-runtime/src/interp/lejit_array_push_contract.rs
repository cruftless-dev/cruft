
use super::bytecode_utils::{
    is_method_call_dispatch_op, next_pc_after, op_at_pc, region_has_method_call_named,
};
use super::lejit_entry_policy::{
    array_push_numeric_source_admission_descriptor_valid,
    array_push_numeric_source_admission_for_compiled, ArrayPushNumericSourceAdmissionDescriptor,
};
use super::lejit_frame_array_object_roots::frame_array_object_root_carrier;
use super::lejit_helper_bridge::{
    clear_current_frame_array_helper_context, set_current_frame_array_helper_context,
};
use super::lejit_osr_invoke_payload::osr_frame_array_from_snapshot;
use super::Runtime;
use crate::value::Value;
use rusty_js_bytecode::op::Op;

pub(super) enum ArrayPushInvokeDisposition {
    NotApplicable,
    Continue,
    PoisonCacheAndRefuse,
}

pub(super) struct NumericCopyLoopCountedPushPacket {
    pub(super) request: rusty_js_jit::ArrayPushIcLoopCompositionRequest,
    pub(super) source: ArrayPushNumericSourceAdmissionDescriptor,
    pub(super) source_root: Value,
    pub(super) destination_root: Value,
    pub(super) call_pc: usize,
    pub(super) pop_pc: usize,
}

pub(super) struct NumericCopyLoopFrameArrayProbeOutcome {
    pub(super) return_value: f64,
    pub(super) deopt: Option<rusty_js_jit::DeoptRecoveredState>,
    pub(super) normal_overlay: Option<NumericCopyLoopNormalReturnOverlay>,
    pub(super) destination_len_before: usize,
    pub(super) destination_len_after: usize,
    pub(super) changed_frame_slots: Vec<usize>,
    pub(super) root_slots: Vec<usize>,
}

#[derive(Debug, PartialEq)]
pub(super) struct NumericCopyLoopNormalReturnOverlay {
    pub(super) resume_pc: usize,
    pub(super) local_writes: Vec<(usize, Value)>,
}

pub(super) struct NumericCopyLoopCompactFrameContract {
    pub(super) writeback_slots: Vec<usize>,
    pub(super) continuation_pc: usize,
}

pub(super) fn numeric_copy_loop_compact_frame_contract(
    rt: &Runtime,
    locals: &[Value],
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<NumericCopyLoopCompactFrameContract> {
    let packet =
        numeric_copy_loop_counted_push_packet(rt, locals, bytecode, source_entry_pc, compiled)?;
    (source_end_pc > packet.pop_pc).then_some(NumericCopyLoopCompactFrameContract {
        writeback_slots: vec![usize::from(packet.request.induction_slot)],
        continuation_pc: source_end_pc,
    })
}

fn numeric_copy_loop_normal_return_overlay(
    packet: &NumericCopyLoopCountedPushPacket,
    generated_frame: &[f64],
    source_end_pc: usize,
) -> Option<NumericCopyLoopNormalReturnOverlay> {
    let induction_slot = usize::from(packet.request.induction_slot);
    let induction = *generated_frame.get(induction_slot)?;
    if source_end_pc <= packet.pop_pc
        || !induction.is_finite()
        || induction < 0.0
        || induction.fract() != 0.0
    {
        return None;
    }
    Some(NumericCopyLoopNormalReturnOverlay {
        resume_pc: source_end_pc,
        local_writes: vec![(induction_slot, Value::Number(induction))],
    })
}

pub(super) fn has_unproven_array_push_callmethod_contract(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    region_has_method_call_named(proto, bytecode, entry_pc, end_pc, "push")
}

pub(super) fn numeric_copy_loop_status_contract(
    rt: &Runtime,
    locals: &[Value],
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<(
    rusty_js_jit::ArrayPushIcLoopCompositionRequest,
    ArrayPushNumericSourceAdmissionDescriptor,
)> {
    let (request, descriptor) =
        array_push_numeric_source_admission_for_compiled(rt, locals, compiled)?;
    let site = compiled.deopt_sites.get(request.deopt_site_id as usize)?;
    let deopt_matches_request = matches!(
        site.reason,
        rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc,
            loop_head_pc,
            induction_slot,
            committed_prefix_count: 0,
        } if call_pc == request.push_call_pc
            && loop_head_pc == request.loop_head_pc
            && induction_slot == u32::from(request.induction_slot)
    );
    (compiled.array_push1_num_emit_count == 1
        && deopt_matches_request
        && site.resume_pc == request.loop_head_pc
        && site.stack_depth == 0
        && site.stack_slots.is_empty()
        && array_push_numeric_source_admission_descriptor_valid(rt, locals, descriptor))
    .then_some((request, descriptor))
}

pub(super) fn numeric_copy_loop_counted_push_packet(
    rt: &Runtime,
    locals: &[Value],
    bytecode: &[u8],
    source_entry_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<NumericCopyLoopCountedPushPacket> {
    let (request, source) = numeric_copy_loop_status_contract(rt, locals, compiled)?;

    if compiled.func.osr_scalar_arity().is_some()
        || compiled.func.osr_scalar_mixed_i64_arity().is_some()
        || !compiled.osr_scalar_payload_slots.is_empty()
        || !compiled.osr_scalar_i64_payload_slots.is_empty()
    {
        return None;
    }
    let source_root = locals.get(usize::from(request.source_slot))?.clone();
    let destination_root = locals.get(usize::from(request.destination_slot))?.clone();
    let Value::Object(destination_id) = destination_root else {
        return None;
    };
    let Value::Number(induction) = locals.get(usize::from(request.induction_slot))? else {
        return None;
    };
    if !induction.is_finite() || *induction < 0.0 || induction.fract() != 0.0 {
        return None;
    }
    let destination = rt.obj(destination_id);
    if !matches!(destination.internal_kind, crate::value::InternalKind::Array)
        || !destination.array_dense
        || destination.array_store_len() != *induction as usize
        || destination.virtual_array_length.is_some()
        || !compiled.osr_resume_mode
        || compiled.osr_storeback_slots != [usize::from(request.induction_slot)]
    {
        return None;
    }
    let call_pc = source_entry_pc.checked_add(request.push_call_pc as usize)?;
    let pop_pc = next_pc_after(bytecode, call_pc)?;
    (op_at_pc(bytecode, call_pc).is_some_and(is_method_call_dispatch_op)
        && op_at_pc(bytecode, pop_pc) == Some(Op::Pop))
    .then_some(NumericCopyLoopCountedPushPacket {
        request,
        source,
        source_root,
        destination_root,
        call_pc,
        pop_pc,
    })
}

pub(super) fn numeric_copy_loop_counted_push_packet_refusal_reason(
    rt: &Runtime,
    locals: &[Value],
    bytecode: &[u8],
    source_entry_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
) -> &'static str {
    let Some((request, _)) = numeric_copy_loop_status_contract(rt, locals, compiled) else {
        return "status-contract";
    };
    if compiled.func.osr_scalar_arity().is_some()
        || compiled.func.osr_scalar_mixed_i64_arity().is_some()
        || !compiled.osr_scalar_payload_slots.is_empty()
        || !compiled.osr_scalar_i64_payload_slots.is_empty()
    {
        return "not-frame-array-abi";
    }
    let Some(Value::Object(destination_id)) = locals.get(usize::from(request.destination_slot))
    else {
        return "destination-not-object";
    };
    let destination = rt.obj(*destination_id);
    if !matches!(destination.internal_kind, crate::value::InternalKind::Array) {
        return "destination-not-array";
    }
    if !destination.array_dense {
        return "destination-not-dense";
    }
    let Some(induction_value) = locals.get(usize::from(request.induction_slot)) else {
        return "induction-domain";
    };
    let induction = match induction_value {
        Value::Number(value) if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 => {
            *value as usize
        }
        _ => return "induction-domain",
    };
    if destination.array_store_len() != induction {
        return "destination-prefix-length";
    }
    if destination.virtual_array_length.is_some() {
        return "destination-virtual-length";
    }
    if !compiled.osr_resume_mode {
        return "resume-mode";
    }
    if compiled.osr_storeback_slots != [usize::from(request.induction_slot)] {
        return "storeback";
    }
    let Some(call_pc) = source_entry_pc.checked_add(request.push_call_pc as usize) else {
        return "call-coordinate-overflow";
    };
    let Some(pop_pc) = next_pc_after(bytecode, call_pc) else {
        return "call-coordinate";
    };
    if !op_at_pc(bytecode, call_pc).is_some_and(is_method_call_dispatch_op) {
        return "call-op";
    }
    if op_at_pc(bytecode, pop_pc) != Some(Op::Pop) {
        return "pop-op";
    }
    "packet-admitted"
}

pub(super) fn numeric_copy_loop_destination_prefix_state(
    rt: &Runtime,
    locals: &[Value],
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<(usize, Option<usize>)> {
    let request = compiled.array_push_ic_loop_composition_request?;
    let Value::Object(destination_id) = locals.get(usize::from(request.destination_slot))? else {
        return None;
    };
    let destination_len = rt.obj(*destination_id).array_store_len();
    let induction = match locals.get(usize::from(request.induction_slot))? {
        Value::Number(value) if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 => {
            Some(*value as usize)
        }
        _ => None,
    };
    Some((destination_len, induction))
}

pub(super) fn numeric_copy_loop_call_coordinate_state(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<(usize, Option<Op>, Vec<usize>)> {
    let request = compiled.array_push_ic_loop_composition_request?;
    let expected_call_pc = source_entry_pc.checked_add(request.push_call_pc as usize)?;
    let mut callmethod_pcs = Vec::new();
    let mut pc = source_entry_pc;
    while pc < source_end_pc {
        if op_at_pc(bytecode, pc).is_some_and(is_method_call_dispatch_op) {
            callmethod_pcs.push(pc);
        }
        let Some(next_pc) = next_pc_after(bytecode, pc) else {
            break;
        };
        if next_pc <= pc {
            break;
        }
        pc = next_pc;
    }
    Some((
        expected_call_pc,
        op_at_pc(bytecode, expected_call_pc),
        callmethod_pcs,
    ))
}

pub(super) fn probe_numeric_copy_loop_frame_array_once(
    rt: &mut Runtime,
    locals: &[Value],
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<NumericCopyLoopFrameArrayProbeOutcome> {
    let packet =
        numeric_copy_loop_counted_push_packet(rt, locals, bytecode, source_entry_pc, compiled)?;
    let Value::Object(destination_id) = packet.destination_root else {
        return None;
    };
    let destination_len_before = rt.obj(destination_id).array_store_len();
    let mut frame_array = osr_frame_array_from_snapshot(
        locals,
        &compiled.osr_snapshot_live_slots,
        locals.len(),
        proto.locals.len(),
        false,
        &[],
    );
    let before = frame_array.clone();
    let runtime_ptr = rt as *mut Runtime as usize;
    let proto_ptr = proto as *const _ as usize;
    let mut root_slots = [
        usize::from(packet.request.source_slot),
        usize::from(packet.request.destination_slot),
    ];
    root_slots.sort_unstable();
    let root_carrier = frame_array_object_root_carrier(rt, &root_slots, locals)?;
    rusty_js_jit::deopt::set_current_deopt_sites(&compiled.deopt_sites);
    rusty_js_jit::set_current_runtime(runtime_ptr);
    rusty_js_jit::set_current_proto(proto_ptr);
    let _ = rusty_js_jit::deopt::take_last_deopt();
    set_current_frame_array_helper_context(site_pc, source_entry_pc, source_end_pc);
    let return_value = compiled.func.call_osr(frame_array.as_mut_ptr());
    clear_current_frame_array_helper_context();
    rusty_js_jit::deopt::clear_current_deopt_sites();
    rusty_js_jit::clear_current_runtime();
    rusty_js_jit::clear_current_proto();
    let deopt = rusty_js_jit::deopt::take_last_deopt();
    let normal_overlay = deopt
        .is_none()
        .then(|| numeric_copy_loop_normal_return_overlay(&packet, &frame_array, source_end_pc))
        .flatten();
    let destination_len_after = rt.obj(destination_id).array_store_len();
    let changed_frame_slots = before
        .iter()
        .zip(&frame_array)
        .enumerate()
        .filter_map(|(slot, (before, after))| (before.to_bits() != after.to_bits()).then_some(slot))
        .collect();
    Some(NumericCopyLoopFrameArrayProbeOutcome {
        return_value,
        deopt,
        normal_overlay,
        destination_len_before,
        destination_len_after,
        changed_frame_slots,
        root_slots: root_carrier.slots,
    })
}

pub(super) fn numeric_copy_loop_invoke_disposition(
    rt: &Runtime,
    locals: &[Value],
    compiled: &rusty_js_jit::CompiledFn,
) -> ArrayPushInvokeDisposition {
    if compiled.array_push_ic_loop_composition_request.is_none() {
        ArrayPushInvokeDisposition::NotApplicable
    } else if numeric_copy_loop_status_contract(rt, locals, compiled).is_some() {
        ArrayPushInvokeDisposition::Continue
    } else {
        ArrayPushInvokeDisposition::PoisonCacheAndRefuse
    }
}

#[cfg(test)]
mod numeric_copy_loop_status_contract_tests {
    use super::*;
    use rusty_js_bytecode::compile_script_goal_with_url;
    use rusty_js_bytecode::constants::Constant;

    #[test]
    fn requires_matching_generated_arm_and_live_numeric_source() {
        let module = compile_script_goal_with_url(
            "function copy(src) { const dst = []; for (let i = 0; i < src.length; i++) dst.push(src[i]); return dst; }",
            "file://numeric-copy-loop-status-contract.js",
        )
        .expect("source should compile");
        let proto = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "copy" => Some(proto.clone()),
                Constant::LazyFunction(lazy) if lazy.metadata().display_name == "copy" => {
                    Some(lazy.proto_rc())
                }
                _ => None,
            })
            .expect("copy function should materialize");
        let mut compiled = rusty_js_jit::compile_function_osr(&proto)
            .expect("copy loop should compile its numeric status arm");
        let request = compiled
            .array_push_ic_loop_composition_request
            .expect("request should be published");
        assert!(compiled.func.osr_scalar_arity().is_none());
        assert!(compiled.func.osr_scalar_mixed_i64_arity().is_none());
        assert!(compiled.osr_scalar_payload_slots.is_empty());
        assert!(compiled.osr_scalar_i64_payload_slots.is_empty());
        let source_slot = usize::from(request.source_slot);
        let destination_slot = usize::from(request.destination_slot);
        let mut rt = Runtime::new();
        let mut source = crate::value::Object::new_array();
        source.array_dense = true;
        source.dense_elements = vec![Value::Number(1.0), Value::Number(2.0)];
        let source_id = rt.alloc_object(source);
        let mut destination = crate::value::Object::new_array();
        destination.array_dense = true;
        let destination_id = rt.alloc_object(destination);
        let induction_slot = usize::from(request.induction_slot);
        let mut locals =
            vec![Value::Undefined; source_slot.max(destination_slot).max(induction_slot) + 1];
        locals[source_slot] = Value::Object(source_id);
        locals[destination_slot] = Value::Object(destination_id);
        locals[induction_slot] = Value::Number(0.0);

        assert!(numeric_copy_loop_status_contract(&rt, &locals, &compiled).is_some());
        assert!(matches!(
            numeric_copy_loop_invoke_disposition(&rt, &locals, &compiled),
            ArrayPushInvokeDisposition::Continue
        ));
        assert!(
            numeric_copy_loop_counted_push_packet(&rt, &locals, &proto.bytecode, 0, &compiled,)
                .is_none(),
            "a full-function body without a sliced resume contract must refuse"
        );
        compiled.osr_resume_mode = true;
        compiled.osr_storeback_slots = vec![usize::from(request.induction_slot)];
        let packet =
            numeric_copy_loop_counted_push_packet(&rt, &locals, &proto.bytecode, 0, &compiled)
                .expect("a published FrameArray resume contract should admit the packet");
        assert_eq!(packet.request, request);
        assert_eq!(packet.source_root, Value::Object(source_id));
        assert_eq!(packet.destination_root, Value::Object(destination_id));
        assert_eq!(
            op_at_pc(&proto.bytecode, packet.call_pc),
            Some(Op::CallMethod)
        );
        assert_eq!(op_at_pc(&proto.bytecode, packet.pop_pc), Some(Op::Pop));
        assert!(is_method_call_dispatch_op(Op::CallMethod));
        assert!(is_method_call_dispatch_op(Op::CallMethodIcCached));
        assert!(!is_method_call_dispatch_op(Op::TailCallMethod));
        rt.obj_mut(source_id).dense_elements[0] = Value::Boolean(true);
        assert!(numeric_copy_loop_status_contract(&rt, &locals, &compiled).is_none());
        assert!(matches!(
            numeric_copy_loop_invoke_disposition(&rt, &locals, &compiled),
            ArrayPushInvokeDisposition::PoisonCacheAndRefuse
        ));
    }
}
