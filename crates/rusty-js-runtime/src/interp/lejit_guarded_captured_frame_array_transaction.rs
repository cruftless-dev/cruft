
use super::lejit_dynamic_call_payload::{
    guarded_captured_leaf_source_replay_contract_ready,
    prepare_guarded_captured_leaf_source_replay_packet,
};
use super::lejit_frame_array_object_roots::{
    frame_array_object_root_carrier, FrameArrayObjectRootCarrier,
};
use super::lejit_value_domain::box_to_value;
use super::{GeneratedInvocationContextGuard, Runtime};
use crate::value::Value;
use rusty_js_bytecode::op::Op;

pub(super) struct GuardedCapturedFrameArrayCallPacket {
    pub(super) normal_return_storeback_slots: Vec<usize>,
    pub(super) normal_return_pc: usize,
    _roots: FrameArrayObjectRootCarrier,
}

#[derive(Debug, PartialEq)]
pub(super) struct GuardedCapturedFrameArrayNormalReturnOverlay {
    pub(super) resume_pc: usize,
    pub(super) local_writes: Vec<(usize, Value)>,
}

#[derive(Debug)]
pub(super) enum GuardedCapturedFrameArrayProbeOutcome {
    NormalReturn {
        return_value: f64,
        overlay: GuardedCapturedFrameArrayNormalReturnOverlay,
    },
    GuardedMiss {
        return_value: f64,
        replay: super::lejit_osr_invoke_payload::OsrTaggedRuntimePayloadDeoptMaterialization,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GuardedCapturedFrameArrayExecutionOutcome {
    NormalReturn,
    GuardedMiss,
}

fn guarded_captured_source_stack_prefix_overlay(
    source_bytecode: &[u8],
    snapshot: &[Value],
    contracts: &[rusty_js_jit::translator::GuardedCapturedLeafNumericContinuationContract],
    replay: &mut super::lejit_osr_invoke_payload::OsrTaggedRuntimePayloadDeoptMaterialization,
    generated_resume_pc: u32,
) -> Option<()> {
    let contract = contracts
        .iter()
        .filter(|contract| contract.replay_pc == generated_resume_pc)
        .collect::<Vec<_>>();
    let [contract] = contract.as_slice() else {
        return None;
    };
    if super::bytecode_utils::op_at_pc(source_bytecode, replay.resume_pc as usize) != Some(Op::Call)
        || replay
            .stack_values
            .iter()
            .enumerate()
            .any(|(index, (slot, _))| usize::from(*slot) != index)
    {
        return None;
    }
    let prefix = contract
        .replay_stack_prefix_local_slots
        .iter()
        .map(|slot| snapshot.get(usize::from(*slot)).cloned())
        .collect::<Option<Vec<_>>>()?;
    if prefix.len() > usize::from(u16::MAX)
        || replay.stack_values.len() > usize::from(u16::MAX) - prefix.len()
    {
        return None;
    }
    replay.stack_values = prefix
        .into_iter()
        .chain(replay.stack_values.iter().map(|(_, value)| value.clone()))
        .enumerate()
        .map(|(slot, value)| Some((u16::try_from(slot).ok()?, value)))
        .collect::<Option<Vec<_>>>()?;
    Some(())
}

pub(super) struct GuardedCapturedCellProbeMutation {
    cell: *const crate::value::CapturedCell,
    original: Value,
}

impl GuardedCapturedCellProbeMutation {
    fn install(compiled: &rusty_js_jit::CompiledFn) -> Option<Self> {
        let fact = compiled.guarded_captured_cell_facts.first()?;
        if fact.cell_ptr == 0 {
            return None;
        }

        let cell = unsafe { &*(fact.cell_ptr as *const crate::value::CapturedCell) };
        let original = cell.try_borrow().ok()?.clone();
        let Value::Number(number) = original else {
            return None;
        };
        *cell.try_borrow_mut().ok()? = Value::Number(number + 1.0);
        Some(Self {
            cell: cell as *const _,
            original,
        })
    }
}

impl Drop for GuardedCapturedCellProbeMutation {
    fn drop(&mut self) {

        let cell = unsafe { &*self.cell };
        if let Ok(mut value) = cell.try_borrow_mut() {
            *value = self.original.clone();
        }
    }
}

pub(super) fn install_lifecycle_force_guard_miss_once(
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<GuardedCapturedCellProbeMutation> {
    use std::sync::atomic::{AtomicBool, Ordering};

    static FORCED: AtomicBool = AtomicBool::new(false);
    if std::env::var_os("CRUFT_LEJIT_GUARDED_CAPTURED_FRAMEARRAY_FORCE_GUARD_MISS").is_none()
        || FORCED.swap(true, Ordering::Relaxed)
    {
        return None;
    }
    GuardedCapturedCellProbeMutation::install(compiled)
}

pub(super) fn install_entry_validated_force_stale_once(
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<GuardedCapturedCellProbeMutation> {
    use std::sync::atomic::{AtomicBool, Ordering};

    static FORCED: AtomicBool = AtomicBool::new(false);
    if std::env::var_os("CRUFT_LEJIT_GUARDED_CAPTURED_ENTRY_VALIDATED_FORCE_STALE").is_none()
        || FORCED.swap(true, Ordering::Relaxed)
    {
        return None;
    }
    GuardedCapturedCellProbeMutation::install(compiled)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn guarded_captured_frame_array_call_packet(
    rt: &mut Runtime,
    snapshot: &[Value],
    source_bytecode: &[u8],
    source_entry: usize,
    source_end: usize,
    generated_local_count: usize,
    compiled: &rusty_js_jit::CompiledFn,
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
) -> Option<GuardedCapturedFrameArrayCallPacket> {
    if compiled.func.osr_scalar_arity().is_some()
        || compiled.func.osr_scalar_mixed_i64_arity().is_some()
        || source_entry >= source_end
        || source_end > source_bytecode.len()
        || !guarded_captured_leaf_source_replay_contract_ready(
            source_bytecode,
            source_entry,
            source_end,
            &compiled.guarded_captured_leaf_numeric_continuation_contracts,
            &compiled.deopt_sites,
            &compiled.object_field_rmw_deopt_domain_maps,
            coordinates,
        )
    {
        return None;
    }

    let mut root_slots = compiled
        .object_field_rmw_deopt_domain_maps
        .iter()
        .flat_map(|map| map.object_local_slots.iter().copied())
        .map(usize::from)
        .collect::<Vec<_>>();
    root_slots.sort_unstable();
    root_slots.dedup();
    if root_slots.is_empty()
        || root_slots.iter().any(|slot| *slot >= generated_local_count)
        || compiled
            .osr_snapshot_live_slots
            .iter()
            .any(|slot| *slot >= snapshot.len())
    {
        return None;
    }

    let normal_return_storeback_slots = compiled.osr_storeback_slots.clone();
    if normal_return_storeback_slots.is_empty()
        || normal_return_storeback_slots
            .iter()
            .any(|slot| *slot >= snapshot.len() || *slot >= generated_local_count)
        || normal_return_storeback_slots.iter().enumerate().any(|(index, slot)| {
            normal_return_storeback_slots[..index]
                .iter()
                .any(|previous| previous == slot)
        })
        || normal_return_storeback_slots.iter().any(|slot| {
            !matches!(snapshot.get(*slot), Some(Value::Number(number)) if number.is_finite())
        })
    {
        return None;
    }

    let roots = frame_array_object_root_carrier(rt, &root_slots, snapshot)?;
    Some(GuardedCapturedFrameArrayCallPacket {
        normal_return_storeback_slots,
        normal_return_pc: source_end,
        _roots: roots,
    })
}

pub(super) fn guarded_captured_frame_array_normal_return_overlay(
    packet: &GuardedCapturedFrameArrayCallPacket,
    snapshot: &[Value],
    generated_frame: &[f64],
) -> Option<GuardedCapturedFrameArrayNormalReturnOverlay> {
    if packet.normal_return_storeback_slots.iter().any(|slot| {
        *slot >= snapshot.len()
            || *slot >= generated_frame.len()
            || !matches!(snapshot.get(*slot), Some(Value::Number(number)) if number.is_finite())
    }) {
        return None;
    }
    Some(GuardedCapturedFrameArrayNormalReturnOverlay {
        resume_pc: packet.normal_return_pc,
        local_writes: packet
            .normal_return_storeback_slots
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

#[allow(clippy::too_many_arguments)]
pub(super) fn probe_guarded_captured_frame_array_once(
    rt: &mut Runtime,
    snapshot: &[Value],
    source_bytecode: &[u8],
    source_entry: usize,
    source_end: usize,
    site_pc: usize,
    generated_proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
) -> Option<GuardedCapturedFrameArrayProbeOutcome> {
    let packet = guarded_captured_frame_array_call_packet(
        rt,
        snapshot,
        source_bytecode,
        source_entry,
        source_end,
        generated_proto.locals.len(),
        compiled,
        coordinates,
    )?;
    let mut generated_frame = super::lejit_osr_invoke_payload::osr_frame_array_from_snapshot(
        snapshot,
        &compiled.osr_snapshot_live_slots,
        snapshot.len(),
        generated_proto.locals.len(),
        false,
        &[],
    );
    let runtime_ptr = rt as *mut Runtime as usize;
    let proto_ptr = generated_proto as *const _ as usize;
    let _context = GeneratedInvocationContextGuard::publish(
        runtime_ptr,
        proto_ptr,
        &compiled.deopt_sites,
        Some((site_pc, source_entry, source_end)),
    );
    let _forced_guard_miss =
        if std::env::var_os("CRUFT_LEJIT_GUARDED_CAPTURED_FRAMEARRAY_FORCE_GUARD_MISS").is_some() {
            Some(GuardedCapturedCellProbeMutation::install(compiled)?)
        } else {
            None
        };
    let _ = rusty_js_jit::deopt::take_last_deopt();
    let return_value = compiled.func.call_osr(generated_frame.as_mut_ptr());
    let deopt = rusty_js_jit::deopt::take_last_deopt();
    match deopt {
        None => Some(GuardedCapturedFrameArrayProbeOutcome::NormalReturn {
            return_value,
            overlay: guarded_captured_frame_array_normal_return_overlay(
                &packet,
                snapshot,
                &generated_frame,
            )?,
        }),
        Some(state) => {
            let mut replay = prepare_guarded_captured_leaf_source_replay_packet(
                rt,
                source_bytecode,
                source_entry,
                source_end,
                &compiled.guarded_captured_leaf_numeric_continuation_contracts,
                &compiled.deopt_sites,
                &compiled.object_field_rmw_deopt_domain_maps,
                &state,
                coordinates,
            )?;
            guarded_captured_source_stack_prefix_overlay(
                source_bytecode,
                snapshot,
                &compiled.guarded_captured_leaf_numeric_continuation_contracts,
                &mut replay,
                state.resume_pc,
            )?;
            Some(GuardedCapturedFrameArrayProbeOutcome::GuardedMiss {
                return_value,
                replay,
            })
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_guarded_captured_frame_array_transaction(
    rt: &mut Runtime,
    frame: &mut super::Frame<'_>,
    source_entry: usize,
    source_end: usize,
    site_pc: usize,
    generated_proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
) -> Option<GuardedCapturedFrameArrayExecutionOutcome> {
    if !frame.operand_stack.is_empty() || source_end > frame.bytecode.len() {
        return None;
    }
    let snapshot = (0..frame.locals.len())
        .map(|slot| frame.read_local(slot))
        .collect::<Vec<_>>();
    match probe_guarded_captured_frame_array_once(
        rt,
        &snapshot,
        frame.bytecode,
        source_entry,
        source_end,
        site_pc,
        generated_proto,
        compiled,
        coordinates,
    )? {
        GuardedCapturedFrameArrayProbeOutcome::NormalReturn { overlay, .. } => {
            commit_guarded_captured_frame_array_overlay(
                frame,
                &overlay.local_writes,
                &[],
                overlay.resume_pc,
            )
            .then_some(GuardedCapturedFrameArrayExecutionOutcome::NormalReturn)
        }
        GuardedCapturedFrameArrayProbeOutcome::GuardedMiss { replay, .. } => {
            let stack = replay
                .stack_values
                .iter()
                .map(|(_, value)| value.clone())
                .collect::<Vec<_>>();
            let locals = replay
                .local_values
                .iter()
                .map(|(slot, value)| (usize::from(*slot), value.clone()))
                .collect::<Vec<_>>();
            commit_guarded_captured_frame_array_overlay(
                frame,
                &locals,
                &stack,
                replay.resume_pc as usize,
            )
            .then_some(GuardedCapturedFrameArrayExecutionOutcome::GuardedMiss)
        }
    }
}

fn commit_guarded_captured_frame_array_overlay(
    frame: &mut super::Frame<'_>,
    local_writes: &[(usize, Value)],
    stack: &[Value],
    resume_pc: usize,
) -> bool {
    if !frame.operand_stack.is_empty()
        || resume_pc > frame.bytecode.len()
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
