
use super::lejit_helper_bridge::{
    clear_current_frame_array_helper_context, set_current_frame_array_helper_context,
};
use super::lejit_mwor_frame_array_contract::{
    mwor_frame_array_call_packet, MworFrameArrayCallPacket, MworFrameArrayExit,
    MworPropertyWriteExitPhase,
};
use super::lejit_osr_invoke_payload::osr_frame_array_from_snapshot;
use super::lejit_osr_runtime_transactions::property_write_resume::{
    decode_property_write_resume, PropertyWriteResume, ResumeValue,
};
use super::lejit_value_domain::box_to_value;
use super::{Frame, Runtime};
use crate::value::Value;
use rusty_js_jit::deopt::{DeoptReason, DeoptRecoveredState};

#[derive(Debug)]
pub(super) enum MworFrameArrayTransactionPlan {
    NormalReturn {
        storeback_slots: Vec<usize>,
    },
    PrewriteReplay {
        resume: PropertyWriteResume,
    },
    PostwriteNoReplay {
        resume: PropertyWriteResume,
    },
    IntegerOverflow {
        resume_pc: usize,
        safe_i64_local_slots: Vec<u16>,
        safe_i64_stack_indices: Vec<u8>,
        object_stack_indices: Vec<u8>,
    },
}

#[derive(Debug, PartialEq)]
pub(super) struct MworFrameArrayOverflowSnapshotOverlay {
    pub(super) resume_pc: usize,
    pub(super) local_writes: Vec<(usize, Value)>,
    pub(super) stack: Vec<Value>,
}

#[derive(Debug, PartialEq)]
pub(super) struct MworFrameArrayNormalReturnOverlay {
    pub(super) resume_pc: usize,
    pub(super) local_writes: Vec<(usize, Value)>,
}

#[derive(Debug, PartialEq)]
pub(super) struct MworFrameArrayPropertyWriteOverlay {
    pub(super) resume_pc: usize,
    pub(super) local_writes: Vec<(usize, Value)>,
    pub(super) stack: Vec<Value>,
}

#[derive(Debug)]
pub(super) struct MworFrameArrayInvokeProbeOutcome {
    pub(super) return_value: f64,
    pub(super) deopt: Option<DeoptRecoveredState>,
    pub(super) plan: MworFrameArrayTransactionPlan,
    pub(super) generated_frame: Vec<f64>,
    pub(super) changed_frame_slots: Vec<usize>,
    pub(super) receiver_slot: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum MworFrameArrayExecutionOutcome {
    NormalReturn,
    PrewriteReplay,
    PostwriteNoReplay,
    IntegerOverflow,
}

#[derive(Debug, PartialEq, Eq)]
enum MworFrameArrayPreflightRefusal {
    NormalPlan,
    NormalStoreback,
    ExitSchema(MworFrameArrayExit),
    ExitPlan(MworFrameArrayExit),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn probe_mwor_frame_array_invoke_once(
    rt: &mut Runtime,
    snapshot: &[Value],
    source_bytecode: &[u8],
    generated_proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_entry_pc: usize,
    source_end_pc: usize,
    site_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<MworFrameArrayInvokeProbeOutcome> {
    let packet = mwor_frame_array_call_packet(rt, snapshot, compiled)?;
    let receiver_slot = packet.receiver_slot;
    let mut frame_array = osr_frame_array_from_snapshot(
        snapshot,
        &compiled.osr_snapshot_live_slots,
        snapshot.len(),
        generated_proto.locals.len(),
        false,
        &[],
    );
    if let Err(refusal) = mwor_frame_array_transaction_preflight(
        &packet,
        snapshot,
        source_bytecode,
        &generated_proto.bytecode,
        source_entry_pc,
        source_end_pc,
        compiled,
        frame_array.len(),
    ) {
        if std::env::var_os("CRUFT_OSR_TRACE").is_some() {
            eprintln!(
                "[lejit-mwor-framearray-preflight] site={site_pc} entry={source_entry_pc} end={source_end_pc} refusal={refusal:?}"
            );
        }
        return None;
    }
    let before = frame_array.clone();
    let runtime_ptr = rt as *mut Runtime as usize;
    let proto_ptr = generated_proto as *const _ as usize;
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
    let plan = mwor_frame_array_transaction_plan(
        &packet,
        source_bytecode,
        &generated_proto.bytecode,
        source_entry_pc,
        source_end_pc,
        compiled,
        deopt.as_ref(),
        snapshot.len(),
    )?;
    let changed_frame_slots = before
        .iter()
        .zip(&frame_array)
        .enumerate()
        .filter_map(|(slot, (before, after))| (before.to_bits() != after.to_bits()).then_some(slot))
        .collect();
    Some(MworFrameArrayInvokeProbeOutcome {
        return_value,
        deopt,
        plan,
        generated_frame: frame_array,
        changed_frame_slots,
        receiver_slot,
    })
}

#[allow(clippy::too_many_arguments)]
fn mwor_frame_array_transaction_preflight(
    packet: &MworFrameArrayCallPacket,
    snapshot: &[Value],
    source: &[u8],
    generated: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    func: &rusty_js_jit::CompiledFn,
    generated_frame_len: usize,
) -> Result<(), MworFrameArrayPreflightRefusal> {
    let normal = mwor_frame_array_transaction_plan(
        packet,
        source,
        generated,
        source_entry_pc,
        source_end_pc,
        func,
        None,
        snapshot.len(),
    )
    .ok_or(MworFrameArrayPreflightRefusal::NormalPlan)?;
    mwor_frame_array_normal_return_preflight(&normal, snapshot.len(), generated_frame_len)
        .ok_or(MworFrameArrayPreflightRefusal::NormalStoreback)?;

    for exit in &packet.exits {
        let state = mwor_frame_array_preflight_state(exit, &func.deopt_sites)
            .ok_or(MworFrameArrayPreflightRefusal::ExitSchema(*exit))?;
        mwor_frame_array_transaction_plan(
            packet,
            source,
            generated,
            source_entry_pc,
            source_end_pc,
            func,
            Some(&state),
            snapshot.len(),
        )
        .ok_or(MworFrameArrayPreflightRefusal::ExitPlan(*exit))?;
    }
    Ok(())
}

fn mwor_frame_array_normal_return_preflight(
    plan: &MworFrameArrayTransactionPlan,
    snapshot_len: usize,
    generated_frame_len: usize,
) -> Option<()> {
    let MworFrameArrayTransactionPlan::NormalReturn { storeback_slots } = plan else {
        return None;
    };
    (storeback_slots
        .iter()
        .all(|slot| *slot < snapshot_len && *slot < generated_frame_len)
        && storeback_slots.iter().enumerate().all(|(index, slot)| {
            storeback_slots[..index]
                .iter()
                .all(|previous| previous != slot)
        }))
    .then_some(())
}

fn mwor_frame_array_preflight_state(
    exit: &MworFrameArrayExit,
    sites: &[rusty_js_jit::deopt::DeoptSite],
) -> Option<DeoptRecoveredState> {
    let matching = sites
        .iter()
        .filter(|site| mwor_exit_matches_site(exit, site))
        .collect::<Vec<_>>();
    let [site] = matching.as_slice() else {
        return None;
    };
    Some(DeoptRecoveredState {
        reason: site.reason.clone(),
        resume_pc: site.resume_pc,
        local_values: site
            .live_locals
            .iter()
            .map(|local| (local.interp_slot, 0))
            .collect(),
        stack_values: (0..site.stack_depth)
            .map(|slot| (u16::from(slot), 0))
            .collect(),
    })
}

fn mwor_exit_matches_site(
    exit: &MworFrameArrayExit,
    site: &rusty_js_jit::deopt::DeoptSite,
) -> bool {
    match exit {
        MworFrameArrayExit::PropertyWrite { resume_pc, .. } => {
            matches!(site.reason, DeoptReason::RuntimeHelperBailout { .. })
                && site.resume_pc == *resume_pc
        }
        MworFrameArrayExit::IntegerOverflow { resume_pc } => {
            matches!(site.reason, DeoptReason::IntegerOverflow { .. })
                && site.resume_pc == *resume_pc
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_mwor_frame_array_transaction(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    generated_proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_entry_pc: usize,
    source_end_pc: usize,
    normal_return_pc: usize,
    site_pc: usize,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<MworFrameArrayExecutionOutcome> {
    if !frame.operand_stack.is_empty() {
        return None;
    }
    let snapshot = (0..frame.locals.len())
        .map(|slot| frame.read_local(slot))
        .collect::<Vec<_>>();
    let outcome = probe_mwor_frame_array_invoke_once(
        rt,
        &snapshot,
        frame.bytecode,
        generated_proto,
        source_entry_pc,
        source_end_pc,
        site_pc,
        compiled,
    )?;
    match &outcome.plan {
        MworFrameArrayTransactionPlan::NormalReturn { .. } => {
            let overlay = mwor_frame_array_normal_return_overlay(
                &outcome.plan,
                &snapshot,
                &outcome.generated_frame,
                normal_return_pc,
            )?;
            apply_mwor_frame_array_overlay_to_frame(
                &overlay.local_writes,
                &[],
                overlay.resume_pc,
                frame,
            )
            .then_some(MworFrameArrayExecutionOutcome::NormalReturn)
        }
        MworFrameArrayTransactionPlan::PrewriteReplay { .. }
        | MworFrameArrayTransactionPlan::PostwriteNoReplay { .. } => {
            let overlay = mwor_frame_array_property_write_overlay(&outcome.plan, &snapshot)?;
            let disposition = match outcome.plan {
                MworFrameArrayTransactionPlan::PrewriteReplay { .. } => {
                    MworFrameArrayExecutionOutcome::PrewriteReplay
                }
                MworFrameArrayTransactionPlan::PostwriteNoReplay { .. } => {
                    MworFrameArrayExecutionOutcome::PostwriteNoReplay
                }
                _ => unreachable!("property-write plans were matched above"),
            };
            apply_mwor_frame_array_overlay_to_frame(
                &overlay.local_writes,
                &overlay.stack,
                overlay.resume_pc,
                frame,
            )
            .then_some(disposition)
        }
        MworFrameArrayTransactionPlan::IntegerOverflow { .. } => {
            let state = outcome.deopt.as_ref()?;
            let overlay = mwor_frame_array_overflow_snapshot_overlay(
                &outcome.plan,
                state,
                &snapshot,
                outcome.receiver_slot,
            )?;
            apply_mwor_frame_array_overlay_to_frame(
                &overlay.local_writes,
                &overlay.stack,
                overlay.resume_pc,
                frame,
            )
            .then_some(MworFrameArrayExecutionOutcome::IntegerOverflow)
        }
    }
}

fn apply_mwor_frame_array_overlay_to_frame(
    local_writes: &[(usize, Value)],
    stack: &[Value],
    resume_pc: usize,
    frame: &mut Frame<'_>,
) -> bool {
    if !frame.operand_stack.is_empty()
        || local_writes
            .iter()
            .any(|(slot, _)| *slot >= frame.locals.len())
        || local_writes.iter().enumerate().any(|(index, (slot, _))| {
            local_writes[..index]
                .iter()
                .any(|(previous, _)| previous == slot)
        })
    {
        return false;
    }
    for (slot, value) in local_writes {
        frame.write_local(*slot, value.clone());
    }
    frame.operand_stack.extend(stack.iter().cloned());
    frame.pc = resume_pc;
    true
}

pub(super) fn mwor_frame_array_property_write_overlay(
    plan: &MworFrameArrayTransactionPlan,
    snapshot: &[Value],
) -> Option<MworFrameArrayPropertyWriteOverlay> {
    let resume = match plan {
        MworFrameArrayTransactionPlan::PrewriteReplay { resume }
        | MworFrameArrayTransactionPlan::PostwriteNoReplay { resume } => resume,
        _ => return None,
    };
    let local_writes = resume
        .locals
        .iter()
        .map(|(slot, value)| Some((*slot, mwor_resume_value_from_snapshot(value, snapshot)?)))
        .collect::<Option<Vec<_>>>()?;
    if local_writes.iter().enumerate().any(|(index, (slot, _))| {
        local_writes[..index]
            .iter()
            .any(|(previous, _)| previous == slot)
    }) {
        return None;
    }
    let stack = resume
        .stack
        .iter()
        .map(|value| mwor_resume_value_from_snapshot(value, snapshot))
        .collect::<Option<Vec<_>>>()?;
    match plan {
        MworFrameArrayTransactionPlan::PrewriteReplay { .. } if stack.len() == 2 => {}
        MworFrameArrayTransactionPlan::PostwriteNoReplay { .. } if stack.is_empty() => {}
        _ => return None,
    }
    Some(MworFrameArrayPropertyWriteOverlay {
        resume_pc: resume.pc,
        local_writes,
        stack,
    })
}

fn mwor_resume_value_from_snapshot(value: &ResumeValue, snapshot: &[Value]) -> Option<Value> {
    match value {
        ResumeValue::Number(value) => Some(Value::Number(*value)),
        ResumeValue::Object(raw) => {
            let object = rusty_js_gc::ObjectId(u32::try_from(*raw).ok()?);
            snapshot
                .iter()
                .find(|value| matches!(value, Value::Object(id) if *id == object))
                .cloned()
        }
    }
}

pub(super) fn apply_mwor_frame_array_property_write_overlay(
    overlay: &MworFrameArrayPropertyWriteOverlay,
    locals: &mut [Value],
    operand_stack: &mut Vec<Value>,
    pc: &mut usize,
) -> bool {
    if !operand_stack.is_empty()
        || overlay
            .local_writes
            .iter()
            .any(|(slot, _)| *slot >= locals.len())
        || overlay
            .local_writes
            .iter()
            .enumerate()
            .any(|(index, (slot, _))| {
                overlay.local_writes[..index]
                    .iter()
                    .any(|(previous, _)| previous == slot)
            })
    {
        return false;
    }
    for (slot, value) in &overlay.local_writes {
        locals[*slot] = value.clone();
    }
    operand_stack.extend(overlay.stack.iter().cloned());
    *pc = overlay.resume_pc;
    true
}

pub(super) fn mwor_frame_array_normal_return_overlay(
    plan: &MworFrameArrayTransactionPlan,
    snapshot: &[Value],
    generated_frame: &[f64],
    normal_return_pc: usize,
) -> Option<MworFrameArrayNormalReturnOverlay> {
    let MworFrameArrayTransactionPlan::NormalReturn { storeback_slots } = plan else {
        return None;
    };
    if storeback_slots
        .iter()
        .any(|slot| *slot >= snapshot.len() || *slot >= generated_frame.len())
        || storeback_slots.iter().enumerate().any(|(index, slot)| {
            storeback_slots[..index]
                .iter()
                .any(|previous| previous == slot)
        })
    {
        return None;
    }
    Some(MworFrameArrayNormalReturnOverlay {
        resume_pc: normal_return_pc,
        local_writes: storeback_slots
            .iter()
            .map(|slot| {
                (
                    *slot,
                    box_to_value(generated_frame[*slot], &snapshot[*slot]),
                )
            })
            .collect(),
    })
}

pub(super) fn apply_mwor_frame_array_normal_return_overlay(
    overlay: &MworFrameArrayNormalReturnOverlay,
    locals: &mut [Value],
    operand_stack: &mut Vec<Value>,
    pc: &mut usize,
) -> bool {
    if !operand_stack.is_empty()
        || overlay
            .local_writes
            .iter()
            .any(|(slot, _)| *slot >= locals.len())
        || overlay
            .local_writes
            .iter()
            .enumerate()
            .any(|(index, (slot, _))| {
                overlay.local_writes[..index]
                    .iter()
                    .any(|(previous, _)| previous == slot)
            })
    {
        return false;
    }
    for (slot, value) in &overlay.local_writes {
        locals[*slot] = value.clone();
    }
    *pc = overlay.resume_pc;
    true
}

pub(super) fn mwor_frame_array_overflow_snapshot_overlay(
    plan: &MworFrameArrayTransactionPlan,
    state: &DeoptRecoveredState,
    snapshot: &[Value],
    receiver_slot: usize,
) -> Option<MworFrameArrayOverflowSnapshotOverlay> {
    let MworFrameArrayTransactionPlan::IntegerOverflow {
        resume_pc,
        safe_i64_local_slots,
        safe_i64_stack_indices,
        object_stack_indices,
    } = plan
    else {
        return None;
    };
    if object_stack_indices.as_slice() != [0]
        || safe_i64_stack_indices.contains(&0)
        || state
            .local_values
            .iter()
            .map(|(slot, _)| *slot)
            .collect::<Vec<_>>()
            != *safe_i64_local_slots
    {
        return None;
    }
    let Value::Object(receiver) = snapshot.get(receiver_slot)? else {
        return None;
    };
    let stack_len = usize::from(*safe_i64_stack_indices.iter().max()? + 1);
    if state.stack_values.len() != stack_len {
        return None;
    }
    let mut stack = Vec::with_capacity(stack_len);
    for index in 0..stack_len {
        let (_, raw) = state.stack_values.get(index)?;
        let index = u8::try_from(index).ok()?;
        if object_stack_indices.contains(&index) {
            if i64::from(receiver.0) != *raw {
                return None;
            }
            stack.push(Value::Object(*receiver));
        } else if safe_i64_stack_indices.contains(&index) {
            stack.push(Value::Number(*raw as f64));
        } else {
            return None;
        }
    }
    Some(MworFrameArrayOverflowSnapshotOverlay {
        resume_pc: *resume_pc,
        local_writes: state
            .local_values
            .iter()
            .map(|(slot, raw)| (usize::from(*slot), Value::Number(*raw as f64)))
            .collect(),
        stack,
    })
}

pub(super) fn apply_mwor_frame_array_overflow_snapshot_overlay(
    overlay: &MworFrameArrayOverflowSnapshotOverlay,
    locals: &mut [Value],
    operand_stack: &mut Vec<Value>,
    pc: &mut usize,
) -> bool {
    if !operand_stack.is_empty()
        || overlay
            .local_writes
            .iter()
            .any(|(slot, _)| *slot >= locals.len())
        || overlay
            .local_writes
            .iter()
            .enumerate()
            .any(|(index, (slot, _))| {
                overlay.local_writes[..index]
                    .iter()
                    .any(|(previous, _)| previous == slot)
            })
    {
        return false;
    }
    for (slot, value) in &overlay.local_writes {
        locals[*slot] = value.clone();
    }
    operand_stack.extend(overlay.stack.iter().cloned());
    *pc = overlay.resume_pc;
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn mwor_frame_array_transaction_plan(
    packet: &MworFrameArrayCallPacket,
    source: &[u8],
    generated: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    func: &rusty_js_jit::CompiledFn,
    state: Option<&DeoptRecoveredState>,
    local_count: usize,
) -> Option<MworFrameArrayTransactionPlan> {
    let Some(state) = state else {
        return Some(MworFrameArrayTransactionPlan::NormalReturn {
            storeback_slots: packet.normal_return_storeback_slots.clone(),
        });
    };

    let exit = packet
        .exits
        .iter()
        .find(|exit| mwor_exit_matches_recovered_state(exit, state))?;

    match *exit {
        MworFrameArrayExit::PropertyWrite { phase, .. } => {
            if std::env::var_os("CRUFT_OSR_TRACE").is_some() {
                let region = source.get(source_entry_pc..source_end_pc);
                let prefix_matches = region.and_then(|region| {
                    generated.get(..region.len()).map(|prefix| prefix == region)
                });
                let terminator_matches = region.and_then(|region| {
                    generated
                        .get(region.len()..)
                        .map(|tail| tail == [rusty_js_bytecode::op::Op::ReturnUndef as u8])
                });
                let map_count = func
                    .object_field_rmw_deopt_domain_maps
                    .iter()
                    .filter(|map| map.resume_pc == state.resume_pc)
                    .count();
                eprintln!(
                    "[lejit-mwor-property-resume-facts] resume={} phase={phase:?} source_window_len={} generated_len={} prefix_matches={prefix_matches:?} terminator_matches={terminator_matches:?} matching_maps={map_count} live_locals={} stack_depth={}",
                    state.resume_pc,
                    region.map_or(0, <[u8]>::len),
                    generated.len(),
                    state.local_values.len(),
                    state.stack_values.len(),
                );
            }
            let resume = decode_property_write_resume(
                source,
                generated,
                source_entry_pc,
                source_end_pc,
                &func.deopt_sites,
                &func.object_field_rmw_deopt_domain_maps,
                state,
                local_count,
            )?;
            match phase {
                MworPropertyWriteExitPhase::PrewriteReplay => {
                    Some(MworFrameArrayTransactionPlan::PrewriteReplay { resume })
                }
                MworPropertyWriteExitPhase::PostwriteNoReplay => {
                    Some(MworFrameArrayTransactionPlan::PostwriteNoReplay { resume })
                }
            }
        }
        MworFrameArrayExit::IntegerOverflow { resume_pc } => mwor_integer_overflow_action(
            source,
            source_entry_pc,
            source_end_pc,
            func,
            state,
            resume_pc,
        ),
    }
}

fn mwor_exit_matches_recovered_state(
    exit: &MworFrameArrayExit,
    state: &DeoptRecoveredState,
) -> bool {
    match exit {
        MworFrameArrayExit::PropertyWrite { resume_pc, .. } => {
            matches!(state.reason, DeoptReason::RuntimeHelperBailout { .. })
                && *resume_pc == state.resume_pc
        }
        MworFrameArrayExit::IntegerOverflow { resume_pc } => {
            matches!(state.reason, DeoptReason::IntegerOverflow { .. })
                && *resume_pc == state.resume_pc
        }
    }
}

fn mwor_integer_overflow_action(
    source: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    func: &rusty_js_jit::CompiledFn,
    state: &DeoptRecoveredState,
    resume_pc: u32,
) -> Option<MworFrameArrayTransactionPlan> {
    let map = rusty_js_jit::translator::safe_int_overflow_deopt_domain_map_for_recovered_state(
        &func.safe_int_overflow_deopt_domain_maps,
        &func.deopt_sites,
        state,
    )?;
    mwor_integer_overflow_action_from_map(source, source_entry_pc, source_end_pc, map, resume_pc)
}

fn mwor_integer_overflow_action_from_map(
    source: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    map: &rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap,
    resume_pc: u32,
) -> Option<MworFrameArrayTransactionPlan> {
    if map.resume_pc != resume_pc
        || map.object_stack_indices != [0]
        || map.safe_i64_stack_indices.is_empty()
        || map.safe_i64_local_slots.is_empty()
    {
        return None;
    }
    let relative = usize::try_from(resume_pc).ok()?;
    let absolute = source_entry_pc.checked_add(relative)?;
    (absolute < source_end_pc && absolute < source.len()).then_some(
        MworFrameArrayTransactionPlan::IntegerOverflow {
            resume_pc: absolute,
            safe_i64_local_slots: map.safe_i64_local_slots.clone(),
            safe_i64_stack_indices: map.safe_i64_stack_indices.clone(),
            object_stack_indices: map.object_stack_indices.clone(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{
        apply_mwor_frame_array_normal_return_overlay,
        apply_mwor_frame_array_overflow_snapshot_overlay,
        apply_mwor_frame_array_property_write_overlay, mwor_exit_matches_recovered_state,
        mwor_frame_array_normal_return_overlay, mwor_frame_array_overflow_snapshot_overlay,
        mwor_frame_array_property_write_overlay, mwor_integer_overflow_action_from_map,
        MworFrameArrayExit, MworFrameArrayNormalReturnOverlay,
        MworFrameArrayOverflowSnapshotOverlay, MworFrameArrayPropertyWriteOverlay,
        MworFrameArrayTransactionPlan, MworPropertyWriteExitPhase,
    };
    use crate::interp::lejit_osr_runtime_transactions::property_write_resume::{
        PropertyWriteResume, ResumeValue,
    };
    use crate::value::Value;
    use rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap;
    use rusty_js_jit::{deopt::DeoptSite, DeoptLiveLocal, DeoptReason, JitLocation};

    fn map() -> SafeIntOverflowDeoptDomainMap {
        SafeIntOverflowDeoptDomainMap {
            site_id: 2,
            op_pc: 33,
            resume_pc: 34,
            safe_i64_local_slots: vec![3],
            safe_i64_stack_indices: vec![1],
            f64_bits_stack_indices: Vec::new(),
            object_stack_indices: vec![0],
        }
    }

    #[test]
    fn overflow_action_requires_the_mixed_object_safe_integer_map() {
        let source = vec![0; 40];
        assert!(matches!(
            mwor_integer_overflow_action_from_map(&source, 4, 40, &map(), 34),
            Some(MworFrameArrayTransactionPlan::IntegerOverflow {
                resume_pc: 38,
                safe_i64_local_slots,
                safe_i64_stack_indices,
                object_stack_indices,
            }) if safe_i64_local_slots == [3]
                && safe_i64_stack_indices == [1]
                && object_stack_indices == [0]
        ));

        let mut missing_integer_lane = map();
        missing_integer_lane.safe_i64_stack_indices.clear();
        assert!(
            mwor_integer_overflow_action_from_map(&source, 4, 40, &missing_integer_lane, 34,)
                .is_none()
        );
    }

    #[test]
    fn exit_selection_keeps_reason_when_helper_and_overflow_share_a_resume_pc() {
        let helper = MworFrameArrayExit::PropertyWrite {
            resume_pc: 34,
            phase: MworPropertyWriteExitPhase::PrewriteReplay,
        };
        let overflow = MworFrameArrayExit::IntegerOverflow { resume_pc: 34 };
        let helper_state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 86018 },
            resume_pc: 34,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        let overflow_state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 33 },
            resume_pc: 34,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        assert!(mwor_exit_matches_recovered_state(&helper, &helper_state));
        assert!(!mwor_exit_matches_recovered_state(&helper, &overflow_state));
        assert!(mwor_exit_matches_recovered_state(
            &overflow,
            &overflow_state
        ));
        assert!(!mwor_exit_matches_recovered_state(&overflow, &helper_state));
    }

    #[test]
    fn normal_return_overlay_reboxes_only_published_storebacks() {
        let plan = MworFrameArrayTransactionPlan::NormalReturn {
            storeback_slots: vec![1, 2],
        };
        let snapshot = vec![
            Value::Object(rusty_js_gc::ObjectId(11)),
            Value::Number(2.0),
            Value::Number(3.0),
        ];
        let generated = vec![0.0, 19.0, 23.0];
        let overlay = mwor_frame_array_normal_return_overlay(&plan, &snapshot, &generated, 41)
            .expect("published normal storebacks should materialize");
        assert_eq!(overlay.resume_pc, 41);
        assert_eq!(
            overlay.local_writes,
            vec![(1, Value::Number(19.0)), (2, Value::Number(23.0))]
        );

        let mut locals = snapshot.clone();
        let mut stack = Vec::new();
        let mut pc = 4;
        assert!(apply_mwor_frame_array_normal_return_overlay(
            &overlay,
            &mut locals,
            &mut stack,
            &mut pc,
        ));
        assert_eq!(locals[0], snapshot[0]);
        assert_eq!(locals[1], Value::Number(19.0));
        assert_eq!(locals[2], Value::Number(23.0));
        assert_eq!(pc, 41);
    }

    #[test]
    fn normal_return_preflight_accepts_empty_or_unique_in_bounds_storebacks() {
        let valid = MworFrameArrayTransactionPlan::NormalReturn {
            storeback_slots: vec![1, 2],
        };
        assert!(super::mwor_frame_array_normal_return_preflight(&valid, 3, 3).is_some());

        let empty = MworFrameArrayTransactionPlan::NormalReturn {
            storeback_slots: Vec::new(),
        };
        assert!(super::mwor_frame_array_normal_return_preflight(&empty, 3, 3).is_some());

        let duplicate = MworFrameArrayTransactionPlan::NormalReturn {
            storeback_slots: vec![1, 1],
        };
        assert!(super::mwor_frame_array_normal_return_preflight(&duplicate, 3, 3).is_none());
    }

    #[test]
    fn normal_return_overlay_allows_empty_storeback_as_a_noop_commit() {
        let plan = MworFrameArrayTransactionPlan::NormalReturn {
            storeback_slots: Vec::new(),
        };
        let snapshot = vec![Value::Object(rusty_js_gc::ObjectId(11))];
        let overlay = mwor_frame_array_normal_return_overlay(&plan, &snapshot, &[0.0], 41)
            .expect("empty storeback is a valid no-op completion");
        assert_eq!(overlay.resume_pc, 41);
        assert!(overlay.local_writes.is_empty());

        let mut locals = snapshot.clone();
        let mut stack = Vec::new();
        let mut pc = 4;
        assert!(apply_mwor_frame_array_normal_return_overlay(
            &overlay,
            &mut locals,
            &mut stack,
            &mut pc,
        ));
        assert_eq!(locals, snapshot);
        assert_eq!(pc, 41);
    }

    #[test]
    fn preflight_state_matches_exact_exit_reason_and_resume_schema() {
        let helper = DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout { helper_id: 86018 },
            resume_pc: 34,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 2,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 2,
            stack_slots: Vec::new(),
        };
        let exit = MworFrameArrayExit::PropertyWrite {
            resume_pc: 34,
            phase: MworPropertyWriteExitPhase::PrewriteReplay,
        };
        let state = super::mwor_frame_array_preflight_state(&exit, &[helper.clone()])
            .expect("one matching helper exit should yield a schema state");
        assert_eq!(state.resume_pc, 34);
        assert_eq!(state.local_values, vec![(2, 0)]);
        assert_eq!(state.stack_values, vec![(0, 0), (1, 0)]);

        let mismatch = MworFrameArrayExit::IntegerOverflow { resume_pc: 34 };
        assert!(super::mwor_frame_array_preflight_state(&mismatch, &[helper]).is_none());
    }

    #[test]
    fn normal_return_overlay_rejects_invalid_slots_without_mutation() {
        let plan = MworFrameArrayTransactionPlan::NormalReturn {
            storeback_slots: vec![1, 1],
        };
        let snapshot = vec![Value::Number(0.0), Value::Number(1.0)];
        assert!(mwor_frame_array_normal_return_overlay(&plan, &snapshot, &[0.0, 4.0], 8).is_none());

        let invalid = MworFrameArrayNormalReturnOverlay {
            resume_pc: 8,
            local_writes: vec![(1, Value::Number(4.0)), (1, Value::Number(5.0))],
        };
        let mut locals = snapshot.clone();
        let mut stack = Vec::new();
        let mut pc = 2;
        assert!(!apply_mwor_frame_array_normal_return_overlay(
            &invalid,
            &mut locals,
            &mut stack,
            &mut pc,
        ));
        assert_eq!(locals, snapshot);
        assert!(stack.is_empty());
        assert_eq!(pc, 2);
    }

    #[test]
    fn property_write_overlays_preserve_pre_and_post_write_stack_semantics() {
        let snapshot = vec![Value::Object(rusty_js_gc::ObjectId(41)), Value::Number(1.0)];
        let prewrite = MworFrameArrayTransactionPlan::PrewriteReplay {
            resume: PropertyWriteResume {
                pc: 24,
                locals: vec![(1, ResumeValue::Number(17.0))],
                stack: vec![ResumeValue::Object(41), ResumeValue::Number(23.0)],
            },
        };
        let pre_overlay = mwor_frame_array_property_write_overlay(&prewrite, &snapshot)
            .expect("the rooted pre-write packet should materialize");
        assert_eq!(pre_overlay.resume_pc, 24);
        assert_eq!(
            pre_overlay.stack,
            vec![
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(23.0)
            ]
        );
        let mut locals = snapshot.clone();
        let mut stack = Vec::new();
        let mut pc = 4;
        assert!(apply_mwor_frame_array_property_write_overlay(
            &pre_overlay,
            &mut locals,
            &mut stack,
            &mut pc,
        ));
        assert_eq!(locals[1], Value::Number(17.0));
        assert_eq!(stack, pre_overlay.stack);
        assert_eq!(pc, 24);

        let postwrite = MworFrameArrayTransactionPlan::PostwriteNoReplay {
            resume: PropertyWriteResume {
                pc: 29,
                locals: Vec::new(),
                stack: Vec::new(),
            },
        };
        let post_overlay = mwor_frame_array_property_write_overlay(&postwrite, &snapshot)
            .expect("the committed post-write packet should materialize");
        assert!(post_overlay.stack.is_empty());
        let mut post_stack = Vec::new();
        assert!(apply_mwor_frame_array_property_write_overlay(
            &post_overlay,
            &mut locals,
            &mut post_stack,
            &mut pc,
        ));
        assert!(post_stack.is_empty());
        assert_eq!(pc, 29);
    }

    #[test]
    fn property_write_overlay_rejects_unrooted_object_without_mutation() {
        let plan = MworFrameArrayTransactionPlan::PrewriteReplay {
            resume: PropertyWriteResume {
                pc: 24,
                locals: Vec::new(),
                stack: vec![ResumeValue::Object(99), ResumeValue::Number(23.0)],
            },
        };
        let snapshot = vec![Value::Object(rusty_js_gc::ObjectId(41))];
        assert!(mwor_frame_array_property_write_overlay(&plan, &snapshot).is_none());

        let invalid = MworFrameArrayPropertyWriteOverlay {
            resume_pc: 24,
            local_writes: vec![(0, Value::Number(1.0)), (0, Value::Number(2.0))],
            stack: vec![Value::Number(3.0)],
        };
        let mut locals = snapshot.clone();
        let mut stack = Vec::new();
        let mut pc = 4;
        assert!(!apply_mwor_frame_array_property_write_overlay(
            &invalid,
            &mut locals,
            &mut stack,
            &mut pc,
        ));
        assert_eq!(locals, snapshot);
        assert!(stack.is_empty());
        assert_eq!(pc, 4);
    }

    #[test]
    fn overflow_overlay_preserves_the_rooted_receiver_and_safe_integer_lanes() {
        let plan = MworFrameArrayTransactionPlan::IntegerOverflow {
            resume_pc: 38,
            safe_i64_local_slots: vec![3],
            safe_i64_stack_indices: vec![1],
            object_stack_indices: vec![0],
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 33 },
            resume_pc: 34,
            local_values: vec![(3, 19)],
            stack_values: vec![(0, 41), (1, 23)],
        };
        let snapshot = vec![Value::Object(rusty_js_gc::ObjectId(41))];
        let overlay = mwor_frame_array_overflow_snapshot_overlay(&plan, &state, &snapshot, 0)
            .expect("the exact mixed map should materialize an inert overlay");
        assert_eq!(overlay.resume_pc, 38);
        assert_eq!(overlay.local_writes, vec![(3, Value::Number(19.0))]);
        assert_eq!(
            overlay.stack,
            vec![
                Value::Object(rusty_js_gc::ObjectId(41)),
                Value::Number(23.0)
            ]
        );

        let mut mismatched = state;
        mismatched.stack_values[0].1 = 99;
        assert!(
            mwor_frame_array_overflow_snapshot_overlay(&plan, &mismatched, &snapshot, 0).is_none()
        );
    }

    #[test]
    fn overflow_overlay_commits_only_after_full_validation() {
        let overlay = MworFrameArrayOverflowSnapshotOverlay {
            resume_pc: 12,
            local_writes: vec![(1, Value::Number(8.0))],
            stack: vec![Value::Number(13.0)],
        };
        let mut locals = vec![Value::Number(0.0), Value::Number(1.0)];
        let mut stack = Vec::new();
        let mut pc = 3;
        assert!(apply_mwor_frame_array_overflow_snapshot_overlay(
            &overlay,
            &mut locals,
            &mut stack,
            &mut pc,
        ));
        assert_eq!(locals[1], Value::Number(8.0));
        assert_eq!(stack, vec![Value::Number(13.0)]);
        assert_eq!(pc, 12);

        let invalid = MworFrameArrayOverflowSnapshotOverlay {
            resume_pc: 99,
            local_writes: vec![(1, Value::Number(2.0)), (1, Value::Number(3.0))],
            stack: vec![Value::Number(5.0)],
        };
        let before_locals = locals.clone();
        let before_stack = stack.clone();
        let before_pc = pc;
        assert!(!apply_mwor_frame_array_overflow_snapshot_overlay(
            &invalid,
            &mut locals,
            &mut stack,
            &mut pc,
        ));
        assert_eq!(locals, before_locals);
        assert_eq!(stack, before_stack);
        assert_eq!(pc, before_pc);
    }
}
