
use crate::value::Value;

use super::{Runtime, TemporaryValueRootGuard};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ShapeTripFrameBaseCarrierCandidate {
    pub(super) request: rusty_js_jit::deopt::ShapeTripFrameBaseCarrierRequest,
    pub(super) snapshot_object_id: rusty_js_gc::ObjectId,
    pub(super) source_resume_pc: usize,
}

pub(super) struct ShapeTripFrameBaseRootedCarrier {
    pub(super) request: rusty_js_jit::deopt::ShapeTripFrameBaseCarrierRequest,
    pub(super) object_id: rusty_js_gc::ObjectId,
    pub(super) source_resume_pc: usize,
    pub(super) rooted: bool,
    pub(super) execution_admitted: bool,
    pub(super) next_owner: &'static str,
    _root: TemporaryValueRootGuard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ShapeTripFrameBaseRecoveredPacket {
    pub(super) source_resume_pc: usize,
    pub(super) interp_slot: usize,
    pub(super) object_id: rusty_js_gc::ObjectId,
}

pub(super) fn lejit_frame_array_object_publication_shape_trip_frame_base_packet(
    carrier: &ShapeTripFrameBaseRootedCarrier,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<ShapeTripFrameBaseRecoveredPacket> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::ICShapeMismatch { ic_id: 0 }
    ) || state.resume_pc != carrier.request.synthetic_resume_pc
        || !state.stack_values.is_empty()
    {
        return None;
    }
    let [(slot, object_bits)] = state.local_values.as_slice() else {
        return None;
    };
    if *slot != carrier.request.interp_slot || *slot != carrier.request.rooted_identity_slot {
        return None;
    }
    let object_id = rusty_js_gc::ObjectId(u32::try_from(*object_bits).ok()?);
    if object_id != carrier.object_id {
        return None;
    }
    Some(ShapeTripFrameBaseRecoveredPacket {
        source_resume_pc: carrier.source_resume_pc,
        interp_slot: usize::from(*slot),
        object_id,
    })
}

pub(super) fn lejit_frame_array_object_publication_shape_trip_frame_base_candidate(
    source_entry_pc: usize,
    source_end_pc: usize,
    synthetic_slice_len: usize,
    storeback_slots: &[usize],
    post_loop_live_slots: &[usize],
    snapshot: &[Value],
) -> Option<ShapeTripFrameBaseCarrierCandidate> {
    let missing_object_slots = storeback_slots
        .iter()
        .copied()
        .filter(|slot| !post_loop_live_slots.contains(slot))
        .filter(|slot| matches!(snapshot.get(*slot), Some(Value::Object(_))))
        .collect::<Vec<_>>();
    let [slot] = missing_object_slots.as_slice() else {
        return None;
    };
    let Value::Object(snapshot_object_id) = snapshot.get(*slot)? else {
        return None;
    };
    let source_resume_pc = source_entry_pc.checked_add(synthetic_slice_len)?;
    if source_resume_pc != source_end_pc {
        return None;
    }
    let slot = u16::try_from(*slot).ok()?;
    let synthetic_resume_pc = u32::try_from(synthetic_slice_len).ok()?;
    let request = rusty_js_jit::deopt::ShapeTripFrameBaseCarrierRequest::new(
        slot,
        0,
        slot,
        synthetic_resume_pc,
        slot,
    )?;
    Some(ShapeTripFrameBaseCarrierCandidate {
        request,
        snapshot_object_id: *snapshot_object_id,
        source_resume_pc,
    })
}

pub(super) fn lejit_frame_array_object_publication_shape_trip_frame_base_rooted_carrier(
    rt: &mut Runtime,
    candidate: ShapeTripFrameBaseCarrierCandidate,
) -> Option<ShapeTripFrameBaseRootedCarrier> {
    if rt.heap.get(candidate.snapshot_object_id).is_none() {
        return None;
    }
    let root = Value::Object(candidate.snapshot_object_id);
    let root_guard = rt.push_temporary_value_roots(std::slice::from_ref(&root));
    Some(ShapeTripFrameBaseRootedCarrier {
        request: candidate.request,
        object_id: candidate.snapshot_object_id,
        source_resume_pc: candidate.source_resume_pc,
        rooted: true,
        execution_admitted: false,
        next_owner: "site135-generated-invocation-and-no-replay-recovery-transaction",
        _root: root_guard,
    })
}

pub(super) fn lejit_frame_array_object_publication_shape_trip_frame_base_rooted_boundary_carrier(
    rt: &mut Runtime,
    source_entry_pc: usize,
    source_end_pc: usize,
    synthetic_slice_len: usize,
    storeback_slots: &[usize],
    post_loop_live_slots: &[usize],
    snapshot: &[Value],
) -> Option<ShapeTripFrameBaseRootedCarrier> {
    let candidate = lejit_frame_array_object_publication_shape_trip_frame_base_candidate(
        source_entry_pc,
        source_end_pc,
        synthetic_slice_len,
        storeback_slots,
        post_loop_live_slots,
        snapshot,
    )?;
    lejit_frame_array_object_publication_shape_trip_frame_base_rooted_carrier(rt, candidate)
}

pub(super) fn lejit_frame_array_object_publication_deopt_blockers(
    sites: &[rusty_js_jit::DeoptSite],
    object_publication_slots: &[usize],
) -> Vec<String> {
    let mut blockers = Vec::new();
    for (index, site) in sites.iter().take(8).enumerate() {
        for live in &site.live_locals {
            let slot = usize::from(live.interp_slot);
            if !object_publication_slots.contains(&slot) {
                continue;
            }
            if let rusty_js_jit::deopt::JitLocation::StackSlot(offset) = live.jit_location {
                blockers.push(format!(
                    "{index}:helper={:?}:local={}:stack{}:publication-object",
                    site.reason, slot, offset
                ));
            }
        }
    }
    blockers
}

pub(super) fn lejit_frame_array_object_publication_snapshot_roots(
    sites: &[rusty_js_jit::DeoptSite],
    object_publication_slots: &[usize],
    snapshot: &[Value],
) -> Vec<String> {
    let mut roots = Vec::new();
    for (index, site) in sites.iter().take(8).enumerate() {
        for live in &site.live_locals {
            let slot = usize::from(live.interp_slot);
            if !object_publication_slots.contains(&slot) {
                continue;
            }
            let rusty_js_jit::deopt::JitLocation::StackSlot(offset) = live.jit_location else {
                continue;
            };
            let snapshot_value = snapshot
                .get(slot)
                .map(|value| format!("{value:?}"))
                .unwrap_or_else(|| "<missing>".to_string());
            let rooted = matches!(snapshot.get(slot), Some(Value::Object(_)));
            roots.push(format!(
                "{index}:helper={:?}:local={}:stack{}:snapshot={}:rooted={}",
                site.reason, slot, offset, snapshot_value, rooted
            ));
        }
    }
    roots
}

#[allow(clippy::too_many_arguments)]
pub(super) fn lejit_frame_array_object_publication_routeaway_summary(
    site_pc: usize,
    forced_trip_requested: bool,
    helper68_rooted_local3_receiver_selection_blocked: bool,
    site135_compact_metadata_publication_blocked: bool,
    object_publication_slots: &[usize],
    snapshot_object_storeback_slots: &[usize],
    deopt_object_publication_blockers: &[String],
    snapshot_object_publication_roots: &[String],
) -> String {
    let rooted_publication_roots = snapshot_object_publication_roots
        .iter()
        .filter(|row| row.contains("rooted=true"))
        .count();
    let missing_rooted_publication_roots = snapshot_object_publication_roots
        .len()
        .saturating_sub(rooted_publication_roots);
    let first_missing = if object_publication_slots.is_empty() {
        "no-object-publication-slot"
    } else if !forced_trip_requested {
        "forced-trip-not-requested"
    } else if site135_compact_metadata_publication_blocked {
        "site135-compact-frame-metadata-publication-before-snapshot-object-publication"
    } else if deopt_object_publication_blockers.is_empty()
        && !snapshot_object_storeback_slots.is_empty()
    {
        "frame-array-snapshot-object-publication-without-deopt-live-local"
    } else if deopt_object_publication_blockers.is_empty() {
        "deopt-object-publication-blocker-missing"
    } else if missing_rooted_publication_roots != 0 {
        "snapshot-root-publication-missing"
    } else if helper68_rooted_local3_receiver_selection_blocked {
        "frame-array-publication-routeaway-before-runframe-consumer"
    } else {
        "unclassified-frame-array-object-publication-routeaway"
    };
    let routeaway_ready = helper68_rooted_local3_receiver_selection_blocked
        && !object_publication_slots.is_empty()
        && !deopt_object_publication_blockers.is_empty()
        && missing_rooted_publication_roots == 0;
    let snapshot_object_routeaway_ready = forced_trip_requested
        && !object_publication_slots.is_empty()
        && !snapshot_object_storeback_slots.is_empty()
        && deopt_object_publication_blockers.is_empty()
        && !site135_compact_metadata_publication_blocked;
    let next = if routeaway_ready {
        "P-LEJIT-FRAME-ARRAY-OBJECT-STOREBACK-HELPER68-ROOTED-LOCAL3-FRAME-ARRAY-PUBLICATION-ROUTEAWAY-2026-09-20"
    } else if site135_compact_metadata_publication_blocked {
        "P-LEJIT-FRAME-ARRAY-OBJECT-STOREBACK-SITE135-COMPACT-METADATA-BEFORE-SNAPSHOT-OBJECT-PUBLICATION-2026-09-20"
    } else if snapshot_object_routeaway_ready {
        "P-LEJIT-FRAME-ARRAY-OBJECT-STOREBACK-SNAPSHOT-OBJECT-PUBLICATION-WITHOUT-DEOPT-LIVE-LOCAL-2026-09-20"
    } else {
        "P-LEJIT-FRAME-ARRAY-OBJECT-STOREBACK-HELPER68-STACKSLOT-OBJECT-SNAPSHOT-ROOT-PUBLICATION-2026-09-20"
    };
    format!(
        "frame_array_object_publication_routeaway site={} object_publication_slots={:?} snapshot_object_storeback_slots={:?} blocker_count={} rooted_publication_roots={} missing_rooted_publication_roots={} forced_trip_requested={} routeaway_ready={} snapshot_object_routeaway_ready={} site135_compact_metadata_publication_blocked={} first_missing={} next={}",
        site_pc,
        object_publication_slots,
        snapshot_object_storeback_slots,
        deopt_object_publication_blockers.len(),
        rooted_publication_roots,
        missing_rooted_publication_roots,
        forced_trip_requested,
        routeaway_ready,
        snapshot_object_routeaway_ready,
        site135_compact_metadata_publication_blocked,
        first_missing,
        next,
    )
}
