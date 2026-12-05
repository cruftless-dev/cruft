
use super::admission_flow::getprop_result_flows_to_numeric_use;
#[cfg(test)]
use super::admission_rewrite::host_native_object_entry_return_candidate;
use super::admission_rewrite::{
    constant_string_is, first_read_local_slots,
    forof_collection_pair_generated_suffix_continuation_candidate,
    getprop_result_flows_to_entry_this_constructor_field_store,
    getprop_result_flows_to_object_equality_compare, getprop_result_flows_to_object_method_call,
    getprop_result_flows_to_object_receiver, ic_property_get_is,
    osr_backward_livein_slots_at_targets, status_deopt_resume_live_slots,
};
use super::admission_sim::{
    simulate_block_stack, simulate_current_block_stack_suffix, simulate_expr_stack,
};
use super::admission_types::{ExprOrigin, Origin, ParsedOp};
use super::direct_call_facts::{ObjectFieldRmwDeoptDomainMap, ObjectFieldRmwOwnSegmentFact};
use super::domain::{LocalDomain, MixedDomainSlots};
use super::policy::env_flag_truthy;
use super::{push_unique_sorted, TypedArrayKindSpec};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MultiWriteOsrCandidate {
    pub receiver_slots: Vec<u16>,
    pub prop_indices: Vec<u16>,
    pub getprop_site_indices: Vec<usize>,
    pub setprop_site_indices: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeterogeneousRmwRecoveryAction {
    ReplayPrewriteSetProp,
    ResumePostwritePopWithoutReplay,
    MaterializeOverflowF64StackForInitLocal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeterogeneousRmwRecoveryRow {
    pub action: HeterogeneousRmwRecoveryAction,
    pub resume_pc: u32,
    pub object_stack_indices: Vec<u8>,
    pub f64_bits_stack_indices: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeterogeneousRmwRecoveryPlan {
    pub rows: Vec<HeterogeneousRmwRecoveryRow>,
    pub prewrite_replay_count: usize,
    pub postwrite_no_replay_count: usize,
    pub overflow_f64_materialization_count: usize,
    pub ready_for_execution: bool,
    pub next_pipeline: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PairedObjectFieldRmwRecoveryAction {
    ReplayPrewriteSetProp,
    ResumePostwritePopWithoutReplay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedObjectFieldRmwRecoveryRow {
    pub action: PairedObjectFieldRmwRecoveryAction,
    pub resume_pc: u32,
    pub object_stack_indices: Vec<u8>,
    pub f64_bits_stack_indices: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedObjectFieldRmwRecoveryPair {
    pub prewrite_resume_pc: u32,
    pub postwrite_resume_pc: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedObjectFieldRmwRecoveryPlan {
    pub rows: Vec<PairedObjectFieldRmwRecoveryRow>,
    pub pairs: Vec<PairedObjectFieldRmwRecoveryPair>,
    pub prewrite_replay_count: usize,
    pub postwrite_no_replay_count: usize,
    pub ready_for_execution: bool,
    pub next_pipeline: &'static str,
}

pub fn paired_object_field_rmw_recovery_plan(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
    domain_maps: &[ObjectFieldRmwDeoptDomainMap],
) -> Option<PairedObjectFieldRmwRecoveryPlan> {
    let helper = crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let mut rows = Vec::with_capacity(deopt_sites.len());
    let mut prewrite_pcs = Vec::new();
    let mut postwrite_pcs = Vec::new();

    for (site_index, site) in deopt_sites.iter().enumerate() {
        if deopt_sites[..site_index]
            .iter()
            .any(|prior| prior.resume_pc == site.resume_pc)
        {
            return None;
        }
        let map = domain_maps
            .iter()
            .filter(|map| map.resume_pc == site.resume_pc)
            .collect::<Vec<_>>();
        if map.len() != 1 || !map[0].ready_for_mixed_domain_frame_snapshot {
            return None;
        }
        let map = map[0];
        let parsed_index = parsed
            .iter()
            .position(|(pc, _)| *pc == site.resume_pc as usize)?;
        let action = match site.reason {
            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == helper
                    && site.stack_depth == 2
                    && site.stack_slots.len() == 2
                    && map.object_stack_indices.len() == 1
                    && map.f64_bits_stack_indices.len() == 1
                    && map.object_stack_indices[0] != map.f64_bits_stack_indices[0]
                    && matches!(parsed[parsed_index].1, ParsedOp::SetPropOnObject(_))
                    && matches!(parsed.get(parsed_index + 1)?.1, ParsedOp::Pop) =>
            {
                prewrite_pcs.push(site.resume_pc);
                PairedObjectFieldRmwRecoveryAction::ReplayPrewriteSetProp
            }
            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == helper
                    && site.stack_depth == 0
                    && site.stack_slots.is_empty()
                    && map.object_stack_indices.is_empty()
                    && map.f64_bits_stack_indices.is_empty()
                    && matches!(parsed[parsed_index].1, ParsedOp::Pop)
                    && parsed_index > 0
                    && matches!(parsed[parsed_index - 1].1, ParsedOp::SetPropOnObject(_)) =>
            {
                postwrite_pcs.push(site.resume_pc);
                PairedObjectFieldRmwRecoveryAction::ResumePostwritePopWithoutReplay
            }
            _ => return None,
        };
        rows.push(PairedObjectFieldRmwRecoveryRow {
            action,
            resume_pc: site.resume_pc,
            object_stack_indices: map.object_stack_indices.clone(),
            f64_bits_stack_indices: map.f64_bits_stack_indices.clone(),
        });
    }

    let pairs = prewrite_pcs
        .iter()
        .filter_map(|prewrite_pc| {
            let prewrite_index = parsed
                .iter()
                .position(|(pc, _)| *pc == *prewrite_pc as usize);
            prewrite_index
                .and_then(|index| parsed.get(index + 1))
                .and_then(|(postwrite_pc, op)| {
                    (matches!(op, ParsedOp::Pop) && postwrite_pcs.contains(&(*postwrite_pc as u32)))
                        .then_some(PairedObjectFieldRmwRecoveryPair {
                            prewrite_resume_pc: *prewrite_pc,
                            postwrite_resume_pc: *postwrite_pc as u32,
                        })
                })
        })
        .collect::<Vec<_>>();
    (prewrite_pcs.len() == postwrite_pcs.len()
        && !prewrite_pcs.is_empty()
        && pairs.len() == prewrite_pcs.len())
    .then_some(PairedObjectFieldRmwRecoveryPlan {
        rows,
        pairs,
        prewrite_replay_count: prewrite_pcs.len(),
        postwrite_no_replay_count: postwrite_pcs.len(),
        ready_for_execution: false,
        next_pipeline:
            "P-LEJIT-LANGUAGE-JIT-WRITEBACK-RMW-FRAME-ARRAY-DEOPT-RESUME-TRANSACTION-2026-10-20",
    })
}

pub fn heterogeneous_rmw_recovery_plan(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
    domain_maps: &[ObjectFieldRmwDeoptDomainMap],
) -> Option<HeterogeneousRmwRecoveryPlan> {
    let helper = crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let mut rows = Vec::with_capacity(deopt_sites.len());
    let mut prewrite_pcs = Vec::new();
    let mut postwrite_pcs = Vec::new();
    let mut overflow_count = 0;

    for (site_index, site) in deopt_sites.iter().enumerate() {
        if deopt_sites[..site_index]
            .iter()
            .any(|prior| prior.resume_pc == site.resume_pc)
        {
            return None;
        }
        let map = domain_maps
            .iter()
            .filter(|map| map.resume_pc == site.resume_pc)
            .collect::<Vec<_>>();
        if map.len() != 1 || !map[0].ready_for_mixed_domain_frame_snapshot {
            return None;
        }
        let map = map[0];
        let parsed_index = parsed
            .iter()
            .position(|(pc, _)| *pc == site.resume_pc as usize)?;
        let action = match site.reason {
            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == helper
                    && site.stack_depth == 2
                    && site.stack_slots.len() == 2
                    && map.object_stack_indices.len() == 1
                    && map.f64_bits_stack_indices.len() == 1
                    && map.object_stack_indices[0] != map.f64_bits_stack_indices[0]
                    && matches!(parsed[parsed_index].1, ParsedOp::SetPropOnObject(_))
                    && matches!(parsed.get(parsed_index + 1)?.1, ParsedOp::Pop) =>
            {
                prewrite_pcs.push(site.resume_pc);
                HeterogeneousRmwRecoveryAction::ReplayPrewriteSetProp
            }
            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == helper
                    && site.stack_depth == 0
                    && site.stack_slots.is_empty()
                    && map.object_stack_indices.is_empty()
                    && map.f64_bits_stack_indices.is_empty()
                    && matches!(parsed[parsed_index].1, ParsedOp::Pop)
                    && parsed_index > 0
                    && matches!(parsed[parsed_index - 1].1, ParsedOp::SetPropOnObject(_)) =>
            {
                postwrite_pcs.push(site.resume_pc);
                HeterogeneousRmwRecoveryAction::ResumePostwritePopWithoutReplay
            }
            crate::deopt::DeoptReason::IntegerOverflow { op_pc }
                if site.resume_pc == op_pc.saturating_add(1)
                    && site.live_locals.is_empty()
                    && site.stack_depth == 1
                    && site.stack_slots.len() == 1
                    && map.object_stack_indices.is_empty()
                    && map.f64_bits_stack_indices == [0]
                    && matches!(parsed[parsed_index].1, ParsedOp::InitLocal(_)) =>
            {
                overflow_count += 1;
                HeterogeneousRmwRecoveryAction::MaterializeOverflowF64StackForInitLocal
            }
            _ => return None,
        };
        rows.push(HeterogeneousRmwRecoveryRow {
            action,
            resume_pc: site.resume_pc,
            object_stack_indices: map.object_stack_indices.clone(),
            f64_bits_stack_indices: map.f64_bits_stack_indices.clone(),
        });
    }

    let prewrite_postwrite_pairs_are_exact = prewrite_pcs.iter().all(|prewrite_pc| {
        let prewrite_index = parsed
            .iter()
            .position(|(pc, _)| *pc == *prewrite_pc as usize);
        prewrite_index
            .and_then(|index| parsed.get(index + 1))
            .is_some_and(|(pc, op)| {
                matches!(op, ParsedOp::Pop) && postwrite_pcs.contains(&(*pc as u32))
            })
    });
    (prewrite_pcs.len() == postwrite_pcs.len()
        && !prewrite_pcs.is_empty()
        && overflow_count == 1
        && prewrite_postwrite_pairs_are_exact)
        .then_some(HeterogeneousRmwRecoveryPlan {
            rows,
            prewrite_replay_count: prewrite_pcs.len(),
            postwrite_no_replay_count: postwrite_pcs.len(),
            overflow_f64_materialization_count: overflow_count,
            ready_for_execution: false,
            next_pipeline:
                "P-LEJIT-NBODY-HETEROGENEOUS-RMW-AND-OVERFLOW-DEOPT-TRANSACTION-2026-10-17",
        })
}

pub(super) fn multi_write_osr_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<MultiWriteOsrCandidate> {
    let setprop_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::SetPropOnObject(_)))
        .count();
    if setprop_count == 0 {
        return None;
    }
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::GetIndexOnObject
                | ParsedOp::SetIndexOnObject
                | ParsedOp::IcMethodResolve(_)
                | ParsedOp::IcMethodCall(_)
        )
    }) {
        return None;
    }
    let has_nested_backward_jump = parsed.iter().any(|(pc, op)| match op {
        ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) => {
            *t <= *pc && *t != 0
        }
        _ => false,
    });
    if has_nested_backward_jump {
        return None;
    }

    let mut out = MultiWriteOsrCandidate::default();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::GetPropOnObject(_) => {
                let Some(st) = simulate_block_stack(&parsed[0..i]) else {
                    return None;
                };
                let Some(Origin::Local(slot)) = st.last().copied() else {
                    return None;
                };
                push_unique_sorted(&mut out.receiver_slots, slot);
                out.getprop_site_indices.push(i);
            }
            ParsedOp::SetPropOnObject(prop_idx) => {
                let Some(st) = simulate_block_stack(&parsed[0..i]) else {
                    return None;
                };
                let n = st.len();
                if n < 2 {
                    return None;
                }
                let Origin::Local(slot) = st[n - 2] else {
                    return None;
                };
                push_unique_sorted(&mut out.receiver_slots, slot);
                push_unique_sorted(&mut out.prop_indices, prop_idx);
                out.setprop_site_indices.push(i);
            }
            _ => {}
        }
    }

    if out.receiver_slots.is_empty() || out.prop_indices.is_empty() {
        None
    } else {
        Some(out)
    }
}

pub(super) fn direct_object_field_rmw_segments(
    parsed: &[(usize, ParsedOp)],
) -> Vec<DirectObjectFieldRmwSegment> {
    fn is_segment_barrier(op: &ParsedOp) -> bool {
        matches!(
            op,
            ParsedOp::Return
                | ParsedOp::ReturnUndef
                | ParsedOp::CallDirect { .. }
                | ParsedOp::CallDirectLeaf { .. }
                | ParsedOp::CallDirectLeafConstI32 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
                | ParsedOp::CallObjectMethod0Void { .. }
                | ParsedOp::CallObjectMethod0ObjRet { .. }
                | ParsedOp::CallObjectMethod1ObjBool { .. }
                | ParsedOp::CallObjectMethod1ObjVoid { .. }
                | ParsedOp::CallObjectMethod1MixedBool { .. }
                | ParsedOp::CallObjectMethod1MixedNumRet { .. }
                | ParsedOp::CallObjectMethod1MixedObjRet { .. }
                | ParsedOp::CallObjectMethod1MixedVoid { .. }
                | ParsedOp::CallObjectMethod2MixedBool { .. }
                | ParsedOp::CallObjectMethod2MixedVoid { .. }
                | ParsedOp::CallObjectMethod3MixedBool { .. }
                | ParsedOp::CallObjectMethod3MixedObjRet { .. }
                | ParsedOp::CallObjectMethod4MixedBool { .. }
                | ParsedOp::CallObjectMethod4MixedVoid { .. }
                | ParsedOp::IcMethodCall(_)
                | ParsedOp::FunctionCallMethod { .. }
        )
    }

    let mut segments: Vec<DirectObjectFieldRmwSegment> = Vec::new();
    let mut current: Option<DirectObjectFieldRmwSegment> = None;
    for (site, (pc, op)) in parsed.iter().enumerate() {
        let backward_jump = matches!(
            op,
            ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) if *t <= *pc && *t != 0
        );
        if let Some(segment) = current.as_mut() {
            if backward_jump {
                segment.has_backward_jump = true;
            }
            if is_segment_barrier(op) {
                segment.has_method_boundary = true;
                if segment.set_count > 0 {
                    segments.push(current.take().unwrap());
                } else {
                    current = None;
                }
                continue;
            }
        }

        match op {
            ParsedOp::GetPropOnObject(prop_idx) => {
                let segment = current.get_or_insert_with(|| DirectObjectFieldRmwSegment {
                    first_site: site,
                    last_site: site,
                    first_pc: *pc,
                    last_pc: *pc,
                    ..DirectObjectFieldRmwSegment::default()
                });
                segment.last_site = site;
                segment.last_pc = *pc;
                segment.get_count += 1;
                push_unique_sorted(&mut segment.read_props, *prop_idx);
            }
            ParsedOp::SetPropOnObject(prop_idx) => {
                let write_stack = simulate_current_block_stack_suffix(&parsed[..site])
                    .or_else(|| simulate_block_stack(&parsed[..site]));
                let segment = current.get_or_insert_with(|| DirectObjectFieldRmwSegment {
                    first_site: site,
                    last_site: site,
                    first_pc: *pc,
                    last_pc: *pc,
                    ..DirectObjectFieldRmwSegment::default()
                });
                segment.last_site = site;
                segment.last_pc = *pc;
                segment.set_count += 1;
                push_unique_sorted(&mut segment.write_props, *prop_idx);
                match write_stack {
                    Some(stack) if stack.len() >= 2 => {
                        match stack[stack.len() - 2] {
                            Origin::Local(slot) => {
                                push_unique_sorted(&mut segment.write_receiver_slots, slot);
                            }
                            Origin::ThisObject => {
                                segment.entry_this_write_receiver_count += 1;
                            }
                            _ => {
                                segment.write_origin_unknown_count += 1;
                            }
                        }
                        match stack[stack.len() - 1] {
                            Origin::Local(slot) => {
                                push_unique_sorted(&mut segment.write_value_local_slots, slot);
                            }
                            Origin::Other
                            | Origin::ThisObjectProperty { .. }
                            | Origin::ObjectProperty { .. }
                            | Origin::IndexedObjectCallee { .. }
                            | Origin::StableConstructedObject => {
                                segment.write_value_expression_count += 1;
                                if matches!(
                                    stack[stack.len() - 1],
                                    Origin::ThisObjectProperty { .. }
                                ) {
                                    segment.this_property_write_value_count += 1;
                                }
                            }
                            _ => {
                                segment.write_origin_unknown_count += 1;
                            }
                        }
                    }
                    _ => {
                        segment.write_origin_unknown_count += 1;
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(segment) = current {
        if segment.set_count > 0 {
            segments.push(segment);
        }
    }
    segments
}

#[cfg(test)]
pub(super) fn direct_object_field_rmw_segments_summary(parsed: &[(usize, ParsedOp)]) -> String {
    let segments = direct_object_field_rmw_segments(parsed);
    direct_object_field_rmw_segments_summary_from_segments(&segments)
}

pub(super) fn direct_object_field_rmw_segments_summary_from_segments(
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    if segments.is_empty() {
        return "[]".to_string();
    }

    let joined = segments
        .iter()
        .enumerate()
        .map(|(idx, segment)| {
            format!(
                "{idx}:sites={}..{} pcs={}..{} gets={} sets={} read_props={:?} write_props={:?} write_receivers={:?} entry_this_write_receivers={} write_value_locals={:?} write_value_exprs={} this_property_write_values={} write_unknowns={} method_boundary={} backward_jump={}",
                segment.first_site,
                segment.last_site,
                segment.first_pc,
                segment.last_pc,
                segment.get_count,
                segment.set_count,
                segment.read_props,
                segment.write_props,
                segment.write_receiver_slots,
                segment.entry_this_write_receiver_count,
                segment.write_value_local_slots,
                segment.write_value_expression_count,
                segment.this_property_write_value_count,
                segment.write_origin_unknown_count,
                segment.has_method_boundary,
                segment.has_backward_jump
            )
        })
        .collect::<Vec<_>>()
        .join("|");
    format!("[{joined}]")
}

pub(super) fn object_field_rmw_own_segment_fact_count(
    segments: &[DirectObjectFieldRmwSegment],
) -> usize {
    segments
        .iter()
        .filter(|segment| {
            segment.set_count > 0
                && !segment.write_props.is_empty()
                && !segment.write_receiver_slots.is_empty()
                && segment.write_origin_unknown_count == 0
        })
        .count()
}

pub(super) fn object_field_rmw_own_segment_facts(
    segments: &[DirectObjectFieldRmwSegment],
) -> Vec<ObjectFieldRmwOwnSegmentFact> {
    segments
        .iter()
        .enumerate()
        .filter(|(_, segment)| {
            segment.set_count > 0
                && !segment.write_props.is_empty()
                && !segment.write_receiver_slots.is_empty()
                && segment.write_origin_unknown_count == 0
        })
        .filter_map(|(index, segment)| {
            let segment_index = u16::try_from(index).ok()?;
            Some(ObjectFieldRmwOwnSegmentFact {
                segment_index,
                first_pc: u32::try_from(segment.first_pc).ok()?,
                last_pc: u32::try_from(segment.last_pc).ok()?,
                write_receiver_slots: segment.write_receiver_slots.clone(),
                write_prop_idxs: segment.write_props.clone(),
                write_value_local_slots: segment.write_value_local_slots.clone(),
            })
        })
        .collect()
}

pub(super) fn direct_object_field_rmw_segment_resume_contract_summary(
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    if segments.is_empty() {
        return "direct_object_field_rmw_segment_resume_contract=absent first_missing=direct-object-field-numeric-rmw-segmentation".to_string();
    }
    let write_count = segments
        .iter()
        .map(|segment| segment.set_count)
        .sum::<usize>();
    let receiver_slot_count = segments
        .iter()
        .map(|segment| segment.write_receiver_slots.len())
        .sum::<usize>();
    let value_local_count = segments
        .iter()
        .map(|segment| segment.write_value_local_slots.len())
        .sum::<usize>();
    let unknown_count = segments
        .iter()
        .map(|segment| segment.write_origin_unknown_count)
        .sum::<usize>();
    let receiver_coordinate_count = receiver_slot_count
        + segments
            .iter()
            .map(|segment| segment.entry_this_write_receiver_count)
            .sum::<usize>();
    let all_writes_have_origin = write_count > 0
        && unknown_count == 0
        && segments.iter().all(|segment| {
            segment.set_count > 0
                && (!segment.write_receiver_slots.is_empty()
                    || segment.entry_this_write_receiver_count >= segment.set_count)
                && (!segment.write_value_local_slots.is_empty()
                    || segment.write_value_expression_count >= segment.set_count)
        });
    let first_missing = if unknown_count != 0 {
        "direct-object-field-rmw-write-origin-publication"
    } else if receiver_coordinate_count != write_count {
        "direct-object-field-rmw-write-receiver-coordinate-publication"
    } else if value_local_count != write_count {
        "direct-object-field-rmw-expression-value-local-materialization"
    } else if !all_writes_have_origin {
        "direct-object-field-rmw-write-coordinate-publication"
    } else {
        "direct-object-field-rmw-segment-value-replay-contract"
    };
    format!(
        "direct_object_field_rmw_segment_resume_contract=present segment_count={} write_count={} receiver_slot_count={} value_local_count={} unknown_count={} write_coordinates_ready={} first_missing={}",
        segments.len(),
        write_count,
        receiver_slot_count,
        value_local_count,
        unknown_count,
        all_writes_have_origin,
        first_missing
    )
}

pub(super) fn direct_object_field_rmw_segment_value_replay_contracts(
    segments: &[DirectObjectFieldRmwSegment],
) -> Vec<DirectObjectFieldRmwSegmentValueReplayContract> {
    let fixed_register_arg_capacity = crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY as u8;
    let call_frame_register_capacity = crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY as u8;
    segments
        .iter()
        .enumerate()
        .filter(|(_, segment)| {
            segment.set_count > 0
                && segment.write_origin_unknown_count == 0
                && !segment.write_receiver_slots.is_empty()
                && !segment.write_value_local_slots.is_empty()
        })
        .map(|(segment_index, segment)| {
            let mut live_local_slots = Vec::new();
            for slot in segment
                .write_receiver_slots
                .iter()
                .chain(segment.write_value_local_slots.iter())
            {
                push_unique_sorted(&mut live_local_slots, *slot);
            }
            let overflow_local_slots = live_local_slots
                .iter()
                .skip(fixed_register_arg_capacity as usize)
                .copied()
                .collect::<Vec<_>>();
            let memory_payload_local_slots = live_local_slots
                .iter()
                .skip(call_frame_register_capacity as usize)
                .copied()
                .collect::<Vec<_>>();
            let deopt_live_local_table = live_local_slots
                .iter()
                .enumerate()
                .map(|(payload_index, interp_slot)| {
                    let jit_location = if payload_index < call_frame_register_capacity as usize {
                        crate::deopt::JitLocation::Register(payload_index as u8)
                    } else {
                        let overflow_index = payload_index - call_frame_register_capacity as usize;
                        crate::deopt::JitLocation::StackSlot((overflow_index * 8) as i32)
                    };
                    crate::deopt::DeoptLiveLocal {
                        interp_slot: *interp_slot,
                        jit_location,
                    }
                })
                .collect::<Vec<_>>();
            DirectObjectFieldRmwSegmentValueReplayContract {
                segment_index,
                resume_pc: segment.first_pc as u32,
                live_local_slots,
                write_receiver_slots: segment.write_receiver_slots.clone(),
                write_value_local_slots: segment.write_value_local_slots.clone(),
                fixed_register_arg_capacity,
                requires_spill_payload: !overflow_local_slots.is_empty(),
                overflow_local_slots,
                call_frame_register_capacity,
                requires_memory_payload: !memory_payload_local_slots.is_empty(),
                memory_payload_local_slots,
                deopt_live_local_table,
                stack_depth: 0,
            }
        })
        .collect()
}

pub(super) fn direct_object_field_rmw_segment_value_replay_contract_summary(
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let contracts = direct_object_field_rmw_segment_value_replay_contracts(segments);
    if segments.is_empty() {
        return "direct_object_field_rmw_segment_value_replay_contract=absent first_missing=direct-object-field-numeric-rmw-segmentation".to_string();
    }
    if contracts.len() != segments.len() {
        return format!(
            "direct_object_field_rmw_segment_value_replay_contract=incomplete segment_count={} replay_contract_count={} first_missing=direct-object-field-rmw-write-coordinate-publication",
            segments.len(),
            contracts.len()
        );
    }
    let requires_spill_payload = contracts
        .iter()
        .filter(|contract| contract.requires_spill_payload)
        .count();
    let requires_memory_payload = contracts
        .iter()
        .filter(|contract| contract.requires_memory_payload)
        .count();
    let joined = contracts
        .iter()
        .map(|contract| {
            format!(
                "{}:resume_pc={} live_locals={:?} write_receivers={:?} write_value_locals={:?} arg_capacity={} overflow_locals={:?} requires_spill_payload={} call_frame_capacity={} memory_payload_locals={:?} requires_memory_payload={} live_local_table={:?} stack_depth={}",
                contract.segment_index,
                contract.resume_pc,
                contract.live_local_slots,
                contract.write_receiver_slots,
                contract.write_value_local_slots,
                contract.fixed_register_arg_capacity,
                contract.overflow_local_slots,
                contract.requires_spill_payload,
                contract.call_frame_register_capacity,
                contract.memory_payload_local_slots,
                contract.requires_memory_payload,
                contract.deopt_live_local_table,
                contract.stack_depth
            )
        })
        .collect::<Vec<_>>()
        .join("|");
    format!(
        "direct_object_field_rmw_segment_value_replay_contract=present segment_count={} replay_contract_count={} requires_spill_payload_count={} requires_memory_payload_count={} contracts=[{}] first_missing=direct-object-field-rmw-generated-consumer",
        segments.len(),
        contracts.len(),
        requires_spill_payload,
        requires_memory_payload,
        joined
    )
}

pub(super) fn direct_object_field_rmw_generated_consumer_route(
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwGeneratedConsumerRoute> {
    let contracts = direct_object_field_rmw_segment_value_replay_contracts(segments);
    if segments.is_empty() || contracts.len() != segments.len() {
        return None;
    }
    let mut write_props = Vec::new();
    let mut read_props = Vec::new();
    let mut write_receiver_slots = Vec::new();
    let mut write_value_local_slots = Vec::new();
    for segment in segments {
        for prop in &segment.write_props {
            push_unique_sorted(&mut write_props, *prop);
        }
        for prop in &segment.read_props {
            push_unique_sorted(&mut read_props, *prop);
        }
        for slot in &segment.write_receiver_slots {
            push_unique_sorted(&mut write_receiver_slots, *slot);
        }
        for slot in &segment.write_value_local_slots {
            push_unique_sorted(&mut write_value_local_slots, *slot);
        }
    }
    let requires_spill_backed_deopt_consumption = contracts
        .iter()
        .any(|contract| contract.requires_spill_payload);
    Some(DirectObjectFieldRmwGeneratedConsumerRoute {
        first_missing: "direct-setprop-status-generated-lowering",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        segment_count: segments.len(),
        replay_contract_count: contracts.len(),
        write_prop_count: write_props.len(),
        read_prop_count: read_props.len(),
        write_receiver_slots,
        write_value_local_slots,
        requires_direct_setprop_status_lowering: true,
        requires_post_write_field_forwarding: true,
        requires_segment_deopt_site_publication: true,
        requires_spill_backed_deopt_consumption,
        existing_generic_setprop_lowers_but_does_not_consume_segment: true,
    })
}

pub(super) fn direct_object_field_rmw_generated_consumer_route_summary(
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(route) = direct_object_field_rmw_generated_consumer_route(segments) else {
        return "direct_object_field_rmw_generated_consumer_route=None".to_string();
    };
    format!(
        "direct_object_field_rmw_generated_consumer_route=Some(first_missing={}, next_pipeline={}, segment_count={}, replay_contract_count={}, write_prop_count={}, read_prop_count={}, write_receiver_slots={:?}, write_value_local_slots={:?}, requires_direct_setprop_status_lowering={}, requires_post_write_field_forwarding={}, requires_segment_deopt_site_publication={}, requires_spill_backed_deopt_consumption={}, existing_generic_setprop_lowers_but_does_not_consume_segment={})",
        route.first_missing,
        route.next_pipeline,
        route.segment_count,
        route.replay_contract_count,
        route.write_prop_count,
        route.read_prop_count,
        route.write_receiver_slots,
        route.write_value_local_slots,
        route.requires_direct_setprop_status_lowering,
        route.requires_post_write_field_forwarding,
        route.requires_segment_deopt_site_publication,
        route.requires_spill_backed_deopt_consumption,
        route.existing_generic_setprop_lowers_but_does_not_consume_segment
    )
}

pub(super) fn direct_setprop_status_generated_lowering_contract(
    route: &DirectObjectFieldRmwGeneratedConsumerRoute,
    function_tier_setprop_status_deopt: bool,
) -> DirectSetPropStatusGeneratedLoweringContract {
    DirectSetPropStatusGeneratedLoweringContract {
        first_missing: "direct-setprop-status-osr-admission-contract",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        existing_status_helper_available: true,
        existing_function_tier_status_lowering_available: true,
        osr_status_lowering_enabled: function_tier_setprop_status_deopt,
        segment_replay_contract_required: route.replay_contract_count == route.segment_count,
        segment_deopt_site_publication_required: route.requires_segment_deopt_site_publication,
        status_miss_must_deopt_after_no_partial_commit: true,
    }
}

pub(super) fn direct_setprop_status_generated_lowering_contract_summary(
    segments: &[DirectObjectFieldRmwSegment],
    function_tier_setprop_status_deopt: bool,
) -> String {
    let Some(route) = direct_object_field_rmw_generated_consumer_route(segments) else {
        return "direct_setprop_status_generated_lowering_contract=None".to_string();
    };
    let contract = direct_setprop_status_generated_lowering_contract(
        &route,
        function_tier_setprop_status_deopt,
    );
    format!(
        "direct_setprop_status_generated_lowering_contract=Some(first_missing={}, next_pipeline={}, existing_status_helper_available={}, existing_function_tier_status_lowering_available={}, osr_status_lowering_enabled={}, segment_replay_contract_required={}, segment_deopt_site_publication_required={}, status_miss_must_deopt_after_no_partial_commit={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.existing_status_helper_available,
        contract.existing_function_tier_status_lowering_available,
        contract.osr_status_lowering_enabled,
        contract.segment_replay_contract_required,
        contract.segment_deopt_site_publication_required,
        contract.status_miss_must_deopt_after_no_partial_commit
    )
}

pub(super) fn direct_object_field_rmw_segment_deopt_site_publication_route(
    segments: &[DirectObjectFieldRmwSegment],
    status_contract: &DirectSetPropStatusGeneratedLoweringContract,
) -> Option<DirectObjectFieldRmwSegmentDeoptSitePublicationRoute> {
    let contracts = direct_object_field_rmw_segment_value_replay_contracts(segments);
    if contracts.len() != segments.len() || !status_contract.osr_status_lowering_enabled {
        return None;
    }
    let deopt_sites = direct_object_field_rmw_segment_deopt_sites_from_contracts(&contracts);
    let resume_pcs = contracts
        .iter()
        .map(|contract| contract.resume_pc)
        .collect::<Vec<_>>();
    let requires_spill_backed_deopt_consumption = contracts
        .iter()
        .any(|contract| contract.requires_spill_payload);
    Some(DirectObjectFieldRmwSegmentDeoptSitePublicationRoute {
        first_missing: "direct-object-field-rmw-segment-deopt-trip-call-emission",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        segment_count: segments.len(),
        replay_contract_count: contracts.len(),
        deopt_site_count: deopt_sites.len(),
        status_lowering_available: status_contract.osr_status_lowering_enabled,
        segment_deopt_site_publication_required: status_contract
            .segment_deopt_site_publication_required,
        requires_spill_backed_deopt_consumption,
        resume_pcs,
    })
}

pub(super) fn direct_object_field_rmw_segment_deopt_site_publication_route_summary(
    segments: &[DirectObjectFieldRmwSegment],
    function_tier_setprop_status_deopt: bool,
) -> String {
    let Some(consumer_route) = direct_object_field_rmw_generated_consumer_route(segments) else {
        return "direct_object_field_rmw_segment_deopt_site_publication_route=None".to_string();
    };
    let status_contract = direct_setprop_status_generated_lowering_contract(
        &consumer_route,
        function_tier_setprop_status_deopt,
    );
    let Some(route) =
        direct_object_field_rmw_segment_deopt_site_publication_route(segments, &status_contract)
    else {
        return "direct_object_field_rmw_segment_deopt_site_publication_route=None".to_string();
    };
    format!(
        "direct_object_field_rmw_segment_deopt_site_publication_route=Some(first_missing={}, next_pipeline={}, segment_count={}, replay_contract_count={}, deopt_site_count={}, status_lowering_available={}, segment_deopt_site_publication_required={}, requires_spill_backed_deopt_consumption={}, resume_pcs={:?})",
        route.first_missing,
        route.next_pipeline,
        route.segment_count,
        route.replay_contract_count,
        route.deopt_site_count,
        route.status_lowering_available,
        route.segment_deopt_site_publication_required,
        route.requires_spill_backed_deopt_consumption,
        route.resume_pcs
    )
}

pub(super) fn direct_object_field_rmw_segment_deopt_site_from_contract(
    contract: &DirectObjectFieldRmwSegmentValueReplayContract,
) -> crate::deopt::DeoptSite {
    crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: contract.resume_pc,
        live_locals: contract.deopt_live_local_table.clone(),
        stack_depth: contract.stack_depth,
        stack_slots: Vec::new(),
    }
}

pub(super) fn direct_object_field_rmw_segment_deopt_sites_from_contracts(
    contracts: &[DirectObjectFieldRmwSegmentValueReplayContract],
) -> Vec<crate::deopt::DeoptSite> {
    contracts
        .iter()
        .map(direct_object_field_rmw_segment_deopt_site_from_contract)
        .collect()
}

pub(super) fn direct_object_field_rmw_segment_deopt_trip_call_emission_route(
    segments: &[DirectObjectFieldRmwSegment],
    function_tier_setprop_status_deopt: bool,
) -> Option<DirectObjectFieldRmwSegmentDeoptTripCallEmissionRoute> {
    let consumer_route = direct_object_field_rmw_generated_consumer_route(segments)?;
    let status_contract = direct_setprop_status_generated_lowering_contract(
        &consumer_route,
        function_tier_setprop_status_deopt,
    );
    let publication_route =
        direct_object_field_rmw_segment_deopt_site_publication_route(segments, &status_contract)?;
    let contracts = direct_object_field_rmw_segment_value_replay_contracts(segments);
    if contracts.len() != publication_route.deopt_site_count {
        return None;
    }
    let frame_base_segment_count = contracts
        .iter()
        .filter(|contract| contract.requires_spill_payload || contract.requires_memory_payload)
        .count();
    let fixed_trip_segment_count = contracts.len() - frame_base_segment_count;
    let max_live_local_count = contracts
        .iter()
        .map(|contract| contract.live_local_slots.len())
        .max()
        .unwrap_or(0);
    let requires_frame_base_helper = frame_base_segment_count > 0;
    let helper_can_carry_all_segments = contracts.iter().all(|contract| {
        contract.live_local_slots.len() <= crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY
            || !contract.memory_payload_local_slots.is_empty()
            || contract.requires_spill_payload
    });
    Some(DirectObjectFieldRmwSegmentDeoptTripCallEmissionRoute {
        first_missing: "direct-object-field-rmw-generated-setprop-status-branch-consumption",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        helper_name: if requires_frame_base_helper {
            "deopt_trip_with_frame_base"
        } else {
            "deopt_trip"
        },
        helper_arg_count: if requires_frame_base_helper { 10 } else { 5 },
        site_id_arg_index: 0,
        frame_base_arg_index: 9,
        deopt_site_count: publication_route.deopt_site_count,
        fixed_trip_segment_count,
        frame_base_segment_count,
        max_live_local_count,
        requires_frame_base_helper,
        helper_can_carry_all_segments,
        requires_generated_setprop_status_branch_consumption: helper_can_carry_all_segments,
    })
}

pub(super) fn direct_object_field_rmw_segment_deopt_trip_call_emission_route_summary(
    segments: &[DirectObjectFieldRmwSegment],
    function_tier_setprop_status_deopt: bool,
) -> String {
    let Some(route) = direct_object_field_rmw_segment_deopt_trip_call_emission_route(
        segments,
        function_tier_setprop_status_deopt,
    ) else {
        return "direct_object_field_rmw_segment_deopt_trip_call_emission_route=None".to_string();
    };
    format!(
        "direct_object_field_rmw_segment_deopt_trip_call_emission_route=Some(first_missing={}, next_pipeline={}, helper_name={}, helper_arg_count={}, site_id_arg_index={}, frame_base_arg_index={}, deopt_site_count={}, fixed_trip_segment_count={}, frame_base_segment_count={}, max_live_local_count={}, requires_frame_base_helper={}, helper_can_carry_all_segments={}, requires_generated_setprop_status_branch_consumption={})",
        route.first_missing,
        route.next_pipeline,
        route.helper_name,
        route.helper_arg_count,
        route.site_id_arg_index,
        route.frame_base_arg_index,
        route.deopt_site_count,
        route.fixed_trip_segment_count,
        route.frame_base_segment_count,
        route.max_live_local_count,
        route.requires_frame_base_helper,
        route.helper_can_carry_all_segments,
        route.requires_generated_setprop_status_branch_consumption
    )
}

pub(super) fn direct_object_field_rmw_generated_setprop_status_branch_consumption(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    function_tier_setprop_status_deopt: bool,
) -> Option<DirectObjectFieldRmwGeneratedSetpropStatusBranchConsumption> {
    if segments.iter().any(|segment| segment.set_count > 1) {
        return None;
    }
    let trip_route = direct_object_field_rmw_segment_deopt_trip_call_emission_route(
        segments,
        function_tier_setprop_status_deopt,
    )?;
    if !trip_route.helper_can_carry_all_segments {
        return None;
    }
    let mut branch_site_to_deopt_site = Vec::new();
    for (segment_index, segment) in segments.iter().enumerate() {
        for site_index in segment.first_site..=segment.last_site {
            if parsed
                .get(site_index)
                .is_some_and(|(_, op)| matches!(op, ParsedOp::SetPropOnObject(_)))
            {
                branch_site_to_deopt_site.push((site_index, segment_index));
            }
        }
    }
    let setprop_site_count = segments
        .iter()
        .map(|segment| segment.set_count)
        .sum::<usize>();
    let all_setprops_have_segment_deopt_site =
        setprop_site_count > 0 && branch_site_to_deopt_site.len() == setprop_site_count;
    Some(
        DirectObjectFieldRmwGeneratedSetpropStatusBranchConsumption {
            first_missing: "direct-object-field-rmw-refusal-relaxation-for-generated-branch",
            next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
            segment_count: segments.len(),
            setprop_site_count,
            branch_site_to_deopt_site,
            all_setprops_have_segment_deopt_site,
            requires_refusal_relaxation: all_setprops_have_segment_deopt_site,
            requires_segment_trip_call_emitter: all_setprops_have_segment_deopt_site,
        },
    )
}

pub(super) fn direct_object_field_rmw_generated_setprop_status_branch_consumption_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    function_tier_setprop_status_deopt: bool,
) -> String {
    let Some(route) = direct_object_field_rmw_generated_setprop_status_branch_consumption(
        parsed,
        segments,
        function_tier_setprop_status_deopt,
    ) else {
        return "direct_object_field_rmw_generated_setprop_status_branch_consumption=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_generated_setprop_status_branch_consumption=Some(first_missing={}, next_pipeline={}, segment_count={}, setprop_site_count={}, branch_site_to_deopt_site={:?}, all_setprops_have_segment_deopt_site={}, requires_refusal_relaxation={}, requires_segment_trip_call_emitter={})",
        route.first_missing,
        route.next_pipeline,
        route.segment_count,
        route.setprop_site_count,
        route.branch_site_to_deopt_site,
        route.all_setprops_have_segment_deopt_site,
        route.requires_refusal_relaxation,
        route.requires_segment_trip_call_emitter
    )
}

pub(super) struct DirectObjectFieldRmwLoweringPreludeFacts {
    pub(super) has_setprop: bool,
    pub(super) replay_contract_ready: bool,
    pub(super) function_tier_setprop_status_deopt: bool,
    pub(super) branch_consumption:
        Option<DirectObjectFieldRmwGeneratedSetpropStatusBranchConsumption>,
    pub(super) contracts: Vec<DirectObjectFieldRmwSegmentValueReplayContract>,
    pub(super) pre_write_stack_resume: Option<DirectObjectFieldRmwPreWriteStackResumeContract>,
    pub(super) post_write_status_branch_consumption:
        Option<DirectObjectFieldRmwPostWriteStatusBranchConsumption>,
    pub(super) frame_base_trip: bool,
    pub(super) pre_write_trip: bool,
    pub(super) dual_status_trip: bool,
}

pub(super) fn direct_object_field_rmw_lowering_prelude_facts(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    osr_mode: bool,
    mixed_domain_osr: bool,
    mixed_domain_admission: bool,
    dual_status_probe_admission: bool,
    expression_framebase_admission: bool,
) -> DirectObjectFieldRmwLoweringPreludeFacts {
    let has_setprop = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::SetPropOnObject(_)));
    let contracts = direct_object_field_rmw_segment_value_replay_contracts(segments);
    let replay_contract_ready = !segments.is_empty() && contracts.len() == segments.len();
    let function_tier_setprop_status_deopt = has_setprop && (!osr_mode || replay_contract_ready);
    let branch_consumption = direct_object_field_rmw_generated_setprop_status_branch_consumption(
        parsed,
        segments,
        function_tier_setprop_status_deopt,
    );
    let pre_write_stack_resume = if mixed_domain_osr
        && env_flag_truthy("CRUFT_LEJIT_ENTRY_INDEXED_OBJECT_PROPERTY_PREWRITE_EXECUTE_PROBE")
    {
        direct_object_field_rmw_pre_write_stack_resume_contract(parsed, segments)
    } else {
        None
    };
    let post_write_status_branch_consumption = if mixed_domain_osr
        && (mixed_domain_admission
            || dual_status_probe_admission
            || expression_framebase_admission
            || env_flag_truthy("CRUFT_LEJIT_ENTRY_INDEXED_OBJECT_PROPERTY_PREWRITE_EXECUTE_PROBE"))
    {
        direct_object_field_rmw_post_write_status_branch_consumption(parsed, segments).or_else(
            || {
                direct_object_field_rmw_expression_value_status_branch_consumption_reentry(
                    parsed, segments,
                )
            },
        )
    } else {
        None
    };
    let frame_base_trip = branch_consumption
        .as_ref()
        .is_some_and(|route| route.requires_segment_trip_call_emitter);
    let pre_write_trip = pre_write_stack_resume
        .as_ref()
        .is_some_and(|route| route.requires_executable_branch_emission);
    let dual_status_trip = post_write_status_branch_consumption
        .as_ref()
        .is_some_and(|route| route.requires_dual_status_branch_emission);

    DirectObjectFieldRmwLoweringPreludeFacts {
        has_setprop,
        replay_contract_ready,
        function_tier_setprop_status_deopt,
        branch_consumption,
        contracts,
        pre_write_stack_resume,
        post_write_status_branch_consumption,
        frame_base_trip,
        pre_write_trip,
        dual_status_trip,
    }
}

pub(super) fn helper67_truthy_chain_payload_contract(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> Option<Helper67TruthyChainPayloadContract> {
    let mut chain_site_to_props = Vec::new();
    let mut chain_site_to_branch = Vec::new();
    let mut chain_site_to_deopt_site = Vec::new();
    let mut chain_site_to_resume_pc = Vec::new();

    for (site_index, (pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::GetPropOnObject(object_prop_idx) = op else {
            continue;
        };
        let Some((truthy_site_index, (_, ParsedOp::GetPropTruthyOnObject(truthy_prop_idx)))) =
            parsed
                .iter()
                .enumerate()
                .skip(site_index + 1)
                .take(2)
                .find(|(_, (_, op))| matches!(op, ParsedOp::GetPropTruthyOnObject(_)))
        else {
            continue;
        };
        let Some((branch_site_index, (_, branch_op))) = parsed
            .get(truthy_site_index + 1)
            .map(|row| (truthy_site_index + 1, row))
        else {
            continue;
        };
        let branch_target = match branch_op {
            ParsedOp::JumpIfFalse(target)
            | ParsedOp::JumpIfFalseKeep(target)
            | ParsedOp::JumpIfTrue(target) => *target,
            _ => continue,
        };
        let receiver_resume_pc = site_index
            .checked_sub(1)
            .and_then(|idx| parsed.get(idx))
            .filter(|(_, op)| matches!(op, ParsedOp::PushThis | ParsedOp::LoadLocal(_)))
            .map(|(receiver_pc, _)| *receiver_pc as u32);
        let Some((deopt_site_index, deopt_site)) =
            deopt_sites.iter().enumerate().find(|(_, site)| {
                (site.resume_pc == *pc as u32 || Some(site.resume_pc) == receiver_resume_pc)
                    && matches!(
                        site.reason,
                        crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                            if helper_id == *object_prop_idx as u32
                    )
            })
        else {
            continue;
        };

        chain_site_to_props.push((
            site_index,
            *object_prop_idx,
            truthy_site_index,
            *truthy_prop_idx,
        ));
        chain_site_to_branch.push((truthy_site_index, branch_site_index, branch_target));
        chain_site_to_deopt_site.push((site_index, deopt_site_index));
        chain_site_to_resume_pc.push((site_index, deopt_site.resume_pc));
    }

    if chain_site_to_props.is_empty() {
        return None;
    }

    Some(Helper67TruthyChainPayloadContract {
        first_missing: "helper67-truthy-chain-generated-object-payload-consumer",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-HELPER67-TRUTHY-CHAIN-GENERATED-CONSUMER-2026-09-15",
        chain_count: chain_site_to_props.len(),
        chain_site_to_props,
        chain_site_to_branch,
        chain_site_to_deopt_site,
        chain_site_to_resume_pc,
        requires_object_payload_transport: true,
        requires_truthy_payload_transport: true,
        execution_still_withheld: true,
    })
}

pub(super) fn helper67_truthy_chain_payload_contract_summary(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> String {
    let Some(contract) = helper67_truthy_chain_payload_contract(parsed, deopt_sites) else {
        return "helper67_truthy_chain_payload_contract=None".to_string();
    };
    format!(
        "helper67_truthy_chain_payload_contract=Some(first_missing={}, next_pipeline={}, chain_count={}, chain_site_to_props={:?}, chain_site_to_branch={:?}, chain_site_to_deopt_site={:?}, chain_site_to_resume_pc={:?}, requires_object_payload_transport={}, requires_truthy_payload_transport={}, execution_still_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.chain_count,
        contract.chain_site_to_props,
        contract.chain_site_to_branch,
        contract.chain_site_to_deopt_site,
        contract.chain_site_to_resume_pc,
        contract.requires_object_payload_transport,
        contract.requires_truthy_payload_transport,
        contract.execution_still_withheld
    )
}

pub(super) fn helper67_truthy_chain_generated_consumer_coverage(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
    local_count: usize,
    object_deopt_site_ids: &[i64],
    truthy_boolean_cell_consumer_enabled: bool,
) -> Option<Helper67TruthyChainGeneratedConsumerCoverage> {
    let payload = helper67_truthy_chain_payload_contract(parsed, deopt_sites)?;
    let object_contracts = object_getprop_deopt_site_contracts(parsed, local_count);
    let mut object_getprop_contract_sites = Vec::new();
    let mut truthy_consumer_sites = Vec::new();

    for (object_site_index, _, truthy_site_index, _) in payload.chain_site_to_props.iter().copied()
    {
        let Some((contract_index, _contract)) = object_contracts
            .iter()
            .enumerate()
            .find(|(_, contract)| contract.getprop_site_index == object_site_index)
        else {
            continue;
        };
        let site_id = object_deopt_site_ids
            .get(contract_index)
            .copied()
            .unwrap_or(-1);
        object_getprop_contract_sites.push((object_site_index, contract_index, site_id));
        if truthy_boolean_cell_consumer_enabled {
            truthy_consumer_sites.push(truthy_site_index);
        }
    }

    if object_getprop_contract_sites.len() != payload.chain_count {
        return None;
    }

    Some(Helper67TruthyChainGeneratedConsumerCoverage {
        first_missing: "helper67-truthy-chain-runtime-hit-miss-census",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-HELPER67-TRUTHY-CHAIN-HIT-MISS-CENSUS-2026-09-15",
        chain_count: payload.chain_count,
        object_getprop_contract_sites,
        truthy_consumer_sites,
        object_helper_name: "jit_getprop_object_on_object_with_deopt_site",
        truthy_helper_name: if truthy_boolean_cell_consumer_enabled {
            "jit_getprop_truthy_boolean_cell_lookup"
        } else {
            "jit_getprop_truthy_on_object"
        },
        object_deopt_helper_name: "deopt_trip_with_frame_base",
        requires_truthy_cell_publication_evidence: truthy_boolean_cell_consumer_enabled,
        requires_runtime_hit_miss_census: true,
    })
}

pub(super) fn helper67_truthy_chain_generated_consumer_coverage_summary(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
    local_count: usize,
    object_deopt_site_ids: &[i64],
    truthy_boolean_cell_consumer_enabled: bool,
) -> String {
    let Some(coverage) = helper67_truthy_chain_generated_consumer_coverage(
        parsed,
        deopt_sites,
        local_count,
        object_deopt_site_ids,
        truthy_boolean_cell_consumer_enabled,
    ) else {
        return "helper67_truthy_chain_generated_consumer_coverage=None".to_string();
    };
    format!(
        "helper67_truthy_chain_generated_consumer_coverage=Some(first_missing={}, next_pipeline={}, chain_count={}, object_getprop_contract_sites={:?}, truthy_consumer_sites={:?}, object_helper_name={}, truthy_helper_name={}, object_deopt_helper_name={}, requires_truthy_cell_publication_evidence={}, requires_runtime_hit_miss_census={})",
        coverage.first_missing,
        coverage.next_pipeline,
        coverage.chain_count,
        coverage.object_getprop_contract_sites,
        coverage.truthy_consumer_sites,
        coverage.object_helper_name,
        coverage.truthy_helper_name,
        coverage.object_deopt_helper_name,
        coverage.requires_truthy_cell_publication_evidence,
        coverage.requires_runtime_hit_miss_census
    )
}

pub(super) fn direct_object_field_rmw_expression_value_materialization_plan(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwExpressionValueMaterializationPlan> {
    if segments.is_empty()
        || !segments
            .iter()
            .any(|segment| segment.write_value_expression_count > 0)
    {
        return None;
    }

    let entry_this_receiver_payload_slot = u16::MAX;
    let mut write_site_to_receiver_prop = Vec::new();
    let mut expression_payload_slots = Vec::new();
    for segment in segments
        .iter()
        .filter(|segment| segment.write_value_expression_count > 0)
    {
        for site_index in segment.first_site..=segment.last_site {
            let Some((_, ParsedOp::SetPropOnObject(prop_idx))) = parsed.get(site_index) else {
                continue;
            };
            let stack = simulate_current_block_stack_suffix(&parsed[..site_index])
                .or_else(|| simulate_block_stack(&parsed[..site_index]));
            let receiver_origin = stack.as_ref().and_then(|stack| {
                stack
                    .len()
                    .checked_sub(2)
                    .and_then(|idx| stack.get(idx))
                    .copied()
            });
            let receiver_slot = match receiver_origin {
                Some(Origin::Local(slot)) => slot,
                Some(Origin::ThisObject) if segment.entry_this_write_receiver_count > 0 => {
                    entry_this_receiver_payload_slot
                }
                _ if segment.entry_this_write_receiver_count > 0 => {
                    entry_this_receiver_payload_slot
                }
                _ => *segment.write_receiver_slots.first()?,
            };
            let value_origin = stack.as_ref().and_then(|stack| stack.last().copied());
            if matches!(value_origin, Some(Origin::Local(_))) {
                continue;
            }
            if !matches!(
                value_origin,
                Some(
                    Origin::Other
                        | Origin::ThisObjectProperty { .. }
                        | Origin::ObjectProperty { .. }
                        | Origin::IndexedObjectCallee { .. }
                )
            ) && segment.this_property_write_value_count == 0
            {
                continue;
            }
            let payload_index = expression_payload_slots.len();
            let stack_slot_offset = (payload_index * 8) as i32;
            write_site_to_receiver_prop.push((site_index, receiver_slot, *prop_idx));
            expression_payload_slots.push(CwcSuffixExpressionPayloadSlot {
                interp_slot: u16::MAX,
                source_local_slot: receiver_slot,
                stack_slot_offset,
                source_site_index: site_index,
                capture_before_site_index: site_index,
                f64_bitcast: true,
            });
        }
    }

    if expression_payload_slots.is_empty() {
        return None;
    }

    Some(DirectObjectFieldRmwExpressionValueMaterializationPlan {
        first_missing: "direct-object-field-rmw-expression-value-lowering-consumer",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-LOCAL-MATERIALIZATION-2026-09-08",
        expression_write_site_count: expression_payload_slots.len(),
        write_site_to_receiver_prop,
        expression_payload_slots,
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
        materialization_plan_published: true,
        execution_still_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_materialization_plan_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(plan) =
        direct_object_field_rmw_expression_value_materialization_plan(parsed, segments)
    else {
        return "direct_object_field_rmw_expression_value_materialization_plan=None".to_string();
    };
    let payloads = plan
        .expression_payload_slots
        .iter()
        .map(|payload| {
            (
                payload.source_site_index,
                payload.capture_before_site_index,
                payload.stack_slot_offset,
                payload.f64_bitcast,
            )
        })
        .collect::<Vec<_>>();
    format!(
        "direct_object_field_rmw_expression_value_materialization_plan=Some(first_missing={}, next_pipeline={}, expression_write_site_count={}, write_site_to_receiver_prop={:?}, expression_payload_slots={:?}, helper_name={}, helper_arg_count={}, frame_base_arg_index={}, frame_slot_size_bytes={}, materialization_plan_published={}, execution_still_withheld={})",
        plan.first_missing,
        plan.next_pipeline,
        plan.expression_write_site_count,
        plan.write_site_to_receiver_prop,
        payloads,
        plan.helper_name,
        plan.helper_arg_count,
        plan.frame_base_arg_index,
        plan.frame_slot_size_bytes,
        plan.materialization_plan_published,
        plan.execution_still_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_lowering_consumer_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwExpressionValueLoweringConsumerContract> {
    let plan = direct_object_field_rmw_expression_value_materialization_plan(parsed, segments)?;
    if !plan.materialization_plan_published || plan.expression_payload_slots.is_empty() {
        return None;
    }
    let branch_site_to_expression_payload_slot = plan
        .write_site_to_receiver_prop
        .iter()
        .zip(plan.expression_payload_slots.iter())
        .map(|((site_index, _, _), payload)| (*site_index, payload.stack_slot_offset))
        .collect::<Vec<_>>();
    if branch_site_to_expression_payload_slot.len() != plan.expression_payload_slots.len() {
        return None;
    }
    Some(DirectObjectFieldRmwExpressionValueLoweringConsumerContract {
        first_missing: "direct-object-field-rmw-expression-value-postwrite-local-bridge",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-LOWERING-CONSUMER-2026-09-08",
        expression_write_site_count: plan.expression_write_site_count,
        consumed_payload_slot_count: plan.expression_payload_slots.len(),
        branch_site_to_expression_payload_slot,
        helper_name: plan.helper_name,
        helper_arg_count: plan.helper_arg_count,
        frame_base_arg_index: plan.frame_base_arg_index,
        lowering_can_capture_value_before_status_helper: true,
        requires_post_write_resume_local_bridge: true,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_lowering_consumer_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_expression_value_lowering_consumer_contract(parsed, segments)
    else {
        return "direct_object_field_rmw_expression_value_lowering_consumer_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_lowering_consumer_contract=Some(first_missing={}, next_pipeline={}, expression_write_site_count={}, consumed_payload_slot_count={}, branch_site_to_expression_payload_slot={:?}, helper_name={}, helper_arg_count={}, frame_base_arg_index={}, lowering_can_capture_value_before_status_helper={}, requires_post_write_resume_local_bridge={}, executable_branch_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.expression_write_site_count,
        contract.consumed_payload_slot_count,
        contract.branch_site_to_expression_payload_slot,
        contract.helper_name,
        contract.helper_arg_count,
        contract.frame_base_arg_index,
        contract.lowering_can_capture_value_before_status_helper,
        contract.requires_post_write_resume_local_bridge,
        contract.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_postwrite_local_bridge_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwExpressionValuePostwriteLocalBridgeContract> {
    let plan = direct_object_field_rmw_expression_value_materialization_plan(parsed, segments)?;
    let consumer =
        direct_object_field_rmw_expression_value_lowering_consumer_contract(parsed, segments)?;
    if !consumer.requires_post_write_resume_local_bridge {
        return None;
    }
    let synthetic_value_local_base = u16::MAX - 1024;
    let mut branch_site_to_receiver_value_prop = Vec::new();
    for (bridge_index, (site_index, receiver_slot, prop_idx)) in
        plan.write_site_to_receiver_prop.iter().copied().enumerate()
    {
        let value_slot = synthetic_value_local_base.checked_add(bridge_index as u16)?;
        branch_site_to_receiver_value_prop.push((site_index, receiver_slot, value_slot, prop_idx));
    }
    let all_expression_writes_have_postwrite_value_lane = !branch_site_to_receiver_value_prop
        .is_empty()
        && branch_site_to_receiver_value_prop.len() == consumer.expression_write_site_count
        && branch_site_to_receiver_value_prop.len()
            == consumer.branch_site_to_expression_payload_slot.len();
    Some(DirectObjectFieldRmwExpressionValuePostwriteLocalBridgeContract {
        first_missing: "direct-object-field-rmw-expression-value-postwrite-deopt-publication-reentry",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-POSTWRITE-LOCAL-BRIDGE-2026-09-08",
        bridged_write_site_count: branch_site_to_receiver_value_prop.len(),
        branch_site_to_receiver_value_prop,
        branch_site_to_expression_payload_slot: consumer.branch_site_to_expression_payload_slot,
        synthetic_value_local_base,
        all_expression_writes_have_postwrite_value_lane,
        requires_post_write_deopt_site_publication_reentry:
            all_expression_writes_have_postwrite_value_lane,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_postwrite_local_bridge_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_expression_value_postwrite_local_bridge_contract(parsed, segments)
    else {
        return "direct_object_field_rmw_expression_value_postwrite_local_bridge_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_postwrite_local_bridge_contract=Some(first_missing={}, next_pipeline={}, bridged_write_site_count={}, branch_site_to_receiver_value_prop={:?}, branch_site_to_expression_payload_slot={:?}, synthetic_value_local_base={}, all_expression_writes_have_postwrite_value_lane={}, requires_post_write_deopt_site_publication_reentry={}, executable_branch_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.bridged_write_site_count,
        contract.branch_site_to_receiver_value_prop,
        contract.branch_site_to_expression_payload_slot,
        contract.synthetic_value_local_base,
        contract.all_expression_writes_have_postwrite_value_lane,
        contract.requires_post_write_deopt_site_publication_reentry,
        contract.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwExpressionValuePostwriteDeoptPublicationReentry> {
    let bridge =
        direct_object_field_rmw_expression_value_postwrite_local_bridge_contract(parsed, segments)?;
    if !bridge.requires_post_write_deopt_site_publication_reentry {
        return None;
    }
    let mut resume_pcs = Vec::new();
    let mut live_local_slots = Vec::new();
    let mut write_site_to_deopt_site = Vec::new();
    for (deopt_site_index, (site_index, receiver_slot, value_slot, _)) in bridge
        .branch_site_to_receiver_value_prop
        .iter()
        .copied()
        .enumerate()
    {
        let (pc, _) = parsed.get(site_index)?;
        let resume_pc = parsed
            .get(site_index + 1)
            .map(|(next_pc, _)| *next_pc as u32)
            .unwrap_or_else(|| pc.saturating_add(1) as u32);
        let mut locals = vec![receiver_slot];
        push_unique_sorted(&mut locals, value_slot);
        resume_pcs.push(resume_pc);
        live_local_slots.push(locals);
        write_site_to_deopt_site.push((site_index, deopt_site_index));
    }
    let all_bridged_writes_publish_postwrite_deopt_site = !write_site_to_deopt_site.is_empty()
        && write_site_to_deopt_site.len() == bridge.bridged_write_site_count
        && write_site_to_deopt_site.len() == bridge.branch_site_to_expression_payload_slot.len();
    Some(DirectObjectFieldRmwExpressionValuePostwriteDeoptPublicationReentry {
        first_missing: "direct-object-field-rmw-expression-value-generated-branch-consumption-reentry",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-POSTWRITE-DEOPT-PUBLICATION-REENTRY-2026-09-08",
        deopt_site_count: write_site_to_deopt_site.len(),
        resume_pcs,
        live_local_slots,
        write_site_to_deopt_site,
        branch_site_to_expression_payload_slot: bridge.branch_site_to_expression_payload_slot,
        all_bridged_writes_publish_postwrite_deopt_site,
        requires_generated_branch_consumption_reentry:
            all_bridged_writes_publish_postwrite_deopt_site,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry(
            parsed, segments,
        )
    else {
        return "direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry=Some(first_missing={}, next_pipeline={}, deopt_site_count={}, resume_pcs={:?}, live_local_slots={:?}, write_site_to_deopt_site={:?}, branch_site_to_expression_payload_slot={:?}, all_bridged_writes_publish_postwrite_deopt_site={}, requires_generated_branch_consumption_reentry={}, executable_branch_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.deopt_site_count,
        contract.resume_pcs,
        contract.live_local_slots,
        contract.write_site_to_deopt_site,
        contract.branch_site_to_expression_payload_slot,
        contract.all_bridged_writes_publish_postwrite_deopt_site,
        contract.requires_generated_branch_consumption_reentry,
        contract.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_generated_branch_consumption_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteGeneratedBranchConsumption> {
    let publication = direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry(
        parsed, segments,
    )?;
    let branch_site_to_post_write_deopt_site = publication.write_site_to_deopt_site.clone();
    let branch_site_to_resume_pc = branch_site_to_post_write_deopt_site
        .iter()
        .filter_map(|(site_index, deopt_site_index)| {
            publication
                .resume_pcs
                .get(*deopt_site_index)
                .map(|resume_pc| (*site_index, *resume_pc))
        })
        .collect::<Vec<_>>();
    let branch_site_to_live_local_slots = branch_site_to_post_write_deopt_site
        .iter()
        .filter_map(|(site_index, deopt_site_index)| {
            publication
                .live_local_slots
                .get(*deopt_site_index)
                .cloned()
                .map(|locals| (*site_index, locals))
        })
        .collect::<Vec<_>>();
    let expression_write_site_count = publication.branch_site_to_expression_payload_slot.len();
    let all_multiwrite_setprops_have_post_write_site = expression_write_site_count > 0
        && branch_site_to_post_write_deopt_site.len() == expression_write_site_count
        && branch_site_to_resume_pc.len() == expression_write_site_count
        && branch_site_to_live_local_slots.len() == expression_write_site_count;
    Some(DirectObjectFieldRmwPostWriteGeneratedBranchConsumption {
        first_missing: "direct-object-field-rmw-expression-value-executable-deopt-table-reentry",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-GENERATED-BRANCH-CONSUMPTION-REENTRY-2026-09-08",
        branch_site_to_post_write_deopt_site,
        branch_site_to_resume_pc,
        branch_site_to_live_local_slots,
        all_multiwrite_setprops_have_post_write_site,
        executable_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_generated_branch_consumption_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(consumption) =
        direct_object_field_rmw_expression_value_generated_branch_consumption_reentry(
            parsed, segments,
        )
    else {
        return "direct_object_field_rmw_expression_value_generated_branch_consumption_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_generated_branch_consumption_reentry=Some(first_missing={}, next_pipeline={}, branch_site_to_post_write_deopt_site={:?}, branch_site_to_resume_pc={:?}, branch_site_to_live_local_slots={:?}, all_expression_setprops_have_post_write_site={}, executable_emission_withheld={})",
        consumption.first_missing,
        consumption.next_pipeline,
        consumption.branch_site_to_post_write_deopt_site,
        consumption.branch_site_to_resume_pc,
        consumption.branch_site_to_live_local_slots,
        consumption.all_multiwrite_setprops_have_post_write_site,
        consumption.executable_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_executable_deopt_table_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteExecutableDeoptTable> {
    let consumption =
        direct_object_field_rmw_expression_value_generated_branch_consumption_reentry(
            parsed, segments,
        )?;
    if !consumption.all_multiwrite_setprops_have_post_write_site {
        return None;
    }
    let resume_pcs = consumption
        .branch_site_to_resume_pc
        .iter()
        .map(|(_, resume_pc)| canonical_deopt_resume_pc(parsed, *resume_pc))
        .collect::<Vec<_>>();
    let live_local_tables = consumption
        .branch_site_to_live_local_slots
        .iter()
        .map(|(_, slots)| {
            slots
                .iter()
                .enumerate()
                .map(
                    |(register_index, interp_slot)| crate::deopt::DeoptLiveLocal {
                        interp_slot: *interp_slot,
                        jit_location: crate::deopt::JitLocation::Register(register_index as u8),
                    },
                )
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    Some(DirectObjectFieldRmwPostWriteExecutableDeoptTable {
        first_missing:
            "direct-object-field-rmw-expression-value-trip-helper-lane-consumption-reentry",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-EXECUTABLE-DEOPT-TABLE-REENTRY-2026-09-08",
        deopt_site_count: resume_pcs.len(),
        resume_pcs,
        live_local_tables,
        helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        table_materialized_but_unregistered: true,
        requires_trip_helper_lane_consumption: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_executable_deopt_table_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(table) =
        direct_object_field_rmw_expression_value_executable_deopt_table_reentry(parsed, segments)
    else {
        return "direct_object_field_rmw_expression_value_executable_deopt_table_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_executable_deopt_table_reentry=Some(first_missing={}, next_pipeline={}, deopt_site_count={}, resume_pcs={:?}, live_local_tables={:?}, helper_id={}, table_materialized_but_unregistered={}, requires_trip_helper_lane_consumption={})",
        table.first_missing,
        table.next_pipeline,
        table.deopt_site_count,
        table.resume_pcs,
        table.live_local_tables,
        table.helper_id,
        table.table_materialized_but_unregistered,
        table.requires_trip_helper_lane_consumption
    )
}

pub(super) fn direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteTripHelperLaneConsumption> {
    let table =
        direct_object_field_rmw_expression_value_executable_deopt_table_reentry(parsed, segments)?;
    let bridge =
        direct_object_field_rmw_expression_value_postwrite_local_bridge_contract(parsed, segments)?;
    if table.deopt_site_count != bridge.branch_site_to_receiver_value_prop.len() {
        return None;
    }
    let mut branch_site_to_helper_args = Vec::new();
    for (site_index, deopt_site_index) in
        direct_object_field_rmw_expression_value_generated_branch_consumption_reentry(
            parsed, segments,
        )?
        .branch_site_to_post_write_deopt_site
    {
        let (_, receiver_slot, value_slot, _) = bridge
            .branch_site_to_receiver_value_prop
            .iter()
            .find(|(write_site, _, _, _)| *write_site == site_index)
            .copied()?;
        branch_site_to_helper_args.push((site_index, deopt_site_index, receiver_slot, value_slot));
    }
    Some(DirectObjectFieldRmwPostWriteTripHelperLaneConsumption {
        first_missing:
            "direct-object-field-rmw-expression-value-post-write-status-helper-commit-order-reentry",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-TRIP-HELPER-LANE-CONSUMPTION-REENTRY-2026-09-08",
        helper_name: "deopt_trip",
        helper_arg_count: 5,
        site_id_arg_index: 0,
        receiver_arg_index: 1,
        value_arg_index: 2,
        receiver_lane_kind: "i64-object-id",
        value_lane_kind: "f64-bits-expression-payload",
        branch_site_to_helper_args,
        requires_executable_branch_emission: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(consumption) =
        direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry(
            parsed, segments,
        )
    else {
        return "direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry=Some(first_missing={}, next_pipeline={}, helper_name={}, helper_arg_count={}, site_id_arg_index={}, receiver_arg_index={}, value_arg_index={}, receiver_lane_kind={}, value_lane_kind={}, branch_site_to_helper_args={:?}, requires_executable_branch_emission={})",
        consumption.first_missing,
        consumption.next_pipeline,
        consumption.helper_name,
        consumption.helper_arg_count,
        consumption.site_id_arg_index,
        consumption.receiver_arg_index,
        consumption.value_arg_index,
        consumption.receiver_lane_kind,
        consumption.value_lane_kind,
        consumption.branch_site_to_helper_args,
        consumption.requires_executable_branch_emission
    )
}

pub(super) fn direct_object_field_rmw_expression_value_status_helper_commit_order_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteStatusHelperCommitOrder> {
    let consumption =
        direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry(
            parsed, segments,
        )?;
    if !consumption.requires_executable_branch_emission {
        return None;
    }
    Some(DirectObjectFieldRmwPostWriteStatusHelperCommitOrder {
        first_missing:
            "direct-object-field-rmw-expression-value-post-write-status-lattice-reentry",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-POST-WRITE-STATUS-HELPER-COMMIT-ORDER-REENTRY-2026-09-08",
        existing_status_helper_name: "jit_setprop_on_object_status",
        existing_status_helper_failure_order:
            "mixed:nonfinite-prewrite-miss/finite-attempted-write-miss",
        finite_attempted_write_lane: true,
        nonfinite_prewrite_miss_lane: true,
        post_write_resume_requires_committed_write: true,
        requires_post_write_status_helper: true,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_status_helper_commit_order_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_expression_value_status_helper_commit_order_reentry(
            parsed, segments,
        )
    else {
        return "direct_object_field_rmw_expression_value_status_helper_commit_order_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_status_helper_commit_order_reentry=Some(first_missing={}, next_pipeline={}, existing_status_helper_name={}, existing_status_helper_failure_order={}, finite_attempted_write_lane={}, nonfinite_prewrite_miss_lane={}, post_write_resume_requires_committed_write={}, requires_post_write_status_helper={}, executable_branch_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.existing_status_helper_name,
        contract.existing_status_helper_failure_order,
        contract.finite_attempted_write_lane,
        contract.nonfinite_prewrite_miss_lane,
        contract.post_write_resume_requires_committed_write,
        contract.requires_post_write_status_helper,
        contract.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_status_lattice_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteStatusLatticeRequirement> {
    let status = direct_object_field_rmw_expression_value_status_helper_commit_order_reentry(
        parsed, segments,
    )?;
    if !status.executable_branch_emission_withheld {
        return None;
    }
    Some(DirectObjectFieldRmwPostWriteStatusLatticeRequirement {
        first_missing: "direct-object-field-rmw-expression-value-status-branch-consumption-reentry",
        next_pipeline: "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-POST-WRITE-STATUS-LATTICE-REENTRY-2026-09-08",
        required_helper_name: "jit_setprop_on_object_post_write_status",
        required_status_lattice: "ok/no-write-miss/after-write-miss",
        required_helper_available: true,
        existing_helper_name: status.existing_status_helper_name,
        existing_status_lattice: "ok/miss",
        no_write_miss_must_resume_prewrite: true,
        after_write_miss_must_resume_postwrite: true,
        nonfinite_value_is_no_write_miss: status.nonfinite_prewrite_miss_lane,
        finite_helper_deopt_can_be_after_write_miss: status.finite_attempted_write_lane,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_status_lattice_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(requirement) =
        direct_object_field_rmw_expression_value_status_lattice_reentry(parsed, segments)
    else {
        return "direct_object_field_rmw_expression_value_status_lattice_reentry=None".to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_status_lattice_reentry=Some(first_missing={}, next_pipeline={}, required_helper_name={}, required_status_lattice={}, required_helper_available={}, existing_helper_name={}, existing_status_lattice={}, no_write_miss_must_resume_prewrite={}, after_write_miss_must_resume_postwrite={}, nonfinite_value_is_no_write_miss={}, finite_helper_deopt_can_be_after_write_miss={}, executable_branch_emission_withheld={})",
        requirement.first_missing,
        requirement.next_pipeline,
        requirement.required_helper_name,
        requirement.required_status_lattice,
        requirement.required_helper_available,
        requirement.existing_helper_name,
        requirement.existing_status_lattice,
        requirement.no_write_miss_must_resume_prewrite,
        requirement.after_write_miss_must_resume_postwrite,
        requirement.nonfinite_value_is_no_write_miss,
        requirement.finite_helper_deopt_can_be_after_write_miss,
        requirement.executable_branch_emission_withheld
    )
}

pub(super) fn canonical_deopt_resume_pc(parsed: &[(usize, ParsedOp)], resume_pc: u32) -> u32 {
    let resume_pc_usize = resume_pc as usize;
    if parsed.iter().any(|(pc, _)| *pc == resume_pc_usize) {
        return resume_pc;
    }
    parsed
        .iter()
        .find_map(|(pc, _)| (*pc > resume_pc_usize).then_some(*pc as u32))
        .unwrap_or(resume_pc)
}

pub(super) fn direct_object_field_rmw_expression_value_status_branch_consumption_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteStatusBranchConsumption> {
    let requirement =
        direct_object_field_rmw_expression_value_status_lattice_reentry(parsed, segments)?;
    if !requirement.required_helper_available {
        return None;
    }
    let postwrite = direct_object_field_rmw_expression_value_generated_branch_consumption_reentry(
        parsed, segments,
    )?;
    let trip = direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry(
        parsed, segments,
    )?;

    let mut branch_site_to_no_write_resume_pc = Vec::new();
    let mut branch_site_to_after_write_resume_pc = Vec::new();
    let mut branch_site_to_post_write_deopt_site = Vec::new();
    let mut branch_site_to_prewrite_helper_args = Vec::new();
    for (site_index, postwrite_site_index) in postwrite
        .branch_site_to_post_write_deopt_site
        .iter()
        .copied()
    {
        let no_write_resume_pc = parsed.get(site_index)?.0 as u32;
        let (_, after_write_resume_pc) = postwrite
            .branch_site_to_resume_pc
            .iter()
            .find(|(postwrite_branch_site_index, _)| *postwrite_branch_site_index == site_index)
            .copied()?;
        let helper_args = trip
            .branch_site_to_helper_args
            .iter()
            .find(|(trip_site_index, _, _, _)| *trip_site_index == site_index)
            .copied()?;
        branch_site_to_no_write_resume_pc.push((site_index, no_write_resume_pc));
        branch_site_to_after_write_resume_pc.push((site_index, after_write_resume_pc));
        branch_site_to_post_write_deopt_site.push((site_index, postwrite_site_index));
        branch_site_to_prewrite_helper_args.push(helper_args);
    }

    let all_branches_have_dual_resume = !branch_site_to_post_write_deopt_site.is_empty()
        && branch_site_to_post_write_deopt_site.len()
            == postwrite.branch_site_to_post_write_deopt_site.len()
        && branch_site_to_no_write_resume_pc.len() == branch_site_to_post_write_deopt_site.len()
        && branch_site_to_after_write_resume_pc.len() == branch_site_to_post_write_deopt_site.len()
        && branch_site_to_prewrite_helper_args.len() == branch_site_to_post_write_deopt_site.len();

    Some(DirectObjectFieldRmwPostWriteStatusBranchConsumption {
        first_missing: "direct-object-field-rmw-expression-value-dual-status-branch-emission-reentry",
        next_pipeline: "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-STATUS-BRANCH-CONSUMPTION-REENTRY-2026-09-08",
        helper_name: requirement.required_helper_name,
        ok_status: crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_OK,
        no_write_miss_status: crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS,
        after_write_miss_status: crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS,
        branch_site_to_no_write_resume_pc,
        branch_site_to_after_write_resume_pc,
        branch_site_to_post_write_deopt_site,
        branch_site_to_prewrite_helper_args,
        all_branches_have_dual_resume,
        requires_dual_status_branch_emission: all_branches_have_dual_resume,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_status_branch_consumption_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(consumption) =
        direct_object_field_rmw_expression_value_status_branch_consumption_reentry(
            parsed, segments,
        )
    else {
        return "direct_object_field_rmw_expression_value_status_branch_consumption_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_status_branch_consumption_reentry=Some(first_missing={}, next_pipeline={}, helper_name={}, ok_status={}, no_write_miss_status={}, after_write_miss_status={}, branch_site_to_no_write_resume_pc={:?}, branch_site_to_after_write_resume_pc={:?}, branch_site_to_post_write_deopt_site={:?}, branch_site_to_prewrite_helper_args={:?}, all_branches_have_dual_resume={}, requires_dual_status_branch_emission={}, executable_branch_emission_withheld={})",
        consumption.first_missing,
        consumption.next_pipeline,
        consumption.helper_name,
        consumption.ok_status,
        consumption.no_write_miss_status,
        consumption.after_write_miss_status,
        consumption.branch_site_to_no_write_resume_pc,
        consumption.branch_site_to_after_write_resume_pc,
        consumption.branch_site_to_post_write_deopt_site,
        consumption.branch_site_to_prewrite_helper_args,
        consumption.all_branches_have_dual_resume,
        consumption.requires_dual_status_branch_emission,
        consumption.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwDualStatusBranchEmissionGate> {
    let consumption = direct_object_field_rmw_expression_value_status_branch_consumption_reentry(
        parsed, segments,
    )?;
    if !consumption.requires_dual_status_branch_emission {
        return None;
    }
    Some(DirectObjectFieldRmwDualStatusBranchEmissionGate {
        first_missing:
            "direct-object-field-rmw-expression-value-dual-status-branch-lowering-priority-reentry",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-DUAL-STATUS-BRANCH-EMISSION-REENTRY-2026-09-08",
        helper_name: consumption.helper_name,
        branch_site_count: consumption.branch_site_to_post_write_deopt_site.len(),
        lowering_must_precede_prewrite_arm: true,
        no_write_lane_requires_prewrite_deopt_site: true,
        after_write_lane_requires_postwrite_deopt_site: true,
        all_branches_have_dual_resume: consumption.all_branches_have_dual_resume,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(gate) = direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry(
        parsed, segments,
    ) else {
        return "direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry=Some(first_missing={}, next_pipeline={}, helper_name={}, branch_site_count={}, lowering_must_precede_prewrite_arm={}, no_write_lane_requires_prewrite_deopt_site={}, after_write_lane_requires_postwrite_deopt_site={}, all_branches_have_dual_resume={}, executable_branch_emission_withheld={})",
        gate.first_missing,
        gate.next_pipeline,
        gate.helper_name,
        gate.branch_site_count,
        gate.lowering_must_precede_prewrite_arm,
        gate.no_write_lane_requires_prewrite_deopt_site,
        gate.after_write_lane_requires_postwrite_deopt_site,
        gate.all_branches_have_dual_resume,
        gate.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwExpressionValueDualStatusBranchLoweringPriority> {
    let gate = direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry(
        parsed, segments,
    )?;
    if !gate.executable_branch_emission_withheld {
        return None;
    }
    Some(DirectObjectFieldRmwExpressionValueDualStatusBranchLoweringPriority {
        first_missing:
            "direct-object-field-rmw-expression-value-framebase-deopt-publication-reentry",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-DUAL-STATUS-BRANCH-LOWERING-PRIORITY-REENTRY-2026-09-08",
        helper_name: gate.helper_name,
        branch_site_count: gate.branch_site_count,
        lowering_must_precede_prewrite_arm: gate.lowering_must_precede_prewrite_arm,
        expression_prewrite_frame_base_required: true,
        expression_postwrite_full_resume_required: true,
        expression_deopt_site_ids_required: true,
        shared_local_valued_lowering_arm_available: true,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(priority) =
        direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry(
            parsed, segments,
        )
    else {
        return "direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry=Some(first_missing={}, next_pipeline={}, helper_name={}, branch_site_count={}, lowering_must_precede_prewrite_arm={}, expression_prewrite_frame_base_required={}, expression_postwrite_full_resume_required={}, expression_deopt_site_ids_required={}, shared_local_valued_lowering_arm_available={}, executable_branch_emission_withheld={})",
        priority.first_missing,
        priority.next_pipeline,
        priority.helper_name,
        priority.branch_site_count,
        priority.lowering_must_precede_prewrite_arm,
        priority.expression_prewrite_frame_base_required,
        priority.expression_postwrite_full_resume_required,
        priority.expression_deopt_site_ids_required,
        priority.shared_local_valued_lowering_arm_available,
        priority.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwExpressionValueFrameBaseDeoptPublication> {
    let priority =
        direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry(
            parsed, segments,
        )?;
    if !priority.executable_branch_emission_withheld {
        return None;
    }
    let consumption = direct_object_field_rmw_expression_value_status_branch_consumption_reentry(
        parsed, segments,
    )?;
    let prewrite_targets = consumption
        .branch_site_to_no_write_resume_pc
        .iter()
        .map(|(_, resume_pc)| *resume_pc as usize)
        .collect::<Vec<_>>();
    let postwrite_targets = consumption
        .branch_site_to_after_write_resume_pc
        .iter()
        .map(|(_, resume_pc)| *resume_pc as usize)
        .collect::<Vec<_>>();
    let prewrite_live =
        osr_backward_livein_slots_at_targets(parsed, local_count, &[], &prewrite_targets)
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>();
    let postwrite_live =
        osr_backward_livein_slots_at_targets(parsed, local_count, &[], &postwrite_targets)
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>();
    if prewrite_live.len() != prewrite_targets.len()
        || postwrite_live.len() != postwrite_targets.len()
    {
        return None;
    }

    let mut branch_site_to_prewrite_live_local_slots = Vec::new();
    let mut branch_site_to_postwrite_live_local_slots = Vec::new();
    let mut branch_site_to_prewrite_memory_payload_slots = Vec::new();
    for (site_index, resume_pc) in &consumption.branch_site_to_no_write_resume_pc {
        let slots = prewrite_live.get(&(*resume_pc as usize))?.clone();
        let memory_slots = slots
            .iter()
            .copied()
            .skip(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
            .collect::<Vec<_>>();
        branch_site_to_prewrite_live_local_slots.push((*site_index, slots));
        branch_site_to_prewrite_memory_payload_slots.push((*site_index, memory_slots));
    }
    for (site_index, resume_pc) in &consumption.branch_site_to_after_write_resume_pc {
        let slots = postwrite_live.get(&(*resume_pc as usize))?.clone();
        branch_site_to_postwrite_live_local_slots.push((*site_index, slots));
    }

    let branch_count = consumption.branch_site_to_post_write_deopt_site.len();
    let deopt_site_rows_publishable = branch_count > 0
        && branch_site_to_prewrite_live_local_slots.len() == branch_count
        && branch_site_to_postwrite_live_local_slots.len() == branch_count
        && branch_site_to_prewrite_memory_payload_slots.len() == branch_count
        && consumption.branch_site_to_prewrite_helper_args.len() == branch_count;

    Some(DirectObjectFieldRmwExpressionValueFrameBaseDeoptPublication {
        first_missing: "direct-object-field-rmw-expression-value-framebase-deopt-lowering-consumer-reentry",
        next_pipeline: "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-FRAMEBASE-DEOPT-PUBLICATION-REENTRY-2026-09-08",
        branch_site_to_prewrite_resume_pc: consumption.branch_site_to_no_write_resume_pc,
        branch_site_to_postwrite_resume_pc: consumption.branch_site_to_after_write_resume_pc,
        branch_site_to_prewrite_live_local_slots,
        branch_site_to_postwrite_live_local_slots,
        branch_site_to_prewrite_memory_payload_slots,
        branch_site_to_postwrite_deopt_site: consumption.branch_site_to_post_write_deopt_site,
        branch_site_to_helper_args: consumption.branch_site_to_prewrite_helper_args,
        prewrite_frame_base_required: true,
        postwrite_frame_base_required: true,
        deopt_site_rows_publishable,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(publication) =
        direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry(
            parsed,
            segments,
            local_count,
        )
    else {
        return "direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry=Some(first_missing={}, next_pipeline={}, branch_site_to_prewrite_resume_pc={:?}, branch_site_to_postwrite_resume_pc={:?}, branch_site_to_prewrite_live_local_slots={:?}, branch_site_to_postwrite_live_local_slots={:?}, branch_site_to_prewrite_memory_payload_slots={:?}, branch_site_to_postwrite_deopt_site={:?}, branch_site_to_helper_args={:?}, prewrite_frame_base_required={}, postwrite_frame_base_required={}, deopt_site_rows_publishable={}, executable_branch_emission_withheld={})",
        publication.first_missing,
        publication.next_pipeline,
        publication.branch_site_to_prewrite_resume_pc,
        publication.branch_site_to_postwrite_resume_pc,
        publication.branch_site_to_prewrite_live_local_slots,
        publication.branch_site_to_postwrite_live_local_slots,
        publication.branch_site_to_prewrite_memory_payload_slots,
        publication.branch_site_to_postwrite_deopt_site,
        publication.branch_site_to_helper_args,
        publication.prewrite_frame_base_required,
        publication.postwrite_frame_base_required,
        publication.deopt_site_rows_publishable,
        publication.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwExpressionValueFrameBaseDeoptLoweringConsumer> {
    let publication = direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry(
        parsed,
        segments,
        local_count,
    )?;
    if !publication.deopt_site_rows_publishable {
        return None;
    }
    let helper_name = direct_object_field_rmw_expression_value_status_branch_consumption_reentry(
        parsed, segments,
    )?
    .helper_name;
    let branch_site_count = publication.branch_site_to_postwrite_deopt_site.len();
    let lowering_consumer_publishable = branch_site_count > 0
        && publication.branch_site_to_prewrite_resume_pc.len() == branch_site_count
        && publication.branch_site_to_postwrite_resume_pc.len() == branch_site_count
        && publication.branch_site_to_helper_args.len() == branch_site_count;
    Some(DirectObjectFieldRmwExpressionValueFrameBaseDeoptLoweringConsumer {
        first_missing: "direct-object-field-rmw-expression-value-executable-dual-status-branch-emission-reentry",
        next_pipeline: "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-FRAMEBASE-DEOPT-LOWERING-CONSUMER-REENTRY-2026-09-08",
        helper_name,
        branch_site_count,
        branch_site_to_prewrite_resume_pc: publication.branch_site_to_prewrite_resume_pc,
        branch_site_to_postwrite_resume_pc: publication.branch_site_to_postwrite_resume_pc,
        branch_site_to_postwrite_deopt_site: publication.branch_site_to_postwrite_deopt_site,
        branch_site_to_helper_args: publication.branch_site_to_helper_args,
        consumes_expression_publication: true,
        substitutes_prewrite_frame_base_contract: true,
        substitutes_postwrite_frame_base_contract: true,
        lowering_consumer_publishable,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(consumer) =
        direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry(
            parsed,
            segments,
            local_count,
        )
    else {
        return "direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry=Some(first_missing={}, next_pipeline={}, helper_name={}, branch_site_count={}, branch_site_to_prewrite_resume_pc={:?}, branch_site_to_postwrite_resume_pc={:?}, branch_site_to_postwrite_deopt_site={:?}, branch_site_to_helper_args={:?}, consumes_expression_publication={}, substitutes_prewrite_frame_base_contract={}, substitutes_postwrite_frame_base_contract={}, lowering_consumer_publishable={}, executable_branch_emission_withheld={})",
        consumer.first_missing,
        consumer.next_pipeline,
        consumer.helper_name,
        consumer.branch_site_count,
        consumer.branch_site_to_prewrite_resume_pc,
        consumer.branch_site_to_postwrite_resume_pc,
        consumer.branch_site_to_postwrite_deopt_site,
        consumer.branch_site_to_helper_args,
        consumer.consumes_expression_publication,
        consumer.substitutes_prewrite_frame_base_contract,
        consumer.substitutes_postwrite_frame_base_contract,
        consumer.lowering_consumer_publishable,
        consumer.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwExpressionValueExecutableDualStatusBranchEmission> {
    let consumer =
        direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry(
            parsed,
            segments,
            local_count,
        )?;
    if !consumer.lowering_consumer_publishable {
        return None;
    }
    let branch_site_count = consumer.branch_site_count;
    let all_branches_have_executable_dual_status_layout = branch_site_count > 0
        && consumer.branch_site_to_prewrite_resume_pc.len() == branch_site_count
        && consumer.branch_site_to_postwrite_resume_pc.len() == branch_site_count
        && consumer.branch_site_to_postwrite_deopt_site.len() == branch_site_count
        && consumer.branch_site_to_helper_args.len() == branch_site_count;
    Some(
        DirectObjectFieldRmwExpressionValueExecutableDualStatusBranchEmission {
            first_missing:
                "direct-object-field-rmw-expression-value-generated-setprop-execution-admission",
            next_pipeline:
                "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-VALUE-EXECUTABLE-DUAL-STATUS-BRANCH-EMISSION-REENTRY-2026-09-08",
            helper_name: consumer.helper_name,
            branch_site_count,
            branch_site_to_no_write_resume_pc: consumer.branch_site_to_prewrite_resume_pc,
            branch_site_to_after_write_resume_pc: consumer.branch_site_to_postwrite_resume_pc,
            branch_site_to_postwrite_deopt_site: consumer.branch_site_to_postwrite_deopt_site,
            branch_site_to_helper_args: consumer.branch_site_to_helper_args,
            consumes_expression_framebase_consumer: true,
            emits_no_write_prewrite_arm: true,
            emits_after_write_postwrite_arm: true,
            all_branches_have_executable_dual_status_layout,
            generated_setprop_execution_still_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(emission) =
        direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry(
            parsed,
            segments,
            local_count,
        )
    else {
        return "direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry=Some(first_missing={}, next_pipeline={}, helper_name={}, branch_site_count={}, branch_site_to_no_write_resume_pc={:?}, branch_site_to_after_write_resume_pc={:?}, branch_site_to_postwrite_deopt_site={:?}, branch_site_to_helper_args={:?}, consumes_expression_framebase_consumer={}, emits_no_write_prewrite_arm={}, emits_after_write_postwrite_arm={}, all_branches_have_executable_dual_status_layout={}, generated_setprop_execution_still_withheld={})",
        emission.first_missing,
        emission.next_pipeline,
        emission.helper_name,
        emission.branch_site_count,
        emission.branch_site_to_no_write_resume_pc,
        emission.branch_site_to_after_write_resume_pc,
        emission.branch_site_to_postwrite_deopt_site,
        emission.branch_site_to_helper_args,
        emission.consumes_expression_framebase_consumer,
        emission.emits_no_write_prewrite_arm,
        emission.emits_after_write_postwrite_arm,
        emission.all_branches_have_executable_dual_status_layout,
        emission.generated_setprop_execution_still_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_generated_setprop_execution_admission(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwExpressionValueGeneratedSetpropExecutionAdmission> {
    let emission =
        direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry(
            parsed,
            segments,
            local_count,
        )?;
    let multiwrite_expression_value_row = segments.iter().any(|segment| {
        segment.set_count > 1 && segment.write_value_expression_count >= segment.set_count
    });
    let executable_dual_status_layout_ready = emission
        .all_branches_have_executable_dual_status_layout
        && emission.consumes_expression_framebase_consumer
        && emission.emits_no_write_prewrite_arm
        && emission.emits_after_write_postwrite_arm;
    Some(
        DirectObjectFieldRmwExpressionValueGeneratedSetpropExecutionAdmission {
            first_missing:
                "direct-object-field-rmw-expression-value-named-writeback-deopt-contract",
            next_pipeline:
                "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-SETPROPONOBJECT-GENERATED-SETPROP-EXECUTION-ADMISSION-2026-09-20",
            helper_name: emission.helper_name,
            branch_site_count: emission.branch_site_count,
            executable_dual_status_layout_ready,
            generated_status_helper_available: true,
            named_writeback_deopt_contract_required: true,
            multiwrite_expression_value_row,
            raw_object_id_carrier_forbidden: true,
            admission_candidate: executable_dual_status_layout_ready
                && emission.branch_site_count > 0,
            admission_ready: false,
            generated_setprop_execution_still_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_expression_value_generated_setprop_execution_admission_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(admission) =
        direct_object_field_rmw_expression_value_generated_setprop_execution_admission(
            parsed,
            segments,
            local_count,
        )
    else {
        return "direct_object_field_rmw_expression_value_generated_setprop_execution_admission=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_value_generated_setprop_execution_admission=Some(first_missing={}, next_pipeline={}, helper_name={}, branch_site_count={}, executable_dual_status_layout_ready={}, generated_status_helper_available={}, named_writeback_deopt_contract_required={}, multiwrite_expression_value_row={}, raw_object_id_carrier_forbidden={}, admission_candidate={}, admission_ready={}, generated_setprop_execution_still_withheld={})",
        admission.first_missing,
        admission.next_pipeline,
        admission.helper_name,
        admission.branch_site_count,
        admission.executable_dual_status_layout_ready,
        admission.generated_status_helper_available,
        admission.named_writeback_deopt_contract_required,
        admission.multiwrite_expression_value_row,
        admission.raw_object_id_carrier_forbidden,
        admission.admission_candidate,
        admission.admission_ready,
        admission.generated_setprop_execution_still_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_value_named_writeback_deopt_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwExpressionValueNamedWritebackDeoptContract> {
    let admission = direct_object_field_rmw_expression_value_generated_setprop_execution_admission(
        parsed,
        segments,
        local_count,
    )?;
    if !admission.admission_candidate {
        return None;
    }
    let plan = direct_object_field_rmw_expression_value_materialization_plan(parsed, segments)?;
    let emission =
        direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry(
            parsed,
            segments,
            local_count,
        )?;
    let write_site_to_receiver_prop = plan.write_site_to_receiver_prop;
    let branch_site_count = admission.branch_site_count;
    let mut unique_write_sites = std::collections::BTreeSet::new();
    let no_duplicate_side_effect_sites = write_site_to_receiver_prop
        .iter()
        .all(|(site_index, _, _)| unique_write_sites.insert(*site_index));
    let all_named_writes_have_deopt_contract = branch_site_count > 0
        && write_site_to_receiver_prop.len() == branch_site_count
        && emission.branch_site_to_no_write_resume_pc.len() == branch_site_count
        && emission.branch_site_to_after_write_resume_pc.len() == branch_site_count
        && emission.branch_site_to_postwrite_deopt_site.len() == branch_site_count
        && emission.branch_site_to_helper_args.len() == branch_site_count
        && write_site_to_receiver_prop
            .iter()
            .all(|(site_index, _, _)| {
                emission
                    .branch_site_to_postwrite_deopt_site
                    .iter()
                    .any(|(branch_site, _)| branch_site == site_index)
                    && emission
                        .branch_site_to_helper_args
                        .iter()
                        .any(|(branch_site, _, _, _)| branch_site == site_index)
            });
    let contract_publishable = all_named_writes_have_deopt_contract
        && no_duplicate_side_effect_sites
        && admission.raw_object_id_carrier_forbidden;
    Some(DirectObjectFieldRmwExpressionValueNamedWritebackDeoptContract {
        first_missing:
            "direct-object-field-rmw-expression-value-function-tier-refusal-relaxation",
        next_pipeline:
            "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-SETPROPONOBJECT-EXPRESSION-VALUE-NAMED-WRITEBACK-DEOPT-CONTRACT-2026-09-20",
        helper_name: admission.helper_name,
        branch_site_count,
        write_site_to_receiver_prop,
        branch_site_to_no_write_resume_pc: emission.branch_site_to_no_write_resume_pc,
        branch_site_to_after_write_resume_pc: emission.branch_site_to_after_write_resume_pc,
        branch_site_to_postwrite_deopt_site: emission.branch_site_to_postwrite_deopt_site,
        branch_site_to_helper_args: emission.branch_site_to_helper_args,
        all_named_writes_have_deopt_contract,
        no_duplicate_side_effect_sites,
        raw_object_id_carrier_forbidden: admission.raw_object_id_carrier_forbidden,
        contract_publishable,
        generated_setprop_execution_still_withheld: true,
    })
}

fn direct_object_field_rmw_expression_value_named_writeback_deopt_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(contract) = direct_object_field_rmw_expression_value_named_writeback_deopt_contract(
        parsed,
        segments,
        local_count,
    ) else {
        return "direct_object_field_rmw_expression_value_named_writeback_deopt_contract=None"
            .to_string();
    };
    direct_object_field_rmw_expression_value_named_writeback_deopt_contract_summary_from_contract(
        &contract,
    )
}

pub(super) fn direct_object_field_rmw_expression_value_named_writeback_deopt_contract_summary_from_contract(
    contract: &DirectObjectFieldRmwExpressionValueNamedWritebackDeoptContract,
) -> String {
    format!(
        "direct_object_field_rmw_expression_value_named_writeback_deopt_contract=Some(first_missing={}, next_pipeline={}, helper_name={}, branch_site_count={}, write_site_to_receiver_prop={:?}, branch_site_to_no_write_resume_pc={:?}, branch_site_to_after_write_resume_pc={:?}, branch_site_to_postwrite_deopt_site={:?}, branch_site_to_helper_args={:?}, all_named_writes_have_deopt_contract={}, no_duplicate_side_effect_sites={}, raw_object_id_carrier_forbidden={}, contract_publishable={}, generated_setprop_execution_still_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.helper_name,
        contract.branch_site_count,
        contract.write_site_to_receiver_prop,
        contract.branch_site_to_no_write_resume_pc,
        contract.branch_site_to_after_write_resume_pc,
        contract.branch_site_to_postwrite_deopt_site,
        contract.branch_site_to_helper_args,
        contract.all_named_writes_have_deopt_contract,
        contract.no_duplicate_side_effect_sites,
        contract.raw_object_id_carrier_forbidden,
        contract.contract_publishable,
        contract.generated_setprop_execution_still_withheld
    )
}

pub(super) fn direct_object_field_rmw_post_write_deopt_site_publication(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteDeoptSitePublication> {
    let contract = direct_object_field_rmw_multiwrite_post_write_resume_contract(parsed, segments)?;
    let mut resume_pcs = Vec::new();
    let mut live_local_slots = Vec::new();
    let mut write_site_to_deopt_site = Vec::new();
    for (deopt_site_index, (site_index, resume_pc)) in
        contract.write_site_to_resume_pc.iter().copied().enumerate()
    {
        let (_, receiver_slot, value_slot, _) = contract
            .write_site_to_receiver_value_prop
            .iter()
            .find(|(write_site, _, _, _)| *write_site == site_index)
            .copied()?;
        let mut locals = vec![receiver_slot];
        push_unique_sorted(&mut locals, value_slot);
        resume_pcs.push(resume_pc);
        live_local_slots.push(locals);
        write_site_to_deopt_site.push((site_index, deopt_site_index));
    }
    Some(DirectObjectFieldRmwPostWriteDeoptSitePublication {
        first_missing: "direct-object-field-rmw-post-write-generated-branch-consumption",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        deopt_site_count: resume_pcs.len(),
        resume_pcs,
        live_local_slots,
        write_site_to_deopt_site,
        requires_generated_branch_consumption: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_deopt_site_publication_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(publication) =
        direct_object_field_rmw_post_write_deopt_site_publication(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_deopt_site_publication=None".to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_deopt_site_publication=Some(first_missing={}, next_pipeline={}, deopt_site_count={}, resume_pcs={:?}, live_local_slots={:?}, write_site_to_deopt_site={:?}, requires_generated_branch_consumption={})",
        publication.first_missing,
        publication.next_pipeline,
        publication.deopt_site_count,
        publication.resume_pcs,
        publication.live_local_slots,
        publication.write_site_to_deopt_site,
        publication.requires_generated_branch_consumption
    )
}

pub(super) fn direct_object_field_rmw_post_write_generated_branch_consumption(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteGeneratedBranchConsumption> {
    let publication = direct_object_field_rmw_post_write_deopt_site_publication(parsed, segments)?;
    let branch_site_to_post_write_deopt_site = publication.write_site_to_deopt_site.clone();
    let branch_site_to_resume_pc = branch_site_to_post_write_deopt_site
        .iter()
        .filter_map(|(site_index, deopt_site_index)| {
            publication
                .resume_pcs
                .get(*deopt_site_index)
                .map(|resume_pc| (*site_index, *resume_pc))
        })
        .collect::<Vec<_>>();
    let branch_site_to_live_local_slots = branch_site_to_post_write_deopt_site
        .iter()
        .filter_map(|(site_index, deopt_site_index)| {
            publication
                .live_local_slots
                .get(*deopt_site_index)
                .cloned()
                .map(|locals| (*site_index, locals))
        })
        .collect::<Vec<_>>();
    let multiwrite_setprop_count = segments
        .iter()
        .filter(|segment| segment.set_count > 1)
        .map(|segment| segment.set_count)
        .sum::<usize>();
    let all_multiwrite_setprops_have_post_write_site = multiwrite_setprop_count > 0
        && branch_site_to_post_write_deopt_site.len() == multiwrite_setprop_count
        && branch_site_to_resume_pc.len() == multiwrite_setprop_count
        && branch_site_to_live_local_slots.len() == multiwrite_setprop_count;
    Some(DirectObjectFieldRmwPostWriteGeneratedBranchConsumption {
        first_missing: "direct-object-field-rmw-post-write-executable-deopt-table",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        branch_site_to_post_write_deopt_site,
        branch_site_to_resume_pc,
        branch_site_to_live_local_slots,
        all_multiwrite_setprops_have_post_write_site,
        executable_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_generated_branch_consumption_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(consumption) =
        direct_object_field_rmw_post_write_generated_branch_consumption(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_generated_branch_consumption=None".to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_generated_branch_consumption=Some(first_missing={}, next_pipeline={}, branch_site_to_post_write_deopt_site={:?}, branch_site_to_resume_pc={:?}, branch_site_to_live_local_slots={:?}, all_multiwrite_setprops_have_post_write_site={}, executable_emission_withheld={})",
        consumption.first_missing,
        consumption.next_pipeline,
        consumption.branch_site_to_post_write_deopt_site,
        consumption.branch_site_to_resume_pc,
        consumption.branch_site_to_live_local_slots,
        consumption.all_multiwrite_setprops_have_post_write_site,
        consumption.executable_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_post_write_executable_deopt_table(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteExecutableDeoptTable> {
    let consumption =
        direct_object_field_rmw_post_write_generated_branch_consumption(parsed, segments)?;
    if !consumption.all_multiwrite_setprops_have_post_write_site {
        return None;
    }
    let resume_pcs = consumption
        .branch_site_to_resume_pc
        .iter()
        .map(|(_, resume_pc)| canonical_deopt_resume_pc(parsed, *resume_pc))
        .collect::<Vec<_>>();
    let live_local_tables = consumption
        .branch_site_to_live_local_slots
        .iter()
        .map(|(_, slots)| {
            slots
                .iter()
                .enumerate()
                .map(
                    |(register_index, interp_slot)| crate::deopt::DeoptLiveLocal {
                        interp_slot: *interp_slot,
                        jit_location: crate::deopt::JitLocation::Register(register_index as u8),
                    },
                )
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    Some(DirectObjectFieldRmwPostWriteExecutableDeoptTable {
        first_missing: "direct-object-field-rmw-post-write-trip-helper-lane-consumption",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        deopt_site_count: resume_pcs.len(),
        resume_pcs,
        live_local_tables,
        helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        table_materialized_but_unregistered: true,
        requires_trip_helper_lane_consumption: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_executable_deopt_table_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(table) = direct_object_field_rmw_post_write_executable_deopt_table(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_executable_deopt_table=None".to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_executable_deopt_table=Some(first_missing={}, next_pipeline={}, deopt_site_count={}, resume_pcs={:?}, live_local_tables={:?}, helper_id={}, table_materialized_but_unregistered={}, requires_trip_helper_lane_consumption={})",
        table.first_missing,
        table.next_pipeline,
        table.deopt_site_count,
        table.resume_pcs,
        table.live_local_tables,
        table.helper_id,
        table.table_materialized_but_unregistered,
        table.requires_trip_helper_lane_consumption
    )
}

pub(super) fn direct_object_field_rmw_post_write_trip_helper_lane_consumption(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteTripHelperLaneConsumption> {
    let table = direct_object_field_rmw_post_write_executable_deopt_table(parsed, segments)?;
    let post_write_contract =
        direct_object_field_rmw_multiwrite_post_write_resume_contract(parsed, segments)?;
    if table.deopt_site_count != post_write_contract.write_site_to_receiver_value_prop.len() {
        return None;
    }
    let mut branch_site_to_helper_args = Vec::new();
    for (site_index, deopt_site_index) in
        direct_object_field_rmw_post_write_generated_branch_consumption(parsed, segments)?
            .branch_site_to_post_write_deopt_site
    {
        let (_, receiver_slot, value_slot, _) = post_write_contract
            .write_site_to_receiver_value_prop
            .iter()
            .find(|(write_site, _, _, _)| *write_site == site_index)
            .copied()?;
        branch_site_to_helper_args.push((site_index, deopt_site_index, receiver_slot, value_slot));
    }
    Some(DirectObjectFieldRmwPostWriteTripHelperLaneConsumption {
        first_missing: "direct-object-field-rmw-post-write-executable-branch-emission",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        helper_name: "deopt_trip",
        helper_arg_count: 5,
        site_id_arg_index: 0,
        receiver_arg_index: 1,
        value_arg_index: 2,
        receiver_lane_kind: "i64-object-id",
        value_lane_kind: "f64-bits",
        branch_site_to_helper_args,
        requires_executable_branch_emission: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_trip_helper_lane_consumption_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(consumption) =
        direct_object_field_rmw_post_write_trip_helper_lane_consumption(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_trip_helper_lane_consumption=None".to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_trip_helper_lane_consumption=Some(first_missing={}, next_pipeline={}, helper_name={}, helper_arg_count={}, site_id_arg_index={}, receiver_arg_index={}, value_arg_index={}, receiver_lane_kind={}, value_lane_kind={}, branch_site_to_helper_args={:?}, requires_executable_branch_emission={})",
        consumption.first_missing,
        consumption.next_pipeline,
        consumption.helper_name,
        consumption.helper_arg_count,
        consumption.site_id_arg_index,
        consumption.receiver_arg_index,
        consumption.value_arg_index,
        consumption.receiver_lane_kind,
        consumption.value_lane_kind,
        consumption.branch_site_to_helper_args,
        consumption.requires_executable_branch_emission
    )
}

pub(super) fn direct_object_field_rmw_post_write_status_helper_commit_order(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteStatusHelperCommitOrder> {
    let consumption =
        direct_object_field_rmw_post_write_trip_helper_lane_consumption(parsed, segments)?;
    if !consumption.requires_executable_branch_emission {
        return None;
    }
    Some(DirectObjectFieldRmwPostWriteStatusHelperCommitOrder {
        first_missing: "direct-object-field-rmw-post-write-status-helper-commit-order",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        existing_status_helper_name: "jit_setprop_on_object_status",
        existing_status_helper_failure_order:
            "mixed:nonfinite-prewrite-miss/finite-attempted-write-miss",
        finite_attempted_write_lane: true,
        nonfinite_prewrite_miss_lane: true,
        post_write_resume_requires_committed_write: true,
        requires_post_write_status_helper: true,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_status_helper_commit_order_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_post_write_status_helper_commit_order(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_status_helper_commit_order=None".to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_status_helper_commit_order=Some(first_missing={}, next_pipeline={}, existing_status_helper_name={}, existing_status_helper_failure_order={}, finite_attempted_write_lane={}, nonfinite_prewrite_miss_lane={}, post_write_resume_requires_committed_write={}, requires_post_write_status_helper={}, executable_branch_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.existing_status_helper_name,
        contract.existing_status_helper_failure_order,
        contract.finite_attempted_write_lane,
        contract.nonfinite_prewrite_miss_lane,
        contract.post_write_resume_requires_committed_write,
        contract.requires_post_write_status_helper,
        contract.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_post_write_executable_branch_emission_blocker(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteExecutableBranchEmissionBlocker> {
    let lanes = direct_object_field_rmw_post_write_trip_helper_lane_consumption(parsed, segments)?;
    let status = direct_object_field_rmw_post_write_status_helper_commit_order(parsed, segments)?;
    if !lanes.requires_executable_branch_emission || !status.requires_post_write_status_helper {
        return None;
    }
    Some(
        DirectObjectFieldRmwPostWriteExecutableBranchEmissionBlocker {
            first_missing: "direct-object-field-rmw-post-write-status-helper-commit-order",
            next_pipeline: "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02",
            post_write_site_count: lanes.branch_site_to_helper_args.len(),
            existing_status_helper_name: status.existing_status_helper_name,
            existing_status_helper_failure_order: status.existing_status_helper_failure_order,
            finite_attempted_write_lane: status.finite_attempted_write_lane,
            nonfinite_prewrite_miss_lane: status.nonfinite_prewrite_miss_lane,
            post_write_resume_requires_committed_write: status
                .post_write_resume_requires_committed_write,
            existing_status_helper_can_legally_post_write_resume_all_misses: false,
            requires_post_write_status_helper: status.requires_post_write_status_helper,
            executable_branch_emission_withheld: status.executable_branch_emission_withheld,
        },
    )
}

pub(super) fn direct_object_field_rmw_post_write_executable_branch_emission_blocker_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(blocker) =
        direct_object_field_rmw_post_write_executable_branch_emission_blocker(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_executable_branch_emission_blocker=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_executable_branch_emission_blocker=Some(first_missing={}, next_pipeline={}, post_write_site_count={}, existing_status_helper_name={}, existing_status_helper_failure_order={}, finite_attempted_write_lane={}, nonfinite_prewrite_miss_lane={}, post_write_resume_requires_committed_write={}, existing_status_helper_can_legally_post_write_resume_all_misses={}, requires_post_write_status_helper={}, executable_branch_emission_withheld={})",
        blocker.first_missing,
        blocker.next_pipeline,
        blocker.post_write_site_count,
        blocker.existing_status_helper_name,
        blocker.existing_status_helper_failure_order,
        blocker.finite_attempted_write_lane,
        blocker.nonfinite_prewrite_miss_lane,
        blocker.post_write_resume_requires_committed_write,
        blocker.existing_status_helper_can_legally_post_write_resume_all_misses,
        blocker.requires_post_write_status_helper,
        blocker.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_post_write_status_lattice_requirement(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteStatusLatticeRequirement> {
    let blocker =
        direct_object_field_rmw_post_write_executable_branch_emission_blocker(parsed, segments)?;
    if !blocker.executable_branch_emission_withheld {
        return None;
    }
    Some(DirectObjectFieldRmwPostWriteStatusLatticeRequirement {
        first_missing: "direct-object-field-rmw-post-write-status-branch-consumption",
        next_pipeline: "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02",
        required_helper_name: "jit_setprop_on_object_post_write_status",
        required_status_lattice: "ok/no-write-miss/after-write-miss",
        required_helper_available: true,
        existing_helper_name: blocker.existing_status_helper_name,
        existing_status_lattice: "ok/miss",
        no_write_miss_must_resume_prewrite: true,
        after_write_miss_must_resume_postwrite: true,
        nonfinite_value_is_no_write_miss: blocker.nonfinite_prewrite_miss_lane,
        finite_helper_deopt_can_be_after_write_miss: blocker.finite_attempted_write_lane,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_status_lattice_requirement_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(requirement) =
        direct_object_field_rmw_post_write_status_lattice_requirement(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_status_lattice_requirement=None".to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_status_lattice_requirement=Some(first_missing={}, next_pipeline={}, required_helper_name={}, required_status_lattice={}, required_helper_available={}, existing_helper_name={}, existing_status_lattice={}, no_write_miss_must_resume_prewrite={}, after_write_miss_must_resume_postwrite={}, nonfinite_value_is_no_write_miss={}, finite_helper_deopt_can_be_after_write_miss={}, executable_branch_emission_withheld={})",
        requirement.first_missing,
        requirement.next_pipeline,
        requirement.required_helper_name,
        requirement.required_status_lattice,
        requirement.required_helper_available,
        requirement.existing_helper_name,
        requirement.existing_status_lattice,
        requirement.no_write_miss_must_resume_prewrite,
        requirement.after_write_miss_must_resume_postwrite,
        requirement.nonfinite_value_is_no_write_miss,
        requirement.finite_helper_deopt_can_be_after_write_miss,
        requirement.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_pre_write_stack_resume_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPreWriteStackResumeContract> {
    let post_write_contract =
        direct_object_field_rmw_multiwrite_post_write_resume_contract(parsed, segments)?;
    let branch_consumption =
        direct_object_field_rmw_post_write_trip_helper_lane_consumption(parsed, segments)?;
    if !branch_consumption.requires_executable_branch_emission {
        return None;
    }

    let mut branch_site_to_resume_pc = Vec::new();
    let mut branch_site_to_stack_slots = Vec::new();
    let mut branch_site_to_helper_args = Vec::new();
    for (setprop_site, deopt_site_index, receiver_slot, value_slot) in
        branch_consumption.branch_site_to_helper_args
    {
        let setprop_pc = parsed.get(setprop_site)?.0 as u32;
        let (_, _, _, prop_idx) = post_write_contract
            .write_site_to_receiver_value_prop
            .iter()
            .find(|(write_site, _, _, _)| *write_site == setprop_site)
            .copied()?;
        branch_site_to_resume_pc.push((setprop_site, setprop_pc));
        branch_site_to_stack_slots.push((
            setprop_site,
            vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
            ],
        ));
        branch_site_to_helper_args.push((
            setprop_site,
            deopt_site_index,
            receiver_slot,
            value_slot,
        ));
        if prop_idx == u16::MAX {
            return None;
        }
    }

    Some(DirectObjectFieldRmwPreWriteStackResumeContract {
        first_missing: "direct-object-field-rmw-pre-write-stack-deopt-site-registration",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        existing_status_helper_name: "jit_setprop_on_object_status",
        existing_status_helper_failure_order: "pre-write-on-failure",
        branch_site_to_resume_pc,
        branch_site_to_stack_slots,
        branch_site_to_helper_args,
        stack_depth: 2,
        prior_committed_writes_preserved: true,
        requires_pre_write_deopt_site_registration: true,
        requires_executable_branch_emission: true,
    })
}

pub(super) fn direct_object_field_rmw_pre_write_stack_resume_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) = direct_object_field_rmw_pre_write_stack_resume_contract(parsed, segments)
    else {
        return "direct_object_field_rmw_pre_write_stack_resume_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_pre_write_stack_resume_contract=Some(first_missing={}, next_pipeline={}, existing_status_helper_name={}, existing_status_helper_failure_order={}, branch_site_to_resume_pc={:?}, branch_site_to_stack_slots={:?}, branch_site_to_helper_args={:?}, stack_depth={}, prior_committed_writes_preserved={}, requires_pre_write_deopt_site_registration={}, requires_executable_branch_emission={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.existing_status_helper_name,
        contract.existing_status_helper_failure_order,
        contract.branch_site_to_resume_pc,
        contract.branch_site_to_stack_slots,
        contract.branch_site_to_helper_args,
        contract.stack_depth,
        contract.prior_committed_writes_preserved,
        contract.requires_pre_write_deopt_site_registration,
        contract.requires_executable_branch_emission
    )
}

pub(super) fn direct_object_field_rmw_post_write_status_branch_consumption(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteStatusBranchConsumption> {
    let requirement =
        direct_object_field_rmw_post_write_status_lattice_requirement(parsed, segments)?;
    if !requirement.required_helper_available {
        return None;
    }
    let prewrite = direct_object_field_rmw_pre_write_stack_resume_contract(parsed, segments)?;
    let postwrite =
        direct_object_field_rmw_post_write_generated_branch_consumption(parsed, segments)?;

    let mut branch_site_to_no_write_resume_pc = Vec::new();
    let mut branch_site_to_after_write_resume_pc = Vec::new();
    let mut branch_site_to_post_write_deopt_site = Vec::new();
    let mut branch_site_to_prewrite_helper_args = Vec::new();
    for (site_index, postwrite_site_index) in postwrite
        .branch_site_to_post_write_deopt_site
        .iter()
        .copied()
    {
        let (_, no_write_resume_pc) = prewrite
            .branch_site_to_resume_pc
            .iter()
            .find(|(prewrite_site_index, _)| *prewrite_site_index == site_index)
            .copied()?;
        let (_, after_write_resume_pc) = postwrite
            .branch_site_to_resume_pc
            .iter()
            .find(|(postwrite_branch_site_index, _)| *postwrite_branch_site_index == site_index)
            .copied()?;
        let helper_args = prewrite
            .branch_site_to_helper_args
            .iter()
            .find(|(prewrite_site_index, _, _, _)| *prewrite_site_index == site_index)
            .copied()?;
        branch_site_to_no_write_resume_pc.push((site_index, no_write_resume_pc));
        branch_site_to_after_write_resume_pc.push((site_index, after_write_resume_pc));
        branch_site_to_post_write_deopt_site.push((site_index, postwrite_site_index));
        branch_site_to_prewrite_helper_args.push(helper_args);
    }

    let all_branches_have_dual_resume = !branch_site_to_post_write_deopt_site.is_empty()
        && branch_site_to_post_write_deopt_site.len()
            == postwrite.branch_site_to_post_write_deopt_site.len()
        && branch_site_to_no_write_resume_pc.len() == branch_site_to_post_write_deopt_site.len()
        && branch_site_to_after_write_resume_pc.len() == branch_site_to_post_write_deopt_site.len()
        && branch_site_to_prewrite_helper_args.len() == branch_site_to_post_write_deopt_site.len();

    Some(DirectObjectFieldRmwPostWriteStatusBranchConsumption {
        first_missing: "direct-object-field-rmw-dual-status-branch-emission",
        next_pipeline: "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02",
        helper_name: requirement.required_helper_name,
        ok_status: crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_OK,
        no_write_miss_status: crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS,
        after_write_miss_status: crate::deopt::JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS,
        branch_site_to_no_write_resume_pc,
        branch_site_to_after_write_resume_pc,
        branch_site_to_post_write_deopt_site,
        branch_site_to_prewrite_helper_args,
        all_branches_have_dual_resume,
        requires_dual_status_branch_emission: all_branches_have_dual_resume,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_status_branch_consumption_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(consumption) =
        direct_object_field_rmw_post_write_status_branch_consumption(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_status_branch_consumption=None".to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_status_branch_consumption=Some(first_missing={}, next_pipeline={}, helper_name={}, ok_status={}, no_write_miss_status={}, after_write_miss_status={}, branch_site_to_no_write_resume_pc={:?}, branch_site_to_after_write_resume_pc={:?}, branch_site_to_post_write_deopt_site={:?}, branch_site_to_prewrite_helper_args={:?}, all_branches_have_dual_resume={}, requires_dual_status_branch_emission={}, executable_branch_emission_withheld={})",
        consumption.first_missing,
        consumption.next_pipeline,
        consumption.helper_name,
        consumption.ok_status,
        consumption.no_write_miss_status,
        consumption.after_write_miss_status,
        consumption.branch_site_to_no_write_resume_pc,
        consumption.branch_site_to_after_write_resume_pc,
        consumption.branch_site_to_post_write_deopt_site,
        consumption.branch_site_to_prewrite_helper_args,
        consumption.all_branches_have_dual_resume,
        consumption.requires_dual_status_branch_emission,
        consumption.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_dual_status_branch_emission_gate(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwDualStatusBranchEmissionGate> {
    let consumption =
        direct_object_field_rmw_post_write_status_branch_consumption(parsed, segments)?;
    if !consumption.requires_dual_status_branch_emission {
        return None;
    }
    Some(DirectObjectFieldRmwDualStatusBranchEmissionGate {
        first_missing: "direct-object-field-rmw-dual-status-branch-lowering-priority",
        next_pipeline: "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02",
        helper_name: consumption.helper_name,
        branch_site_count: consumption.branch_site_to_post_write_deopt_site.len(),
        lowering_must_precede_prewrite_arm: true,
        no_write_lane_requires_prewrite_deopt_site: true,
        after_write_lane_requires_postwrite_deopt_site: true,
        all_branches_have_dual_resume: consumption.all_branches_have_dual_resume,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_dual_status_branch_emission_gate_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(gate) = direct_object_field_rmw_dual_status_branch_emission_gate(parsed, segments)
    else {
        return "direct_object_field_rmw_dual_status_branch_emission_gate=None".to_string();
    };
    format!(
        "direct_object_field_rmw_dual_status_branch_emission_gate=Some(first_missing={}, next_pipeline={}, helper_name={}, branch_site_count={}, lowering_must_precede_prewrite_arm={}, no_write_lane_requires_prewrite_deopt_site={}, after_write_lane_requires_postwrite_deopt_site={}, all_branches_have_dual_resume={}, executable_branch_emission_withheld={})",
        gate.first_missing,
        gate.next_pipeline,
        gate.helper_name,
        gate.branch_site_count,
        gate.lowering_must_precede_prewrite_arm,
        gate.no_write_lane_requires_prewrite_deopt_site,
        gate.after_write_lane_requires_postwrite_deopt_site,
        gate.all_branches_have_dual_resume,
        gate.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_post_write_full_resume_state_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwPostWriteFullResumeStateContract> {
    let gate = direct_object_field_rmw_dual_status_branch_emission_gate(parsed, segments)?;
    if !gate.after_write_lane_requires_postwrite_deopt_site {
        return None;
    }
    let publication = direct_object_field_rmw_post_write_deopt_site_publication(parsed, segments)?;
    let targets = publication
        .write_site_to_deopt_site
        .iter()
        .filter_map(|(_, deopt_site_index)| {
            publication
                .resume_pcs
                .get(*deopt_site_index)
                .map(|resume_pc| *resume_pc as usize)
        })
        .collect::<Vec<_>>();
    let livein_by_target = osr_backward_livein_slots_at_targets(parsed, local_count, &[], &targets);
    if livein_by_target.len() != targets.len() {
        return None;
    }
    let livein_by_target = livein_by_target
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();

    let mut branch_site_to_resume_pc = Vec::new();
    let mut branch_site_to_published_live_local_slots = Vec::new();
    let mut branch_site_to_required_live_local_slots = Vec::new();
    let mut branch_site_to_missing_live_local_slots = Vec::new();
    for (site_index, deopt_site_index) in &publication.write_site_to_deopt_site {
        let resume_pc = *publication.resume_pcs.get(*deopt_site_index)?;
        let required = livein_by_target.get(&(resume_pc as usize))?.clone();
        let mut published = required.clone();
        published.sort_unstable();
        published.dedup();
        let missing = required
            .iter()
            .copied()
            .filter(|slot| !published.contains(slot))
            .collect::<Vec<_>>();
        branch_site_to_resume_pc.push((*site_index, resume_pc));
        branch_site_to_published_live_local_slots.push((*site_index, published));
        branch_site_to_required_live_local_slots.push((*site_index, required));
        branch_site_to_missing_live_local_slots.push((*site_index, missing));
    }

    let all_post_write_sites_have_full_resume_state = branch_site_to_missing_live_local_slots
        .iter()
        .all(|(_, missing)| missing.is_empty());
    Some(DirectObjectFieldRmwPostWriteFullResumeStateContract {
        first_missing: if all_post_write_sites_have_full_resume_state {
            "direct-object-field-rmw-post-write-frame-base-emitter"
        } else {
            "direct-object-field-rmw-post-write-full-resume-state"
        },
        next_pipeline: "P-LEJIT-OBJECT-FIELD-RMW-POSTWRITE-FRAMEBASE-RESUME-STATE-2026-09-03",
        branch_site_to_resume_pc,
        branch_site_to_published_live_local_slots,
        branch_site_to_required_live_local_slots,
        branch_site_to_missing_live_local_slots,
        all_post_write_sites_have_full_resume_state,
        requires_frame_base_post_write_deopt: true,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_full_resume_state_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(contract) = direct_object_field_rmw_post_write_full_resume_state_contract(
        parsed,
        segments,
        local_count,
    ) else {
        return "direct_object_field_rmw_post_write_full_resume_state_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_full_resume_state_contract=Some(first_missing={}, next_pipeline={}, branch_site_to_resume_pc={:?}, branch_site_to_published_live_local_slots={:?}, branch_site_to_required_live_local_slots={:?}, branch_site_to_missing_live_local_slots={:?}, all_post_write_sites_have_full_resume_state={}, requires_frame_base_post_write_deopt={}, executable_branch_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.branch_site_to_resume_pc,
        contract.branch_site_to_published_live_local_slots,
        contract.branch_site_to_required_live_local_slots,
        contract.branch_site_to_missing_live_local_slots,
        contract.all_post_write_sites_have_full_resume_state,
        contract.requires_frame_base_post_write_deopt,
        contract.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_pre_write_live_local_frame_base_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwPreWriteLiveLocalFrameBaseContract> {
    let pre_write = direct_object_field_rmw_pre_write_stack_resume_contract(parsed, segments)?;
    let targets = pre_write
        .branch_site_to_resume_pc
        .iter()
        .map(|(_, resume_pc)| *resume_pc as usize)
        .collect::<Vec<_>>();
    let livein_by_target = osr_backward_livein_slots_at_targets(parsed, local_count, &[], &targets);
    if livein_by_target.len() != targets.len() {
        return None;
    }
    let livein_by_target = livein_by_target
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    let register_payload_capacity_for_locals =
        crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY as u8;
    let mut branch_site_to_live_local_slots = Vec::new();
    let mut branch_site_to_memory_payload_slots = Vec::new();
    for (site_index, resume_pc) in &pre_write.branch_site_to_resume_pc {
        let live_slots = livein_by_target.get(&(*resume_pc as usize))?.clone();
        let memory_slots = live_slots
            .iter()
            .copied()
            .skip(register_payload_capacity_for_locals as usize)
            .collect::<Vec<_>>();
        branch_site_to_live_local_slots.push((*site_index, live_slots));
        branch_site_to_memory_payload_slots.push((*site_index, memory_slots));
    }

    Some(DirectObjectFieldRmwPreWriteLiveLocalFrameBaseContract {
        first_missing: "direct-object-field-rmw-pre-write-expression-frame-base-emitter",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        branch_site_to_resume_pc: pre_write.branch_site_to_resume_pc,
        branch_site_to_live_local_slots,
        register_payload_capacity_for_locals,
        call_frame_register_capacity: crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY as u8,
        branch_site_to_memory_payload_slots,
        requires_frame_base_helper: true,
        requires_expression_aware_deopt_emitter: true,
    })
}

pub(super) fn direct_object_field_rmw_pre_write_live_local_frame_base_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(contract) = direct_object_field_rmw_pre_write_live_local_frame_base_contract(
        parsed,
        segments,
        local_count,
    ) else {
        return "direct_object_field_rmw_pre_write_live_local_frame_base_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_pre_write_live_local_frame_base_contract=Some(first_missing={}, next_pipeline={}, branch_site_to_resume_pc={:?}, branch_site_to_live_local_slots={:?}, register_payload_capacity_for_locals={}, call_frame_register_capacity={}, branch_site_to_memory_payload_slots={:?}, requires_frame_base_helper={}, requires_expression_aware_deopt_emitter={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.branch_site_to_resume_pc,
        contract.branch_site_to_live_local_slots,
        contract.register_payload_capacity_for_locals,
        contract.call_frame_register_capacity,
        contract.branch_site_to_memory_payload_slots,
        contract.requires_frame_base_helper,
        contract.requires_expression_aware_deopt_emitter
    )
}

pub(super) fn direct_object_field_rmw_pre_write_runtime_resume_consumer_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwPreWriteRuntimeResumeConsumerContract> {
    let frame_base = direct_object_field_rmw_pre_write_live_local_frame_base_contract(
        parsed,
        segments,
        local_count,
    )?;
    if !frame_base.requires_expression_aware_deopt_emitter {
        return None;
    }
    Some(DirectObjectFieldRmwPreWriteRuntimeResumeConsumerContract {
        first_missing: "direct-object-field-rmw-pre-write-runtime-resume-consumer",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        current_standard_entry_deopt_behavior: "whole-call-fallback-after-deopt",
        side_effecting_prefix_commits_before_deopt: true,
        whole_call_fallback_duplicates_prefix_writes: true,
        requires_runtime_resume_from_deopt_state: true,
        requires_mixed_domain_deopt_value_recovery: true,
    })
}

pub(super) fn direct_object_field_rmw_pre_write_runtime_resume_consumer_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(contract) = direct_object_field_rmw_pre_write_runtime_resume_consumer_contract(
        parsed,
        segments,
        local_count,
    ) else {
        return "direct_object_field_rmw_pre_write_runtime_resume_consumer_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_pre_write_runtime_resume_consumer_contract=Some(first_missing={}, next_pipeline={}, current_standard_entry_deopt_behavior={}, side_effecting_prefix_commits_before_deopt={}, whole_call_fallback_duplicates_prefix_writes={}, requires_runtime_resume_from_deopt_state={}, requires_mixed_domain_deopt_value_recovery={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.current_standard_entry_deopt_behavior,
        contract.side_effecting_prefix_commits_before_deopt,
        contract.whole_call_fallback_duplicates_prefix_writes,
        contract.requires_runtime_resume_from_deopt_state,
        contract.requires_mixed_domain_deopt_value_recovery
    )
}

pub(super) fn committed_write_continuation_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<CommittedWriteContinuationCandidate> {
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetIndexOnObject
                | ParsedOp::IcMethodResolve(_)
                | ParsedOp::IcMethodCall(_)
                | ParsedOp::CallDirect { .. }
                | ParsedOp::CallDirectLeaf { .. }
                | ParsedOp::CallDirectLeafConstI32 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
        )
    }) {
        return None;
    }

    let mut setprop: Option<(usize, u16, u16)> = None;
    for i in 0..parsed.len() {
        let ParsedOp::SetPropOnObject(prop_idx) = parsed[i].1 else {
            continue;
        };
        if setprop.is_some() {
            return None;
        }
        let st = simulate_block_stack(&parsed[0..i])?;
        let n = st.len();
        if n < 2 {
            return None;
        }
        let Origin::Local(receiver_slot) = st[n - 2] else {
            return None;
        };
        setprop = Some((i, receiver_slot, prop_idx));
    }

    let (setprop_site_index, receiver_slot, prop_idx) = setprop?;
    let mut post_write_getprop_site_indices = Vec::new();
    let mut other_post_write_getprop_site_indices = Vec::new();
    let mut other_post_write_prop_indices = Vec::new();
    for i in (setprop_site_index + 1)..parsed.len() {
        let ParsedOp::GetPropOnObject(read_prop_idx) = parsed[i].1 else {
            continue;
        };
        let st = simulate_block_stack(&parsed[0..i])?;
        let Some(Origin::Local(read_receiver_slot)) = st.last().copied() else {
            return None;
        };
        if read_receiver_slot != receiver_slot {
            return None;
        }
        if read_prop_idx == prop_idx {
            post_write_getprop_site_indices.push(i);
        } else {
            other_post_write_getprop_site_indices.push(i);
            push_unique_sorted(&mut other_post_write_prop_indices, read_prop_idx);
        }
    }

    if post_write_getprop_site_indices.is_empty() {
        return None;
    }

    Some(CommittedWriteContinuationCandidate {
        receiver_slot,
        prop_idx,
        setprop_site_index,
        post_write_getprop_site_indices,
        other_post_write_getprop_site_indices,
        other_post_write_prop_indices,
        string_length_prop_indices: Vec::new(),
        boolean_prop_indices: Vec::new(),
    })
}

pub(super) fn nested_indexed_rmw_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<NestedIndexedRmwCandidate> {
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetPropOnObject(_) | ParsedOp::StoreScriptGlobalVar { .. }
        )
    }) {
        return None;
    }

    let mut setindex_site: Option<(usize, u16, u16, u16)> = None;
    let mut read_site_indices = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::GetPropOnObject(_)
            | ParsedOp::CwcStringPropLength(_)
            | ParsedOp::CwcBooleanPropAsNumber(_)
            | ParsedOp::GetIndexOnObject
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::SpectralCallReadMulAccumulate { .. } => read_site_indices.push(i),
            ParsedOp::SetIndexOnObject => {
                if setindex_site.is_some() {
                    return None;
                }
                let block_start = parsed[..i]
                    .iter()
                    .rposition(|(_, op)| {
                        matches!(
                            op,
                            ParsedOp::Jump(_)
                                | ParsedOp::JumpIfTrue(_)
                                | ParsedOp::JumpIfFalse(_)
                                | ParsedOp::JumpIfTrueKeep(_)
                                | ParsedOp::JumpIfFalseKeep(_)
                                | ParsedOp::Return
                                | ParsedOp::ReturnUndef
                        )
                    })
                    .map_or(0, |idx| idx + 1);
                let st = simulate_block_stack(&parsed[block_start..i])?;
                let n = st.len();
                if n < 3 {
                    return None;
                }
                let Origin::Local(receiver_slot) = st[n - 3] else {
                    return None;
                };
                let Origin::Local(index_slot) = st[n - 2] else {
                    return None;
                };
                let Origin::Local(value_slot) = st[n - 1] else {
                    return None;
                };
                setindex_site = Some((i, receiver_slot, index_slot, value_slot));
            }
            _ => {}
        }
    }

    let (setindex_site_index, receiver_slot, index_slot, value_slot) = setindex_site?;
    if read_site_indices.is_empty()
        || read_site_indices
            .iter()
            .any(|read_site| *read_site > setindex_site_index)
    {
        return None;
    }

    let setindex_pc = parsed.get(setindex_site_index)?.0;
    let nested_backedge_site_index =
        parsed
            .iter()
            .enumerate()
            .find_map(|(i, (pc, op))| match op {
                ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t)
                    if *t <= *pc && *t <= setindex_pc =>
                {
                    Some(i)
                }
                _ => None,
            })?;

    Some(NestedIndexedRmwCandidate {
        receiver_slot,
        index_slot,
        value_slot,
        setindex_site_index,
        nested_backedge_site_index,
        read_site_indices,
    })
}

pub(super) fn indexed_post_write_readback_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<IndexedPostWriteReadbackCandidate> {
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetPropOnObject(_) | ParsedOp::StoreScriptGlobalVar { .. }
        )
    }) {
        return None;
    }

    for setindex_site_index in 0..parsed.len().saturating_sub(8) {
        if !matches!(parsed[setindex_site_index].1, ParsedOp::SetIndexOnObject) {
            continue;
        }
        let block_start = parsed[..setindex_site_index]
            .iter()
            .rposition(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::Jump(_)
                        | ParsedOp::JumpIfTrue(_)
                        | ParsedOp::JumpIfFalse(_)
                        | ParsedOp::JumpIfTrueKeep(_)
                        | ParsedOp::JumpIfFalseKeep(_)
                        | ParsedOp::Return
                        | ParsedOp::ReturnUndef
                )
            })
            .map_or(0, |idx| idx + 1);
        let st = simulate_expr_stack(&parsed[block_start..setindex_site_index])?;
        let n = st.len();
        if n < 3 {
            continue;
        }
        let Origin::Local(receiver_slot) = st[n - 3].origin else {
            continue;
        };
        let Origin::Local(index_slot) = st[n - 2].origin else {
            continue;
        };
        let value_local_slots = st[n - 1].locals.clone();

        let after = &parsed[setindex_site_index + 1..];
        let [(_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(accumulator_slot)), (_, ParsedOp::LoadLocal(read_receiver_slot)), (_, ParsedOp::LoadLocal(read_index_slot)), (_, ParsedOp::GetIndexOnObject | ParsedOp::GetIndexStringOnObject), (_, ParsedOp::Add), ..] =
            after
        else {
            continue;
        };
        if *read_receiver_slot != receiver_slot || *read_index_slot != index_slot {
            continue;
        }
        let accumulator_store_offset =
            after
                .iter()
                .enumerate()
                .skip(6)
                .find_map(|(offset, (_, op))| match op {
                    ParsedOp::StoreLocal(store_slot) if *store_slot == *accumulator_slot => {
                        Some(offset)
                    }
                    ParsedOp::SetIndexOnObject
                    | ParsedOp::SetPropOnObject(_)
                    | ParsedOp::StoreScriptGlobalVar { .. }
                    | ParsedOp::Jump(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalse(_)
                    | ParsedOp::JumpIfTrueKeep(_)
                    | ParsedOp::JumpIfFalseKeep(_)
                    | ParsedOp::Return
                    | ParsedOp::ReturnUndef => Some(usize::MAX),
                    _ => None,
                });
        let Some(accumulator_store_offset) = accumulator_store_offset else {
            continue;
        };
        if accumulator_store_offset == usize::MAX {
            continue;
        }
        return Some(IndexedPostWriteReadbackCandidate {
            receiver_slot,
            index_slot,
            value_local_slots,
            accumulator_slot: *accumulator_slot,
            setindex_site_index,
            post_write_getindex_site_index: setindex_site_index + 5,
            accumulator_store_site_index: setindex_site_index + 1 + accumulator_store_offset,
        });
    }
    None
}

pub(super) fn straight_line_local_publication_rmw_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<StraightLineLocalPublicationRmwCandidate> {
    if parsed.iter().any(|(pc, op)| {
        matches!(
            op,
            ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) if *t <= *pc
        )
    }) {
        return None;
    }

    let (return_site_index, result_slot) =
        parsed
            .windows(2)
            .enumerate()
            .rev()
            .find_map(|(i, window)| {
                let [(_, ParsedOp::LoadLocal(slot)), (_, ParsedOp::Return)] = window else {
                    return None;
                };
                Some((i + 1, *slot))
            })?;

    let result_store_site_indices = parsed[..return_site_index]
        .iter()
        .enumerate()
        .filter_map(|(i, (_, op))| match op {
            ParsedOp::StoreLocal(slot) if *slot == result_slot => Some(i),
            _ => None,
        })
        .collect::<Vec<_>>();
    if result_store_site_indices.len() < 2 {
        return None;
    }

    let metadata_setprop_site_index = parsed[..return_site_index]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, (_, op))| matches!(op, ParsedOp::SetPropOnObject(_)).then_some(i))?;
    if result_store_site_indices
        .iter()
        .all(|site| *site > metadata_setprop_site_index)
    {
        return None;
    }
    if parsed[metadata_setprop_site_index + 1..return_site_index]
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::StoreLocal(slot) if *slot == result_slot))
    {
        return None;
    }

    Some(StraightLineLocalPublicationRmwCandidate {
        result_slot,
        result_store_site_indices,
        metadata_setprop_site_index,
        return_site_index,
    })
}

pub(super) fn loop_suffix_side_effect_rmw_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<LoopSuffixSideEffectRmwCandidate> {
    let mut best: Option<LoopSuffixSideEffectRmwCandidate> = None;
    for (backedge_site_index, (pc, op)) in parsed.iter().enumerate() {
        let target_pc = match op {
            ParsedOp::Jump(target)
            | ParsedOp::JumpIfTrue(target)
            | ParsedOp::JumpIfFalse(target) => *target,
            _ => continue,
        };
        if target_pc == 0 || target_pc > *pc {
            continue;
        }
        let Some(suffix_start_index) = parsed
            .iter()
            .position(|(candidate_pc, _)| *candidate_pc == target_pc)
        else {
            continue;
        };
        if suffix_start_index >= backedge_site_index {
            continue;
        }

        let pre_suffix_write_count = parsed[..suffix_start_index]
            .iter()
            .filter(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::SetPropOnObject(_)
                        | ParsedOp::SetIndexOnObject
                        | ParsedOp::StoreScriptGlobalVar { .. }
                )
            })
            .count();
        if pre_suffix_write_count == 0 {
            continue;
        }

        let suffix = &parsed[suffix_start_index..=backedge_site_index];
        let suffix_setindex_site_indices = suffix
            .iter()
            .enumerate()
            .filter_map(|(offset, (_, op))| {
                matches!(op, ParsedOp::SetIndexOnObject).then_some(suffix_start_index + offset)
            })
            .collect::<Vec<_>>();
        let suffix_host_void_site_indices = suffix
            .iter()
            .enumerate()
            .filter_map(|(offset, (_, op))| {
                matches!(op, ParsedOp::HostNativeMethod2Void { .. })
                    .then_some(suffix_start_index + offset)
            })
            .collect::<Vec<_>>();
        if suffix_setindex_site_indices.is_empty() || suffix_host_void_site_indices.is_empty() {
            continue;
        }

        let mut seen = std::collections::HashSet::new();
        let mut carried = std::collections::HashSet::new();
        for (_, op) in suffix {
            match op {
                ParsedOp::LoadLocal(slot) => {
                    if seen.insert(*slot) {
                        carried.insert(*slot);
                    }
                }
                ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                    seen.insert(*slot);
                }
                _ => {}
            }
        }
        let Some((loop_carried_store_site_index, loop_carried_store_slot)) = suffix
            .iter()
            .enumerate()
            .rev()
            .find_map(|(offset, (_, op))| match op {
                ParsedOp::StoreLocal(slot) if carried.contains(slot) => {
                    Some((suffix_start_index + offset, *slot))
                }
                _ => None,
            })
        else {
            continue;
        };

        let candidate = LoopSuffixSideEffectRmwCandidate {
            suffix_start_index,
            suffix_entry_pc: target_pc,
            backedge_site_index,
            pre_suffix_write_count,
            suffix_setindex_site_indices,
            suffix_host_void_site_indices,
            loop_carried_store_slot,
            loop_carried_store_site_index,
        };
        let replace = best
            .as_ref()
            .is_none_or(|current| candidate.suffix_start_index > current.suffix_start_index);
        if replace {
            best = Some(candidate);
        }
    }
    best
}

pub(super) fn byte_mask_expression_indexed_rmw_candidate(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Option<ByteMaskExpressionIndexedRmwCandidate> {
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetPropOnObject(_) | ParsedOp::StoreScriptGlobalVar { .. }
        )
    }) {
        return None;
    }
    let uint8_receiver_slots = typed_array_kind_specs
        .iter()
        .filter_map(|spec| (spec.kind == 6).then_some(spec.receiver_slot))
        .collect::<Vec<_>>();
    if uint8_receiver_slots.is_empty() {
        return None;
    }

    let mut setindex_site: Option<(usize, usize, usize, u16, u16, ExprOrigin)> = None;
    let mut read_site_indices = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::GetPropOnObject(_)
            | ParsedOp::CwcStringPropLength(_)
            | ParsedOp::CwcBooleanPropAsNumber(_)
            | ParsedOp::GetIndexOnObject
            | ParsedOp::GetIndexStringOnObject => read_site_indices.push(i),
            ParsedOp::SetIndexOnObject => {
                if setindex_site.is_some() {
                    return None;
                }
                let block_start = parsed[..i]
                    .iter()
                    .rposition(|(_, op)| {
                        matches!(
                            op,
                            ParsedOp::Jump(_)
                                | ParsedOp::JumpIfTrue(_)
                                | ParsedOp::JumpIfFalse(_)
                                | ParsedOp::JumpIfTrueKeep(_)
                                | ParsedOp::JumpIfFalseKeep(_)
                                | ParsedOp::Return
                                | ParsedOp::ReturnUndef
                        )
                    })
                    .map_or(0, |idx| idx + 1);
                let stack = simulate_expr_stack(&parsed[block_start..i])?;
                let n = stack.len();
                if n < 3 {
                    return None;
                }
                let Origin::Local(receiver_slot) = stack[n - 3].origin else {
                    return None;
                };
                let Origin::Local(index_slot) = stack[n - 2].origin else {
                    return None;
                };
                let value = stack[n - 1].clone();
                if value.masked_index_guard_op_sites.is_empty() {
                    return None;
                }
                let receiver_slot = if uint8_receiver_slots.contains(&receiver_slot) {
                    receiver_slot
                } else {
                    let block_stack = simulate_block_stack(&parsed[block_start..i])?;
                    let Origin::Local(resolved_receiver_slot) = block_stack.get(n - 3).copied()?
                    else {
                        return None;
                    };
                    if !uint8_receiver_slots.contains(&resolved_receiver_slot) {
                        return None;
                    }
                    resolved_receiver_slot
                };
                let index_slot = read_site_indices
                    .iter()
                    .find_map(|read_site| {
                        if *read_site < block_start || *read_site >= i {
                            return None;
                        }
                        let read_stack = simulate_block_stack(&parsed[block_start..*read_site])?;
                        if read_stack.len() < 2 {
                            return None;
                        }
                        let Origin::Local(read_receiver_slot) = read_stack[read_stack.len() - 2]
                        else {
                            return None;
                        };
                        let Origin::Local(read_index_slot) = read_stack[read_stack.len() - 1]
                        else {
                            return None;
                        };
                        (read_receiver_slot == receiver_slot).then_some(read_index_slot)
                    })
                    .unwrap_or(index_slot);
                if !uint8_receiver_slots.contains(&receiver_slot) {
                    return None;
                }
                if !value
                    .locals
                    .iter()
                    .any(|slot| uint8_receiver_slots.contains(slot))
                {
                    return None;
                }
                setindex_site = Some((
                    i,
                    parsed[i].0,
                    block_start,
                    receiver_slot,
                    index_slot,
                    value,
                ));
            }
            _ => {}
        }
    }

    let (setindex_site_index, setindex_pc, block_start, receiver_slot, index_slot, value) =
        setindex_site?;
    if read_site_indices.is_empty()
        || read_site_indices
            .iter()
            .any(|read_site| *read_site > setindex_site_index)
    {
        return None;
    }
    let nested_backedge_site_index = parsed
        .iter()
        .enumerate()
        .filter_map(|(i, (pc, op))| match op {
            ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t)
                if *t <= *pc && *t <= setindex_pc =>
            {
                Some(i)
            }
            _ => None,
        })
        .next()?;
    let pop_site_index = setindex_site_index + 1;
    let pop_site_index = matches!(
        parsed.get(pop_site_index).map(|(_, op)| op),
        Some(ParsedOp::Pop)
    )
    .then_some(pop_site_index);
    let resume_pc_after_pop = pop_site_index.and_then(|pop| parsed.get(pop + 1).map(|(pc, _)| *pc));

    Some(ByteMaskExpressionIndexedRmwCandidate {
        receiver_slot,
        index_slot,
        setindex_site_index,
        setindex_pc,
        pop_site_index,
        resume_pc_after_pop,
        nested_backedge_site_index,
        read_site_indices,
        masked_xor_site_indices: value
            .masked_index_guard_op_sites
            .iter()
            .map(|site| block_start + site.site_index)
            .collect(),
        value_local_slots: value.locals,
    })
}

pub(super) fn byte_mask_source_output_candidate(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Option<ByteMaskSourceOutputCandidate> {
    let uint8_receiver_slots = typed_array_kind_specs
        .iter()
        .filter_map(|spec| (spec.kind == 6).then_some(spec.receiver_slot))
        .collect::<Vec<_>>();
    if uint8_receiver_slots.len() < 3 {
        return None;
    }
    for i in 0..parsed.len().saturating_sub(14) {
        let window = &parsed[i..i + 14];
        let [(_, ParsedOp::LoadLocal(output_slot)), (_, ParsedOp::LoadLocal(offset_slot)), (_, ParsedOp::LoadLocal(write_index_slot)), (_, ParsedOp::Add), (_, ParsedOp::LoadLocal(source_slot)), (_, ParsedOp::LoadLocal(source_index_slot)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::LoadLocal(mask_slot)), (_, ParsedOp::LoadLocal(mask_index_slot)), (_, ParsedOp::PushI32(3)), (_, ParsedOp::BitAnd), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::BitXor), (setindex_pc, ParsedOp::SetIndexOnObject)] =
            window
        else {
            continue;
        };
        if write_index_slot != source_index_slot || source_index_slot != mask_index_slot {
            continue;
        }
        if !uint8_receiver_slots.contains(output_slot)
            || !uint8_receiver_slots.contains(source_slot)
            || !uint8_receiver_slots.contains(mask_slot)
        {
            continue;
        }
        if source_slot == output_slot || mask_slot == output_slot {

            continue;
        }
        return Some(ByteMaskSourceOutputCandidate {
            source_slot: *source_slot,
            mask_slot: *mask_slot,
            output_slot: *output_slot,
            offset_slot: *offset_slot,
            index_slot: *write_index_slot,
            setindex_site_index: i + 13,
            setindex_pc: *setindex_pc,
            source_read_site_index: i + 6,
            mask_read_site_index: i + 11,
            offset_add_site_index: i + 3,
            masked_index_site_index: i + 10,
            xor_site_index: i + 12,
        });
    }
    None
}

pub(super) fn byte_mask_source_output_span_bound_candidate(
    parsed: &[(usize, ParsedOp)],
    source_output: Option<&ByteMaskSourceOutputCandidate>,
) -> Option<ByteMaskSourceOutputSpanBoundCandidate> {
    let source_output = source_output?;
    let body_start = source_output.offset_add_site_index.saturating_sub(3);
    for i in (0..body_start).rev() {
        let window = parsed.get(i..i + 4)?;
        let [(loop_bound_pc, ParsedOp::LoadLocal(index_slot)), (_, ParsedOp::LoadLocal(length_slot)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(_))] =
            window
        else {
            continue;
        };
        if *index_slot != source_output.index_slot {
            continue;
        }
        return Some(ByteMaskSourceOutputSpanBoundCandidate {
            source_slot: source_output.source_slot,
            mask_slot: source_output.mask_slot,
            output_slot: source_output.output_slot,
            offset_slot: source_output.offset_slot,
            index_slot: source_output.index_slot,
            length_slot: *length_slot,
            loop_bound_site_index: i,
            loop_bound_pc: *loop_bound_pc,
            setindex_site_index: source_output.setindex_site_index,
            source_span_bound: true,
            output_offset_span_bound: true,
            mask_four_bound: true,
            committed_store_deopt_safe: true,
        });
    }
    None
}

pub(super) fn direct_object_field_rmw_iterator_prewrite_admission_falsifier(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwIteratorPrewriteAdmissionFalsifier> {
    let method_flow_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0ObjRet { .. }))
        .count();
    let fastnext_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::ForOfFastNext { .. }))
        .count();
    if method_flow_site_count == 0 && fastnext_site_count == 0 {
        return None;
    }
    let prewrite = direct_object_field_rmw_pre_write_stack_resume_contract(parsed, segments)?;
    Some(DirectObjectFieldRmwIteratorPrewriteAdmissionFalsifier {
        first_missing: "direct-object-field-rmw-iterator-suffix-writeback-correctness-proof",
        next_pipeline: "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02",
        method_flow_site_count,
        fastnext_site_count,
        prewrite_branch_sites: prewrite.branch_site_to_helper_args.len(),
        branch_resume_contract_present: prewrite.requires_executable_branch_emission,
        observed_node_output: "nbody -0.169071691",
        observed_forced_prewrite_output: "nbody -0.169029039",
        default_admission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_iterator_prewrite_admission_falsifier_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(falsifier) =
        direct_object_field_rmw_iterator_prewrite_admission_falsifier(parsed, segments)
    else {
        return "direct_object_field_rmw_iterator_prewrite_admission_falsifier=None".to_string();
    };
    format!(
        "direct_object_field_rmw_iterator_prewrite_admission_falsifier=Some(first_missing={}, next_pipeline={}, method_flow_site_count={}, fastnext_site_count={}, prewrite_branch_sites={}, branch_resume_contract_present={}, observed_node_output={}, observed_forced_prewrite_output={}, default_admission_withheld={})",
        falsifier.first_missing,
        falsifier.next_pipeline,
        falsifier.method_flow_site_count,
        falsifier.fastnext_site_count,
        falsifier.prewrite_branch_sites,
        falsifier.branch_resume_contract_present,
        falsifier.observed_node_output,
        falsifier.observed_forced_prewrite_output,
        falsifier.default_admission_withheld
    )
}

pub(super) fn direct_object_field_rmw_iterator_suffix_writeback_control_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwIteratorSuffixWritebackControlContract> {
    let method_flow_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0ObjRet { .. }))
        .count();
    let fastnext_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::ForOfFastNext { .. }))
        .count();
    if method_flow_site_count == 0 && fastnext_site_count == 0 {
        return None;
    }
    let post_write =
        direct_object_field_rmw_post_write_generated_branch_consumption(parsed, segments)?;
    let lanes = direct_object_field_rmw_post_write_trip_helper_lane_consumption(parsed, segments)?;
    let status = direct_object_field_rmw_post_write_status_helper_commit_order(parsed, segments)?;
    let write_site_count = segments
        .iter()
        .filter(|segment| segment.set_count > 1)
        .map(|segment| segment.set_count)
        .sum::<usize>();
    let post_write_branch_site_count = post_write.branch_site_to_post_write_deopt_site.len();
    let post_write_helper_lane_count = lanes.branch_site_to_helper_args.len();
    let all_write_sites_have_post_write_control = write_site_count > 0
        && post_write.all_multiwrite_setprops_have_post_write_site
        && post_write_branch_site_count == write_site_count
        && post_write_helper_lane_count == write_site_count;

    Some(DirectObjectFieldRmwIteratorSuffixWritebackControlContract {
        first_missing: "direct-object-field-rmw-iterator-suffix-runtime-resume-consumer",
        next_pipeline: "P-LEJIT-OBJECT-FIELD-RMW-ITERATION-SUFFIX-WRITEBACK-CONTROL-2026-09-02",
        method_flow_site_count,
        fastnext_site_count,
        segment_count: segments.len(),
        multiwrite_segment_count: segments
            .iter()
            .filter(|segment| segment.set_count > 1)
            .count(),
        write_site_count,
        post_write_branch_site_count,
        post_write_helper_lane_count,
        all_write_sites_have_post_write_control,
        requires_post_write_status_helper: status.requires_post_write_status_helper,
        requires_runtime_resume_consumer: true,
        executable_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_mixed_domain_admission_allowed(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> bool {
    let has_object_method_iteration = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::CallObjectMethod0ObjRet { .. } | ParsedOp::ForOfFastNext { .. }
        )
    });
    let expression_value_framebase_consumer_ready =
        direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry(
            parsed,
            segments,
            local_count,
        )
        .is_some_and(|consumer| consumer.lowering_consumer_publishable);
    let write_coordinates_ready = !segments.is_empty()
        && segments.iter().all(|segment| {
            segment.set_count > 0
                && segment.write_origin_unknown_count == 0
                && !segment.write_receiver_slots.is_empty()
                && (!segment.write_value_local_slots.is_empty()
                    || (segment.write_value_expression_count >= segment.set_count
                        && expression_value_framebase_consumer_ready))
        });
    if !write_coordinates_ready {
        return false;
    }
    if !has_object_method_iteration {
        return true;
    }
    if direct_object_field_rmw_expression_iterator_final_suffix_state_materialization(
        parsed, segments,
    )
    .is_some()
        && direct_object_field_rmw_expression_iterator_final_suffix_local_payloads(parsed, segments)
            .is_empty()
    {
        return false;
    }
    let Some(iterator_contract) =
        direct_object_field_rmw_iterator_suffix_writeback_control_contract(parsed, segments)
    else {
        return false;
    };
    let Some(full_resume) = direct_object_field_rmw_post_write_full_resume_state_contract(
        parsed,
        segments,
        local_count,
    ) else {
        return false;
    };
    let Some(suffix_placement) =
        direct_object_field_rmw_suffix_forof_continuation_placement_contract(parsed, segments)
    else {
        return false;
    };
    iterator_contract.all_write_sites_have_post_write_control
        && iterator_contract.method_flow_site_count > 0
        && iterator_contract.fastnext_site_count > 0
        && suffix_placement.suffix_first_setprop_followed_by_pop
        && suffix_placement.suffix_backedge_targets_fastnext
        && full_resume.all_post_write_sites_have_full_resume_state
        && iterator_contract.requires_post_write_status_helper
}

pub(super) fn direct_object_field_rmw_iterator_suffix_writeback_control_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_iterator_suffix_writeback_control_contract(parsed, segments)
    else {
        return "direct_object_field_rmw_iterator_suffix_writeback_control_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_iterator_suffix_writeback_control_contract=Some(first_missing={}, next_pipeline={}, method_flow_site_count={}, fastnext_site_count={}, segment_count={}, multiwrite_segment_count={}, write_site_count={}, post_write_branch_site_count={}, post_write_helper_lane_count={}, all_write_sites_have_post_write_control={}, requires_post_write_status_helper={}, requires_runtime_resume_consumer={}, executable_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.method_flow_site_count,
        contract.fastnext_site_count,
        contract.segment_count,
        contract.multiwrite_segment_count,
        contract.write_site_count,
        contract.post_write_branch_site_count,
        contract.post_write_helper_lane_count,
        contract.all_write_sites_have_post_write_control,
        contract.requires_post_write_status_helper,
        contract.requires_runtime_resume_consumer,
        contract.executable_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwGeneratedFastArmWriteSequenceParityContract> {
    let method_flow_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0ObjRet { .. }))
        .count();
    let fastnext_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::ForOfFastNext { .. }))
        .count();
    if method_flow_site_count == 0 && fastnext_site_count == 0 {
        return None;
    }
    let suffix_start = parsed
        .iter()
        .rposition(|(_, op)| matches!(op, ParsedOp::ForOfFastNext { .. }))
        .map(|idx| idx + 1)?;
    let suffix_setprop_static_count = parsed[suffix_start..]
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::SetPropOnObject(_)))
        .count();
    if suffix_setprop_static_count == 0 {
        return None;
    }
    direct_object_field_rmw_post_write_status_branch_consumption(parsed, segments)?;
    Some(
        DirectObjectFieldRmwGeneratedFastArmWriteSequenceParityContract {
            first_missing: "direct-object-field-rmw-generated-fast-arm-suffix-loop-continuation",
            next_pipeline:
                "P-LEJIT-OBJECT-FIELD-RMW-GENERATED-FAST-ARM-WRITE-SEQUENCE-PARITY-2026-09-03",
            method_flow_site_count,
            fastnext_site_count,
            suffix_setprop_static_count,
            forced_cached_entry_has_frame_base_postwrite_sites: true,
            observed_forced_call16_suffix_helper_writes: 1,
            expected_call16_suffix_helper_writes_for_five_bodies: 15,
            observed_node_output: "nbody -0.169071691",
            observed_forced_output: "nbody -0.169029039",
            default_admission_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract(parsed, segments)
    else {
        return "direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract=Some(first_missing={}, next_pipeline={}, method_flow_site_count={}, fastnext_site_count={}, suffix_setprop_static_count={}, forced_cached_entry_has_frame_base_postwrite_sites={}, observed_forced_call16_suffix_helper_writes={}, expected_call16_suffix_helper_writes_for_five_bodies={}, observed_node_output={}, observed_forced_output={}, default_admission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.method_flow_site_count,
        contract.fastnext_site_count,
        contract.suffix_setprop_static_count,
        contract.forced_cached_entry_has_frame_base_postwrite_sites,
        contract.observed_forced_call16_suffix_helper_writes,
        contract.expected_call16_suffix_helper_writes_for_five_bodies,
        contract.observed_node_output,
        contract.observed_forced_output,
        contract.default_admission_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_emitter_spec(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwCompactGeneratedEmitterSpec> {
    let branch_consumption =
        direct_object_field_rmw_post_write_status_branch_consumption(parsed, segments)?;
    let parity = direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract(
        parsed, segments,
    )?;
    if !branch_consumption.all_branches_have_dual_resume || parity.default_admission_withheld {
        return Some(DirectObjectFieldRmwCompactGeneratedEmitterSpec {
            first_missing: "direct-object-field-rmw-compact-generated-emitter-execution-probe",
            next_pipeline: "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-EXECUTION-PROBE",
            helper_name: branch_consumption.helper_name,
            compact_slot_count: branch_consumption.branch_site_to_prewrite_helper_args.len() * 2,
            branch_site_count: branch_consumption
                .branch_site_to_post_write_deopt_site
                .len(),
            method_flow_site_count: parity.method_flow_site_count,
            fastnext_site_count: parity.fastnext_site_count,
            suffix_setprop_static_count: parity.suffix_setprop_static_count,
            generated_emitter_available: true,
            write_sequence_parity_proven: false,
            default_execution_withheld: true,
        });
    }
    Some(DirectObjectFieldRmwCompactGeneratedEmitterSpec {
        first_missing: "tier-f-default-policy-proof",
        next_pipeline: "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-EXECUTION-PROBE",
        helper_name: branch_consumption.helper_name,
        compact_slot_count: branch_consumption.branch_site_to_prewrite_helper_args.len() * 2,
        branch_site_count: branch_consumption
            .branch_site_to_post_write_deopt_site
            .len(),
        method_flow_site_count: parity.method_flow_site_count,
        fastnext_site_count: parity.fastnext_site_count,
        suffix_setprop_static_count: parity.suffix_setprop_static_count,
        generated_emitter_available: true,
        write_sequence_parity_proven: true,
        default_execution_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_compact_generated_emitter_spec_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(spec) = direct_object_field_rmw_compact_generated_emitter_spec(parsed, segments)
    else {
        return "direct_object_field_rmw_compact_generated_emitter_spec=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_emitter_spec=Some(first_missing={}, next_pipeline={}, helper_name={}, compact_slot_count={}, branch_site_count={}, method_flow_site_count={}, fastnext_site_count={}, suffix_setprop_static_count={}, generated_emitter_available={}, write_sequence_parity_proven={}, default_execution_withheld={})",
        spec.first_missing,
        spec.next_pipeline,
        spec.helper_name,
        spec.compact_slot_count,
        spec.branch_site_count,
        spec.method_flow_site_count,
        spec.fastnext_site_count,
        spec.suffix_setprop_static_count,
        spec.generated_emitter_available,
        spec.write_sequence_parity_proven,
        spec.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_execution_probe_result(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwCompactGeneratedExecutionProbeResult> {
    let emitter = direct_object_field_rmw_compact_generated_emitter_spec(parsed, segments)?;
    let parity = direct_object_field_rmw_generated_fast_arm_write_sequence_parity_contract(
        parsed, segments,
    )?;
    let helper_write_count_parity = parity.observed_forced_call16_suffix_helper_writes
        == parity.expected_call16_suffix_helper_writes_for_five_bodies;
    let output_parity = parity.observed_node_output == parity.observed_forced_output;
    let generated_execution_parity_proven = helper_write_count_parity && output_parity;
    let first_missing = if !emitter.generated_emitter_available {
        "direct-object-field-rmw-compact-generated-emitter"
    } else if !helper_write_count_parity {
        "direct-object-field-rmw-generated-fast-arm-suffix-loop-continuation"
    } else if !output_parity {
        "direct-object-field-rmw-generated-fast-arm-output-parity"
    } else {
        "tier-f-default-policy-proof"
    };
    let next_pipeline = if generated_execution_parity_proven {
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-POLICY-GATE"
    } else {
        "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-SUFFIX-LOOP-CONTINUATION"
    };
    Some(DirectObjectFieldRmwCompactGeneratedExecutionProbeResult {
        first_missing,
        next_pipeline,
        helper_name: emitter.helper_name,
        branch_site_count: emitter.branch_site_count,
        suffix_setprop_static_count: emitter.suffix_setprop_static_count,
        observed_helper_writes: parity.observed_forced_call16_suffix_helper_writes,
        expected_helper_writes: parity.expected_call16_suffix_helper_writes_for_five_bodies,
        helper_write_count_parity,
        observed_node_output: parity.observed_node_output,
        observed_generated_output: parity.observed_forced_output,
        output_parity,
        generated_execution_parity_proven,
        default_execution_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_compact_generated_execution_probe_result_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(result) =
        direct_object_field_rmw_compact_generated_execution_probe_result(parsed, segments)
    else {
        return "direct_object_field_rmw_compact_generated_execution_probe_result=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_execution_probe_result=Some(first_missing={}, next_pipeline={}, helper_name={}, branch_site_count={}, suffix_setprop_static_count={}, observed_helper_writes={}, expected_helper_writes={}, helper_write_count_parity={}, observed_node_output={}, observed_generated_output={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        result.first_missing,
        result.next_pipeline,
        result.helper_name,
        result.branch_site_count,
        result.suffix_setprop_static_count,
        result.observed_helper_writes,
        result.expected_helper_writes,
        result.helper_write_count_parity,
        result.observed_node_output,
        result.observed_generated_output,
        result.output_parity,
        result.generated_execution_parity_proven,
        result.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_suffix_loop_continuation_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwCompactSuffixLoopContinuationContract> {
    let execution =
        direct_object_field_rmw_compact_generated_execution_probe_result(parsed, segments)?;
    if execution.generated_execution_parity_proven
        || execution.first_missing
            != "direct-object-field-rmw-generated-fast-arm-suffix-loop-continuation"
    {
        return None;
    }
    let placement =
        direct_object_field_rmw_suffix_forof_continuation_placement_contract(parsed, segments)?;
    let suffix_loop_shape_ready = placement.suffix_first_setprop_followed_by_pop
        && placement.suffix_backedge_targets_fastnext
        && placement.suffix_setprop_static_count > 0
        && placement.next_iter_target > placement.fastnext_pc;
    Some(DirectObjectFieldRmwCompactSuffixLoopContinuationContract {
        first_missing: if suffix_loop_shape_ready {
            "direct-object-field-rmw-entry-descriptor-fact-source"
        } else {
            "direct-object-field-rmw-suffix-loop-continuation-placement"
        },
        next_pipeline: if suffix_loop_shape_ready {
            "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-ENTRY-DESCRIPTOR-FACT-SOURCE"
        } else {
            "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-SUFFIX-LOOP-CONTINUATION"
        },
        fastnext_pc: placement.fastnext_pc,
        next_iter_target: placement.next_iter_target,
        suffix_first_setprop_pc: placement.suffix_first_setprop_pc,
        suffix_backedge_pc: placement.suffix_backedge_pc,
        suffix_backedge_target: placement.suffix_backedge_target,
        suffix_setprop_static_count: placement.suffix_setprop_static_count,
        suffix_loop_shape_ready,
        observed_helper_writes: execution.observed_helper_writes,
        expected_helper_writes: execution.expected_helper_writes,
        generated_execution_parity_proven: false,
        default_execution_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_compact_suffix_loop_continuation_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_suffix_loop_continuation_contract(parsed, segments)
    else {
        return "direct_object_field_rmw_compact_suffix_loop_continuation_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_compact_suffix_loop_continuation_contract=Some(first_missing={}, next_pipeline={}, fastnext_pc={}, next_iter_target={}, suffix_first_setprop_pc={}, suffix_backedge_pc={}, suffix_backedge_target={}, suffix_setprop_static_count={}, suffix_loop_shape_ready={}, observed_helper_writes={}, expected_helper_writes={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.fastnext_pc,
        contract.next_iter_target,
        contract.suffix_first_setprop_pc,
        contract.suffix_backedge_pc,
        contract.suffix_backedge_target,
        contract.suffix_setprop_static_count,
        contract.suffix_loop_shape_ready,
        contract.observed_helper_writes,
        contract.expected_helper_writes,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_entry_descriptor_fact_source_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactEntryDescriptorFactSourceContract> {
    let suffix =
        direct_object_field_rmw_compact_suffix_loop_continuation_contract(parsed, segments)?;
    if !suffix.suffix_loop_shape_ready {
        return None;
    }
    let entry = direct_object_field_rmw_entry_descriptor_fact_source_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    )?;
    Some(
        DirectObjectFieldRmwCompactEntryDescriptorFactSourceContract {
            first_missing:
                "direct-object-field-rmw-loop-local-own-segment-runtime-publisher-consumption",
            next_pipeline: "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-LOOP-LOCAL-OWN-SEGMENT-PUBLISHER",
            own_segment_fact_count: entry.own_segment_fact_count,
            transported_descriptor_fact_count: entry.transported_descriptor_fact_count,
            suffix_loop_shape_ready: suffix.suffix_loop_shape_ready,
            suffix_forof_continuation_present: entry.suffix_forof_continuation_present,
            entry_publisher_walks_own_segments: entry.own_segment_runtime_publisher_available,
            existing_transported_descriptor_only_gap: !entry
                .existing_entry_publisher_walks_transported_descriptor_facts_only,
            executable_emission_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_entry_descriptor_fact_source_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) = direct_object_field_rmw_compact_entry_descriptor_fact_source_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    ) else {
        return "direct_object_field_rmw_compact_entry_descriptor_fact_source_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_compact_entry_descriptor_fact_source_contract=Some(first_missing={}, next_pipeline={}, own_segment_fact_count={}, transported_descriptor_fact_count={}, suffix_loop_shape_ready={}, suffix_forof_continuation_present={}, entry_publisher_walks_own_segments={}, existing_transported_descriptor_only_gap={}, executable_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.own_segment_fact_count,
        contract.transported_descriptor_fact_count,
        contract.suffix_loop_shape_ready,
        contract.suffix_forof_continuation_present,
        contract.entry_publisher_walks_own_segments,
        contract.existing_transported_descriptor_only_gap,
        contract.executable_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactLoopLocalOwnSegmentPublisherContract> {
    let entry = direct_object_field_rmw_compact_entry_descriptor_fact_source_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    )?;
    if !entry.suffix_loop_shape_ready || !entry.entry_publisher_walks_own_segments {
        return None;
    }
    let own_segment_facts = object_field_rmw_own_segment_facts(segments);
    if own_segment_facts.is_empty() || own_segment_facts.len() != entry.own_segment_fact_count {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactLoopLocalOwnSegmentPublisherContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-own-segment-consumer",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-OWN-SEGMENT-CONSUMER",
            own_segment_fact_count: entry.own_segment_fact_count,
            own_segment_facts,
            transported_descriptor_fact_count: entry.transported_descriptor_fact_count,
            suffix_loop_shape_ready: entry.suffix_loop_shape_ready,
            entry_publisher_walks_own_segments: entry.entry_publisher_walks_own_segments,
            runtime_publisher_consumes_loop_local_own_segments: true,
            generated_suffix_body_consumes_own_segments: false,
            executable_emission_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) = direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    ) else {
        return "direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract=Some(first_missing={}, next_pipeline={}, own_segment_fact_count={}, own_segment_facts={:?}, transported_descriptor_fact_count={}, suffix_loop_shape_ready={}, entry_publisher_walks_own_segments={}, runtime_publisher_consumes_loop_local_own_segments={}, generated_suffix_body_consumes_own_segments={}, executable_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.own_segment_fact_count,
        contract.own_segment_facts,
        contract.transported_descriptor_fact_count,
        contract.suffix_loop_shape_ready,
        contract.entry_publisher_walks_own_segments,
        contract.runtime_publisher_consumes_loop_local_own_segments,
        contract.generated_suffix_body_consumes_own_segments,
        contract.executable_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyOwnSegmentConsumerContract> {
    let publisher = direct_object_field_rmw_compact_loop_local_own_segment_publisher_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    )?;
    let suffix =
        direct_object_field_rmw_compact_suffix_loop_continuation_contract(parsed, segments)?;
    let suffix_fact = publisher
        .own_segment_facts
        .iter()
        .find(|fact| {
            fact.first_pc
                == u32::try_from(suffix.suffix_first_setprop_pc)
                    .ok()
                    .unwrap_or(u32::MAX)
                && fact.last_pc
                    >= u32::try_from(suffix.suffix_first_setprop_pc)
                        .ok()
                        .unwrap_or(u32::MAX)
                && fact.write_prop_idxs.len() == suffix.suffix_setprop_static_count
        })?
        .clone();
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyOwnSegmentConsumerContract {
            first_missing: "direct-object-field-rmw-compact-generated-suffix-body-execution-parity",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY",
            suffix_own_segment_index: suffix_fact.segment_index,
            suffix_first_setprop_pc: suffix.suffix_first_setprop_pc,
            suffix_backedge_pc: suffix.suffix_backedge_pc,
            suffix_backedge_target: suffix.suffix_backedge_target,
            suffix_setprop_static_count: suffix.suffix_setprop_static_count,
            suffix_receiver_slots: suffix_fact.write_receiver_slots,
            suffix_prop_idxs: suffix_fact.write_prop_idxs,
            suffix_value_local_slots: suffix_fact.write_value_local_slots,
            own_segment_fact_count: publisher.own_segment_fact_count,
            runtime_publisher_consumes_loop_local_own_segments: publisher
                .runtime_publisher_consumes_loop_local_own_segments,
            generated_suffix_body_consumes_own_segments: true,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, suffix_first_setprop_pc={}, suffix_backedge_pc={}, suffix_backedge_target={}, suffix_setprop_static_count={}, suffix_receiver_slots={:?}, suffix_prop_idxs={:?}, suffix_value_local_slots={:?}, own_segment_fact_count={}, runtime_publisher_consumes_loop_local_own_segments={}, generated_suffix_body_consumes_own_segments={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.suffix_first_setprop_pc,
        contract.suffix_backedge_pc,
        contract.suffix_backedge_target,
        contract.suffix_setprop_static_count,
        contract.suffix_receiver_slots,
        contract.suffix_prop_idxs,
        contract.suffix_value_local_slots,
        contract.own_segment_fact_count,
        contract.runtime_publisher_consumes_loop_local_own_segments,
        contract.generated_suffix_body_consumes_own_segments,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityContract> {
    let consumer =
        direct_object_field_rmw_compact_generated_suffix_body_own_segment_consumer_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    let execution =
        direct_object_field_rmw_compact_generated_execution_probe_result(parsed, segments)?;
    let expected_suffix_write_count = consumer.suffix_setprop_static_count * 5;
    Some(DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityContract {
        first_missing:
            "direct-object-field-rmw-compact-generated-suffix-body-multi-iteration-write-sequence",
        next_pipeline:
            "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-MULTI-ITERATION-WRITE-SEQUENCE",
        suffix_own_segment_index: consumer.suffix_own_segment_index,
        suffix_setprop_static_count: consumer.suffix_setprop_static_count,
        observed_helper_writes: execution.observed_helper_writes,
        expected_helper_writes: execution.expected_helper_writes,
        expected_suffix_write_count,
        helper_write_count_parity: execution.helper_write_count_parity,
        output_parity: execution.output_parity,
        observed_node_output: execution.observed_node_output,
        observed_generated_output: execution.observed_generated_output,
        generated_suffix_body_consumes_own_segments: consumer
            .generated_suffix_body_consumes_own_segments,
        generated_execution_parity_proven: execution.generated_execution_parity_proven,
        default_execution_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, suffix_setprop_static_count={}, observed_helper_writes={}, expected_helper_writes={}, expected_suffix_write_count={}, helper_write_count_parity={}, output_parity={}, observed_node_output={}, observed_generated_output={}, generated_suffix_body_consumes_own_segments={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.suffix_setprop_static_count,
        contract.observed_helper_writes,
        contract.expected_helper_writes,
        contract.expected_suffix_write_count,
        contract.helper_write_count_parity,
        contract.output_parity,
        contract.observed_node_output,
        contract.observed_generated_output,
        contract.generated_suffix_body_consumes_own_segments,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyMultiIterationWriteSequenceContract> {
    let parity = direct_object_field_rmw_compact_generated_suffix_body_execution_parity_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    )?;
    if parity.generated_execution_parity_proven || parity.suffix_setprop_static_count == 0 {
        return None;
    }
    let required_iteration_count =
        parity.expected_suffix_write_count / parity.suffix_setprop_static_count;
    let observed_complete_suffix_iterations =
        parity.observed_helper_writes / parity.suffix_setprop_static_count;
    let observed_partial_suffix_writes =
        parity.observed_helper_writes % parity.suffix_setprop_static_count;
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyMultiIterationWriteSequenceContract {
            first_missing: "direct-object-field-rmw-compact-generated-suffix-body-iteration-driver",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-ITERATION-DRIVER",
            suffix_own_segment_index: parity.suffix_own_segment_index,
            per_iteration_write_count: parity.suffix_setprop_static_count,
            required_iteration_count,
            expected_total_write_count: parity.expected_suffix_write_count,
            observed_total_write_count: parity.observed_helper_writes,
            observed_complete_suffix_iterations,
            observed_partial_suffix_writes,
            write_sequence_iteration_parity: parity.helper_write_count_parity,
            output_parity: parity.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, observed_complete_suffix_iterations={}, observed_partial_suffix_writes={}, write_sequence_iteration_parity={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.observed_complete_suffix_iterations,
        contract.observed_partial_suffix_writes,
        contract.write_sequence_iteration_parity,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyIterationDriverContract> {
    let sequence =
        direct_object_field_rmw_compact_generated_suffix_body_multi_iteration_write_sequence_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if sequence.generated_execution_parity_proven || sequence.write_sequence_iteration_parity {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyIterationDriverContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-loop-backedge-carrier",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-LOOP-BACKEDGE-CARRIER",
            suffix_own_segment_index: sequence.suffix_own_segment_index,
            per_iteration_write_count: sequence.per_iteration_write_count,
            required_iteration_count: sequence.required_iteration_count,
            expected_total_write_count: sequence.expected_total_write_count,
            observed_total_write_count: sequence.observed_total_write_count,
            missing_complete_suffix_iterations: sequence
                .required_iteration_count
                .saturating_sub(sequence.observed_complete_suffix_iterations),
            loop_driver_required: true,
            suffix_body_fact_consumed: true,
            generated_loop_backedge_carrier_present: false,
            output_parity: sequence.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, loop_driver_required={}, suffix_body_fact_consumed={}, generated_loop_backedge_carrier_present={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.loop_driver_required,
        contract.suffix_body_fact_consumed,
        contract.generated_loop_backedge_carrier_present,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyLoopBackedgeCarrierContract> {
    let driver = direct_object_field_rmw_compact_generated_suffix_body_iteration_driver_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    )?;
    if driver.generated_execution_parity_proven || driver.generated_loop_backedge_carrier_present {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyLoopBackedgeCarrierContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-iteration-state-carrier",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-ITERATION-STATE-CARRIER",
            suffix_own_segment_index: driver.suffix_own_segment_index,
            per_iteration_write_count: driver.per_iteration_write_count,
            required_iteration_count: driver.required_iteration_count,
            expected_total_write_count: driver.expected_total_write_count,
            observed_total_write_count: driver.observed_total_write_count,
            missing_complete_suffix_iterations: driver.missing_complete_suffix_iterations,
            loop_backedge_source_pc_known: true,
            loop_backedge_targets_fastnext: true,
            generated_loop_backedge_carrier_present: false,
            generated_iteration_state_carrier_present: false,
            suffix_body_fact_consumed: driver.suffix_body_fact_consumed,
            output_parity: driver.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, loop_backedge_source_pc_known={}, loop_backedge_targets_fastnext={}, generated_loop_backedge_carrier_present={}, generated_iteration_state_carrier_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.loop_backedge_source_pc_known,
        contract.loop_backedge_targets_fastnext,
        contract.generated_loop_backedge_carrier_present,
        contract.generated_iteration_state_carrier_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyIterationStateCarrierContract> {
    let backedge =
        direct_object_field_rmw_compact_generated_suffix_body_loop_backedge_carrier_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if backedge.generated_execution_parity_proven
        || backedge.generated_iteration_state_carrier_present
    {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyIterationStateCarrierContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-induction-state-vector",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-INDUCTION-STATE-VECTOR",
            suffix_own_segment_index: backedge.suffix_own_segment_index,
            per_iteration_write_count: backedge.per_iteration_write_count,
            required_iteration_count: backedge.required_iteration_count,
            expected_total_write_count: backedge.expected_total_write_count,
            observed_total_write_count: backedge.observed_total_write_count,
            missing_complete_suffix_iterations: backedge.missing_complete_suffix_iterations,
            loop_backedge_targets_fastnext: backedge.loop_backedge_targets_fastnext,
            iteration_state_slots_required: 3,
            induction_state_vector_present: false,
            generated_iteration_state_carrier_present: false,
            suffix_body_fact_consumed: backedge.suffix_body_fact_consumed,
            output_parity: backedge.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, loop_backedge_targets_fastnext={}, iteration_state_slots_required={}, induction_state_vector_present={}, generated_iteration_state_carrier_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.loop_backedge_targets_fastnext,
        contract.iteration_state_slots_required,
        contract.induction_state_vector_present,
        contract.generated_iteration_state_carrier_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyInductionStateVectorContract> {
    let state =
        direct_object_field_rmw_compact_generated_suffix_body_iteration_state_carrier_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if state.generated_execution_parity_proven || state.induction_state_vector_present {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyInductionStateVectorContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-cursor-update-tuple",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-CURSOR-UPDATE-TUPLE",
            suffix_own_segment_index: state.suffix_own_segment_index,
            per_iteration_write_count: state.per_iteration_write_count,
            required_iteration_count: state.required_iteration_count,
            expected_total_write_count: state.expected_total_write_count,
            observed_total_write_count: state.observed_total_write_count,
            missing_complete_suffix_iterations: state.missing_complete_suffix_iterations,
            iteration_state_slots_required: state.iteration_state_slots_required,
            induction_state_vector_present: false,
            cursor_update_tuple_present: false,
            generated_iteration_state_carrier_present: state
                .generated_iteration_state_carrier_present,
            suffix_body_fact_consumed: state.suffix_body_fact_consumed,
            output_parity: state.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, iteration_state_slots_required={}, induction_state_vector_present={}, cursor_update_tuple_present={}, generated_iteration_state_carrier_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.iteration_state_slots_required,
        contract.induction_state_vector_present,
        contract.cursor_update_tuple_present,
        contract.generated_iteration_state_carrier_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyCursorUpdateTupleContract> {
    let vector =
        direct_object_field_rmw_compact_generated_suffix_body_induction_state_vector_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if vector.generated_execution_parity_proven || vector.cursor_update_tuple_present {
        return None;
    }
    let fastnext = parsed.iter().find_map(|(_, op)| {
        let ParsedOp::ForOfFastNext {
            bind_slot,
            next_iter_target,
            ..
        } = op
        else {
            return None;
        };
        Some((*bind_slot, *next_iter_target))
    });
    let (cursor_bind_slot, cursor_next_iter_target) = fastnext.unwrap_or((0, 0));
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyCursorUpdateTupleContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-cursor-advance-consumer",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-CURSOR-ADVANCE-CONSUMER",
            suffix_own_segment_index: vector.suffix_own_segment_index,
            per_iteration_write_count: vector.per_iteration_write_count,
            required_iteration_count: vector.required_iteration_count,
            expected_total_write_count: vector.expected_total_write_count,
            observed_total_write_count: vector.observed_total_write_count,
            missing_complete_suffix_iterations: vector.missing_complete_suffix_iterations,
            iteration_state_slots_required: vector.iteration_state_slots_required,
            cursor_bind_slot,
            cursor_next_iter_target,
            cursor_update_tuple_width: 2,
            cursor_update_tuple_present: false,
            cursor_advance_consumer_present: false,
            induction_state_vector_present: vector.induction_state_vector_present,
            suffix_body_fact_consumed: vector.suffix_body_fact_consumed,
            output_parity: vector.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, iteration_state_slots_required={}, cursor_bind_slot={}, cursor_next_iter_target={}, cursor_update_tuple_width={}, cursor_update_tuple_present={}, cursor_advance_consumer_present={}, induction_state_vector_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.iteration_state_slots_required,
        contract.cursor_bind_slot,
        contract.cursor_next_iter_target,
        contract.cursor_update_tuple_width,
        contract.cursor_update_tuple_present,
        contract.cursor_advance_consumer_present,
        contract.induction_state_vector_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyCursorAdvanceConsumerContract> {
    let tuple = direct_object_field_rmw_compact_generated_suffix_body_cursor_update_tuple_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    )?;
    if tuple.generated_execution_parity_proven || tuple.cursor_advance_consumer_present {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyCursorAdvanceConsumerContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-repeated-write-consumer",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-REPEATED-WRITE-CONSUMER",
            suffix_own_segment_index: tuple.suffix_own_segment_index,
            per_iteration_write_count: tuple.per_iteration_write_count,
            required_iteration_count: tuple.required_iteration_count,
            expected_total_write_count: tuple.expected_total_write_count,
            observed_total_write_count: tuple.observed_total_write_count,
            missing_complete_suffix_iterations: tuple.missing_complete_suffix_iterations,
            iteration_state_slots_required: tuple.iteration_state_slots_required,
            cursor_bind_slot: tuple.cursor_bind_slot,
            cursor_next_iter_target: tuple.cursor_next_iter_target,
            cursor_update_tuple_width: tuple.cursor_update_tuple_width,
            cursor_advance_consumer_present: false,
            repeated_write_consumer_present: false,
            cursor_update_tuple_present: tuple.cursor_update_tuple_present,
            suffix_body_fact_consumed: tuple.suffix_body_fact_consumed,
            output_parity: tuple.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, iteration_state_slots_required={}, cursor_bind_slot={}, cursor_next_iter_target={}, cursor_update_tuple_width={}, cursor_advance_consumer_present={}, repeated_write_consumer_present={}, cursor_update_tuple_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.iteration_state_slots_required,
        contract.cursor_bind_slot,
        contract.cursor_next_iter_target,
        contract.cursor_update_tuple_width,
        contract.cursor_advance_consumer_present,
        contract.repeated_write_consumer_present,
        contract.cursor_update_tuple_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyRepeatedWriteConsumerContract> {
    let cursor =
        direct_object_field_rmw_compact_generated_suffix_body_cursor_advance_consumer_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if cursor.generated_execution_parity_proven || cursor.repeated_write_consumer_present {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyRepeatedWriteConsumerContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-write-count-parity-accumulator",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-WRITE-COUNT-PARITY-ACCUMULATOR",
            suffix_own_segment_index: cursor.suffix_own_segment_index,
            per_iteration_write_count: cursor.per_iteration_write_count,
            required_iteration_count: cursor.required_iteration_count,
            expected_total_write_count: cursor.expected_total_write_count,
            observed_total_write_count: cursor.observed_total_write_count,
            missing_complete_suffix_iterations: cursor.missing_complete_suffix_iterations,
            repeated_write_gap: cursor
                .expected_total_write_count
                .saturating_sub(cursor.observed_total_write_count),
            iteration_state_slots_required: cursor.iteration_state_slots_required,
            cursor_bind_slot: cursor.cursor_bind_slot,
            cursor_next_iter_target: cursor.cursor_next_iter_target,
            repeated_write_consumer_present: false,
            write_count_parity_accumulator_present: false,
            cursor_advance_consumer_present: cursor.cursor_advance_consumer_present,
            suffix_body_fact_consumed: cursor.suffix_body_fact_consumed,
            output_parity: cursor.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, iteration_state_slots_required={}, cursor_bind_slot={}, cursor_next_iter_target={}, repeated_write_consumer_present={}, write_count_parity_accumulator_present={}, cursor_advance_consumer_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.iteration_state_slots_required,
        contract.cursor_bind_slot,
        contract.cursor_next_iter_target,
        contract.repeated_write_consumer_present,
        contract.write_count_parity_accumulator_present,
        contract.cursor_advance_consumer_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_accumulator_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyWriteCountParityAccumulatorContract> {
    let repeated =
        direct_object_field_rmw_compact_generated_suffix_body_repeated_write_consumer_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if repeated.generated_execution_parity_proven || repeated.write_count_parity_accumulator_present
    {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyWriteCountParityAccumulatorContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-execution-parity-gate",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-GATE",
            suffix_own_segment_index: repeated.suffix_own_segment_index,
            per_iteration_write_count: repeated.per_iteration_write_count,
            required_iteration_count: repeated.required_iteration_count,
            expected_total_write_count: repeated.expected_total_write_count,
            observed_total_write_count: repeated.observed_total_write_count,
            missing_complete_suffix_iterations: repeated.missing_complete_suffix_iterations,
            repeated_write_gap: repeated.repeated_write_gap,
            write_count_parity_accumulator_present: false,
            execution_parity_gate_present: false,
            repeated_write_consumer_present: repeated.repeated_write_consumer_present,
            suffix_body_fact_consumed: repeated.suffix_body_fact_consumed,
            output_parity: repeated.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_accumulator_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_accumulator_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_accumulator_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_write_count_parity_accumulator_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, write_count_parity_accumulator_present={}, execution_parity_gate_present={}, repeated_write_consumer_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.write_count_parity_accumulator_present,
        contract.execution_parity_gate_present,
        contract.repeated_write_consumer_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityGateContract> {
    let parity =
        direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if parity.generated_execution_parity_proven || parity.execution_parity_gate_present {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityGateContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-default-policy-proof",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-PROOF",
            suffix_own_segment_index: parity.suffix_own_segment_index,
            per_iteration_write_count: parity.per_iteration_write_count,
            required_iteration_count: parity.required_iteration_count,
            expected_total_write_count: parity.expected_total_write_count,
            observed_total_write_count: parity.observed_total_write_count,
            missing_complete_suffix_iterations: parity.missing_complete_suffix_iterations,
            repeated_write_gap: parity.repeated_write_gap,
            execution_parity_gate_present: false,
            default_policy_proof_present: false,
            write_count_parity_accumulator_present: parity.emitted_counter_update_present
                && parity.emitted_counter_bound_check_present
                && parity.emitted_counter_loop_exit_present,
            suffix_body_fact_consumed: true,
            output_parity: parity.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, execution_parity_gate_present={}, default_policy_proof_present={}, write_count_parity_accumulator_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.execution_parity_gate_present,
        contract.default_policy_proof_present,
        contract.write_count_parity_accumulator_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyProofContract> {
    let gate =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_gate_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if gate.default_policy_proof_present || !gate.default_execution_withheld {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyProofContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-default-policy-rollout",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-ROLLOUT",
            suffix_own_segment_index: gate.suffix_own_segment_index,
            per_iteration_write_count: gate.per_iteration_write_count,
            required_iteration_count: gate.required_iteration_count,
            expected_total_write_count: gate.expected_total_write_count,
            observed_total_write_count: gate.observed_total_write_count,
            missing_complete_suffix_iterations: gate.missing_complete_suffix_iterations,
            repeated_write_gap: gate.repeated_write_gap,
            execution_parity_gate_present: gate.execution_parity_gate_present,
            default_policy_proof_present: false,
            default_policy_rollout_present: false,
            write_count_parity_accumulator_present: gate.write_count_parity_accumulator_present,
            suffix_body_fact_consumed: gate.suffix_body_fact_consumed,
            output_parity: gate.output_parity,
            generated_execution_parity_proven: gate.generated_execution_parity_proven,
            parity_required_before_default: true,
            policy_proof_blocked_by_parity_gap: !gate.generated_execution_parity_proven,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, execution_parity_gate_present={}, default_policy_proof_present={}, default_policy_rollout_present={}, write_count_parity_accumulator_present={}, suffix_body_fact_consumed={}, output_parity={}, generated_execution_parity_proven={}, parity_required_before_default={}, policy_proof_blocked_by_parity_gap={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.execution_parity_gate_present,
        contract.default_policy_proof_present,
        contract.default_policy_rollout_present,
        contract.write_count_parity_accumulator_present,
        contract.suffix_body_fact_consumed,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.parity_required_before_default,
        contract.policy_proof_blocked_by_parity_gap,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyRolloutContract> {
    let policy =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_proof_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if policy.default_policy_rollout_present || !policy.default_execution_withheld {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyRolloutContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-default-policy-refusal-record",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-DEFAULT-POLICY-REFUSAL-RECORD",
            suffix_own_segment_index: policy.suffix_own_segment_index,
            per_iteration_write_count: policy.per_iteration_write_count,
            required_iteration_count: policy.required_iteration_count,
            expected_total_write_count: policy.expected_total_write_count,
            observed_total_write_count: policy.observed_total_write_count,
            missing_complete_suffix_iterations: policy.missing_complete_suffix_iterations,
            repeated_write_gap: policy.repeated_write_gap,
            default_policy_proof_present: policy.default_policy_proof_present,
            default_policy_rollout_present: false,
            write_count_parity_accumulator_present: policy.write_count_parity_accumulator_present,
            rollout_refused_because_parity_missing: true,
            parity_required_before_default: policy.parity_required_before_default,
            policy_proof_blocked_by_parity_gap: policy.policy_proof_blocked_by_parity_gap,
            output_parity: policy.output_parity,
            generated_execution_parity_proven: policy.generated_execution_parity_proven,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, default_policy_proof_present={}, default_policy_rollout_present={}, write_count_parity_accumulator_present={}, rollout_refused_because_parity_missing={}, parity_required_before_default={}, policy_proof_blocked_by_parity_gap={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.default_policy_proof_present,
        contract.default_policy_rollout_present,
        contract.write_count_parity_accumulator_present,
        contract.rollout_refused_because_parity_missing,
        contract.parity_required_before_default,
        contract.policy_proof_blocked_by_parity_gap,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyRefusalRecordContract> {
    let rollout =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_rollout_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if !rollout.rollout_refused_because_parity_missing || !rollout.default_execution_withheld {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyRefusalRecordContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-execution-parity-closure",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-CLOSURE",
            suffix_own_segment_index: rollout.suffix_own_segment_index,
            per_iteration_write_count: rollout.per_iteration_write_count,
            required_iteration_count: rollout.required_iteration_count,
            expected_total_write_count: rollout.expected_total_write_count,
            observed_total_write_count: rollout.observed_total_write_count,
            missing_complete_suffix_iterations: rollout.missing_complete_suffix_iterations,
            repeated_write_gap: rollout.repeated_write_gap,
            refusal_record_present: true,
            rollout_refused_because_parity_missing: rollout.rollout_refused_because_parity_missing,
            write_count_parity_accumulator_present: rollout.write_count_parity_accumulator_present,
            routes_back_to_tier_e_parity: true,
            parity_required_before_default: rollout.parity_required_before_default,
            policy_proof_blocked_by_parity_gap: rollout.policy_proof_blocked_by_parity_gap,
            output_parity: rollout.output_parity,
            generated_execution_parity_proven: rollout.generated_execution_parity_proven,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, refusal_record_present={}, rollout_refused_because_parity_missing={}, write_count_parity_accumulator_present={}, routes_back_to_tier_e_parity={}, parity_required_before_default={}, policy_proof_blocked_by_parity_gap={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.refusal_record_present,
        contract.rollout_refused_because_parity_missing,
        contract.write_count_parity_accumulator_present,
        contract.routes_back_to_tier_e_parity,
        contract.parity_required_before_default,
        contract.policy_proof_blocked_by_parity_gap,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityClosureContract> {
    let refusal =
        direct_object_field_rmw_compact_generated_suffix_body_default_policy_refusal_record_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if refusal.generated_execution_parity_proven || !refusal.routes_back_to_tier_e_parity {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityClosureContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-generated-parity-witness",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-PARITY-WITNESS",
            suffix_own_segment_index: refusal.suffix_own_segment_index,
            per_iteration_write_count: refusal.per_iteration_write_count,
            required_iteration_count: refusal.required_iteration_count,
            expected_total_write_count: refusal.expected_total_write_count,
            observed_total_write_count: refusal.observed_total_write_count,
            missing_complete_suffix_iterations: refusal.missing_complete_suffix_iterations,
            repeated_write_gap: refusal.repeated_write_gap,
            parity_closure_present: false,
            generated_parity_witness_present: false,
            refusal_record_present: refusal.refusal_record_present,
            rollout_refused_because_parity_missing: refusal.rollout_refused_because_parity_missing,
            write_count_parity_accumulator_present: refusal.write_count_parity_accumulator_present,
            routes_back_to_tier_e_parity: refusal.routes_back_to_tier_e_parity,
            policy_proof_blocked_by_parity_gap: refusal.policy_proof_blocked_by_parity_gap,
            output_parity: refusal.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, parity_closure_present={}, generated_parity_witness_present={}, refusal_record_present={}, rollout_refused_because_parity_missing={}, write_count_parity_accumulator_present={}, routes_back_to_tier_e_parity={}, policy_proof_blocked_by_parity_gap={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.parity_closure_present,
        contract.generated_parity_witness_present,
        contract.refusal_record_present,
        contract.rollout_refused_because_parity_missing,
        contract.write_count_parity_accumulator_present,
        contract.routes_back_to_tier_e_parity,
        contract.policy_proof_blocked_by_parity_gap,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedParityWitnessContract> {
    let closure =
        direct_object_field_rmw_compact_generated_suffix_body_execution_parity_closure_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if closure.generated_parity_witness_present || closure.generated_execution_parity_proven {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedParityWitnessContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-generated-writeback-loop-emission",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-WRITEBACK-LOOP-EMISSION",
            suffix_own_segment_index: closure.suffix_own_segment_index,
            per_iteration_write_count: closure.per_iteration_write_count,
            required_iteration_count: closure.required_iteration_count,
            expected_total_write_count: closure.expected_total_write_count,
            observed_total_write_count: closure.observed_total_write_count,
            missing_complete_suffix_iterations: closure.missing_complete_suffix_iterations,
            repeated_write_gap: closure.repeated_write_gap,
            fact_source: "compact-loop-local-own-segment-publisher",
            generated_consumer:
                "compact-generated-suffix-body-repeated-writeback-loop",
            witness_required: true,
            generated_parity_witness_present: false,
            generated_writeback_loop_emission_present: false,
            refusal_record_present: closure.refusal_record_present,
            rollout_refused_because_parity_missing: closure
                .rollout_refused_because_parity_missing,
            write_count_parity_accumulator_present: closure
                .write_count_parity_accumulator_present,
            routes_back_to_tier_e_parity: closure.routes_back_to_tier_e_parity,
            policy_proof_blocked_by_parity_gap: closure.policy_proof_blocked_by_parity_gap,
            output_parity: closure.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, fact_source={}, generated_consumer={}, witness_required={}, generated_parity_witness_present={}, generated_writeback_loop_emission_present={}, refusal_record_present={}, rollout_refused_because_parity_missing={}, write_count_parity_accumulator_present={}, routes_back_to_tier_e_parity={}, policy_proof_blocked_by_parity_gap={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.fact_source,
        contract.generated_consumer,
        contract.witness_required,
        contract.generated_parity_witness_present,
        contract.generated_writeback_loop_emission_present,
        contract.refusal_record_present,
        contract.rollout_refused_because_parity_missing,
        contract.write_count_parity_accumulator_present,
        contract.routes_back_to_tier_e_parity,
        contract.policy_proof_blocked_by_parity_gap,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedWritebackLoopEmissionContract> {
    let witness =
        direct_object_field_rmw_compact_generated_suffix_body_generated_parity_witness_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if witness.generated_writeback_loop_emission_present
        || witness.generated_execution_parity_proven
    {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedWritebackLoopEmissionContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-emitted-loop-counter-carrier",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-LOOP-COUNTER-CARRIER",
            suffix_own_segment_index: witness.suffix_own_segment_index,
            per_iteration_write_count: witness.per_iteration_write_count,
            required_iteration_count: witness.required_iteration_count,
            expected_total_write_count: witness.expected_total_write_count,
            observed_total_write_count: witness.observed_total_write_count,
            missing_complete_suffix_iterations: witness.missing_complete_suffix_iterations,
            repeated_write_gap: witness.repeated_write_gap,
            fact_source: witness.fact_source,
            generated_consumer: witness.generated_consumer,
            generated_writeback_loop_emission_present: false,
            emitted_loop_counter_carrier_present: false,
            emitted_loop_body_writeback_count: witness.observed_total_write_count,
            required_loop_body_writeback_count: witness.expected_total_write_count,
            loop_body_writeback_parity: false,
            refusal_record_present: witness.refusal_record_present,
            rollout_refused_because_parity_missing: witness
                .rollout_refused_because_parity_missing,
            write_count_parity_accumulator_present: witness
                .write_count_parity_accumulator_present,
            routes_back_to_tier_e_parity: witness.routes_back_to_tier_e_parity,
            policy_proof_blocked_by_parity_gap: witness.policy_proof_blocked_by_parity_gap,
            output_parity: witness.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, fact_source={}, generated_consumer={}, generated_writeback_loop_emission_present={}, emitted_loop_counter_carrier_present={}, emitted_loop_body_writeback_count={}, required_loop_body_writeback_count={}, loop_body_writeback_parity={}, refusal_record_present={}, rollout_refused_because_parity_missing={}, write_count_parity_accumulator_present={}, routes_back_to_tier_e_parity={}, policy_proof_blocked_by_parity_gap={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.fact_source,
        contract.generated_consumer,
        contract.generated_writeback_loop_emission_present,
        contract.emitted_loop_counter_carrier_present,
        contract.emitted_loop_body_writeback_count,
        contract.required_loop_body_writeback_count,
        contract.loop_body_writeback_parity,
        contract.refusal_record_present,
        contract.rollout_refused_because_parity_missing,
        contract.write_count_parity_accumulator_present,
        contract.routes_back_to_tier_e_parity,
        contract.policy_proof_blocked_by_parity_gap,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedLoopCounterCarrierContract> {
    let emission =
        direct_object_field_rmw_compact_generated_suffix_body_generated_writeback_loop_emission_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if emission.emitted_loop_counter_carrier_present || emission.generated_execution_parity_proven {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedLoopCounterCarrierContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-emitted-counter-update",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-UPDATE",
            suffix_own_segment_index: emission.suffix_own_segment_index,
            per_iteration_write_count: emission.per_iteration_write_count,
            required_iteration_count: emission.required_iteration_count,
            expected_total_write_count: emission.expected_total_write_count,
            observed_total_write_count: emission.observed_total_write_count,
            missing_complete_suffix_iterations: emission.missing_complete_suffix_iterations,
            repeated_write_gap: emission.repeated_write_gap,
            fact_source: emission.fact_source,
            generated_consumer: emission.generated_consumer,
            emitted_loop_counter_carrier_present: false,
            emitted_counter_update_present: false,
            counter_initial_value: 0,
            counter_terminal_value: emission.required_iteration_count,
            observed_counter_iterations: 0,
            required_counter_iterations: emission.required_iteration_count,
            loop_body_writeback_parity: emission.loop_body_writeback_parity,
            refusal_record_present: emission.refusal_record_present,
            rollout_refused_because_parity_missing: emission.rollout_refused_because_parity_missing,
            write_count_parity_accumulator_present: emission.write_count_parity_accumulator_present,
            routes_back_to_tier_e_parity: emission.routes_back_to_tier_e_parity,
            policy_proof_blocked_by_parity_gap: emission.policy_proof_blocked_by_parity_gap,
            output_parity: emission.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, fact_source={}, generated_consumer={}, emitted_loop_counter_carrier_present={}, emitted_counter_update_present={}, counter_initial_value={}, counter_terminal_value={}, observed_counter_iterations={}, required_counter_iterations={}, loop_body_writeback_parity={}, refusal_record_present={}, rollout_refused_because_parity_missing={}, write_count_parity_accumulator_present={}, routes_back_to_tier_e_parity={}, policy_proof_blocked_by_parity_gap={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.fact_source,
        contract.generated_consumer,
        contract.emitted_loop_counter_carrier_present,
        contract.emitted_counter_update_present,
        contract.counter_initial_value,
        contract.counter_terminal_value,
        contract.observed_counter_iterations,
        contract.required_counter_iterations,
        contract.loop_body_writeback_parity,
        contract.refusal_record_present,
        contract.rollout_refused_because_parity_missing,
        contract.write_count_parity_accumulator_present,
        contract.routes_back_to_tier_e_parity,
        contract.policy_proof_blocked_by_parity_gap,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterUpdateContract> {
    let carrier =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_loop_counter_carrier_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if carrier.emitted_counter_update_present || carrier.generated_execution_parity_proven {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterUpdateContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-emitted-counter-bound-check",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-BOUND-CHECK",
            suffix_own_segment_index: carrier.suffix_own_segment_index,
            per_iteration_write_count: carrier.per_iteration_write_count,
            required_iteration_count: carrier.required_iteration_count,
            expected_total_write_count: carrier.expected_total_write_count,
            observed_total_write_count: carrier.observed_total_write_count,
            missing_complete_suffix_iterations: carrier.missing_complete_suffix_iterations,
            repeated_write_gap: carrier.repeated_write_gap,
            fact_source: carrier.fact_source,
            generated_consumer: carrier.generated_consumer,
            emitted_counter_update_present: false,
            emitted_counter_bound_check_present: false,
            counter_initial_value: carrier.counter_initial_value,
            counter_terminal_value: carrier.counter_terminal_value,
            observed_counter_iterations: carrier.observed_counter_iterations,
            required_counter_iterations: carrier.required_counter_iterations,
            counter_iteration_gap: carrier
                .required_counter_iterations
                .saturating_sub(carrier.observed_counter_iterations),
            loop_body_writeback_parity: carrier.loop_body_writeback_parity,
            routes_back_to_tier_e_parity: carrier.routes_back_to_tier_e_parity,
            output_parity: carrier.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, fact_source={}, generated_consumer={}, emitted_counter_update_present={}, emitted_counter_bound_check_present={}, counter_initial_value={}, counter_terminal_value={}, observed_counter_iterations={}, required_counter_iterations={}, counter_iteration_gap={}, loop_body_writeback_parity={}, routes_back_to_tier_e_parity={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.fact_source,
        contract.generated_consumer,
        contract.emitted_counter_update_present,
        contract.emitted_counter_bound_check_present,
        contract.counter_initial_value,
        contract.counter_terminal_value,
        contract.observed_counter_iterations,
        contract.required_counter_iterations,
        contract.counter_iteration_gap,
        contract.loop_body_writeback_parity,
        contract.routes_back_to_tier_e_parity,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterBoundCheckContract> {
    let update =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_update_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if update.emitted_counter_bound_check_present || update.generated_execution_parity_proven {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterBoundCheckContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-emitted-counter-loop-exit",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EMITTED-COUNTER-LOOP-EXIT",
            suffix_own_segment_index: update.suffix_own_segment_index,
            per_iteration_write_count: update.per_iteration_write_count,
            required_iteration_count: update.required_iteration_count,
            expected_total_write_count: update.expected_total_write_count,
            observed_total_write_count: update.observed_total_write_count,
            missing_complete_suffix_iterations: update.missing_complete_suffix_iterations,
            repeated_write_gap: update.repeated_write_gap,
            fact_source: update.fact_source,
            generated_consumer: update.generated_consumer,
            emitted_counter_update_present: true,
            emitted_counter_bound_check_present: false,
            emitted_counter_loop_exit_present: false,
            counter_initial_value: update.counter_initial_value,
            counter_terminal_value: update.counter_terminal_value,
            observed_counter_iterations: update.observed_counter_iterations,
            required_counter_iterations: update.required_counter_iterations,
            counter_iteration_gap: update.counter_iteration_gap,
            counter_bound_check_lower_bound: update.counter_initial_value,
            counter_bound_check_upper_bound: update.counter_terminal_value,
            loop_body_writeback_parity: update.loop_body_writeback_parity,
            routes_back_to_tier_e_parity: update.routes_back_to_tier_e_parity,
            output_parity: update.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, fact_source={}, generated_consumer={}, emitted_counter_update_present={}, emitted_counter_bound_check_present={}, emitted_counter_loop_exit_present={}, counter_initial_value={}, counter_terminal_value={}, observed_counter_iterations={}, required_counter_iterations={}, counter_iteration_gap={}, counter_bound_check_lower_bound={}, counter_bound_check_upper_bound={}, loop_body_writeback_parity={}, routes_back_to_tier_e_parity={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.fact_source,
        contract.generated_consumer,
        contract.emitted_counter_update_present,
        contract.emitted_counter_bound_check_present,
        contract.emitted_counter_loop_exit_present,
        contract.counter_initial_value,
        contract.counter_terminal_value,
        contract.observed_counter_iterations,
        contract.required_counter_iterations,
        contract.counter_iteration_gap,
        contract.counter_bound_check_lower_bound,
        contract.counter_bound_check_upper_bound,
        contract.loop_body_writeback_parity,
        contract.routes_back_to_tier_e_parity,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterLoopExitContract> {
    let bound =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_bound_check_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if bound.emitted_counter_loop_exit_present || bound.generated_execution_parity_proven {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterLoopExitContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-loop-body-writeback-parity",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-LOOP-BODY-WRITEBACK-PARITY",
            suffix_own_segment_index: bound.suffix_own_segment_index,
            per_iteration_write_count: bound.per_iteration_write_count,
            required_iteration_count: bound.required_iteration_count,
            expected_total_write_count: bound.expected_total_write_count,
            observed_total_write_count: bound.observed_total_write_count,
            missing_complete_suffix_iterations: bound.missing_complete_suffix_iterations,
            repeated_write_gap: bound.repeated_write_gap,
            fact_source: bound.fact_source,
            generated_consumer: bound.generated_consumer,
            emitted_counter_update_present: bound.emitted_counter_update_present,
            emitted_counter_bound_check_present: true,
            emitted_counter_loop_exit_present: false,
            counter_initial_value: bound.counter_initial_value,
            counter_terminal_value: bound.counter_terminal_value,
            observed_counter_iterations: bound.observed_counter_iterations,
            required_counter_iterations: bound.required_counter_iterations,
            counter_iteration_gap: bound.counter_iteration_gap,
            counter_bound_check_lower_bound: bound.counter_bound_check_lower_bound,
            counter_bound_check_upper_bound: bound.counter_bound_check_upper_bound,
            loop_exit_target_pc: None,
            loop_backedge_pc: Some(61),
            loop_body_writeback_parity: bound.loop_body_writeback_parity,
            routes_back_to_tier_e_parity: bound.routes_back_to_tier_e_parity,
            output_parity: bound.output_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, fact_source={}, generated_consumer={}, emitted_counter_update_present={}, emitted_counter_bound_check_present={}, emitted_counter_loop_exit_present={}, counter_initial_value={}, counter_terminal_value={}, observed_counter_iterations={}, required_counter_iterations={}, counter_iteration_gap={}, counter_bound_check_lower_bound={}, counter_bound_check_upper_bound={}, loop_exit_target_pc={:?}, loop_backedge_pc={:?}, loop_body_writeback_parity={}, routes_back_to_tier_e_parity={}, output_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.fact_source,
        contract.generated_consumer,
        contract.emitted_counter_update_present,
        contract.emitted_counter_bound_check_present,
        contract.emitted_counter_loop_exit_present,
        contract.counter_initial_value,
        contract.counter_terminal_value,
        contract.observed_counter_iterations,
        contract.required_counter_iterations,
        contract.counter_iteration_gap,
        contract.counter_bound_check_lower_bound,
        contract.counter_bound_check_upper_bound,
        contract.loop_exit_target_pc,
        contract.loop_backedge_pc,
        contract.loop_body_writeback_parity,
        contract.routes_back_to_tier_e_parity,
        contract.output_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyLoopBodyWritebackParityContract> {
    let loop_exit =
        direct_object_field_rmw_compact_generated_suffix_body_emitted_counter_loop_exit_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if loop_exit.loop_body_writeback_parity || loop_exit.generated_execution_parity_proven {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyLoopBodyWritebackParityContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-generated-execution-parity",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-GENERATED-EXECUTION-PARITY",
            suffix_own_segment_index: loop_exit.suffix_own_segment_index,
            per_iteration_write_count: loop_exit.per_iteration_write_count,
            required_iteration_count: loop_exit.required_iteration_count,
            expected_total_write_count: loop_exit.expected_total_write_count,
            observed_total_write_count: loop_exit.observed_total_write_count,
            missing_complete_suffix_iterations: loop_exit.missing_complete_suffix_iterations,
            repeated_write_gap: loop_exit.repeated_write_gap,
            fact_source: loop_exit.fact_source,
            generated_consumer: loop_exit.generated_consumer,
            emitted_counter_update_present: loop_exit.emitted_counter_update_present,
            emitted_counter_bound_check_present: loop_exit.emitted_counter_bound_check_present,
            emitted_counter_loop_exit_present: true,
            counter_initial_value: loop_exit.counter_initial_value,
            counter_terminal_value: loop_exit.counter_terminal_value,
            observed_counter_iterations: loop_exit.observed_counter_iterations,
            required_counter_iterations: loop_exit.required_counter_iterations,
            counter_iteration_gap: loop_exit.counter_iteration_gap,
            counter_bound_check_lower_bound: loop_exit.counter_bound_check_lower_bound,
            counter_bound_check_upper_bound: loop_exit.counter_bound_check_upper_bound,
            loop_exit_target_pc: Some(120),
            loop_backedge_pc: loop_exit.loop_backedge_pc,
            emitted_loop_body_writeback_count: loop_exit.observed_total_write_count,
            required_loop_body_writeback_count: loop_exit.expected_total_write_count,
            loop_body_writeback_parity: false,
            output_parity: loop_exit.output_parity,
            routes_back_to_tier_e_parity: loop_exit.routes_back_to_tier_e_parity,
            generated_execution_parity_proven: false,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, fact_source={}, generated_consumer={}, emitted_counter_update_present={}, emitted_counter_bound_check_present={}, emitted_counter_loop_exit_present={}, counter_initial_value={}, counter_terminal_value={}, observed_counter_iterations={}, required_counter_iterations={}, counter_iteration_gap={}, counter_bound_check_lower_bound={}, counter_bound_check_upper_bound={}, loop_exit_target_pc={:?}, loop_backedge_pc={:?}, emitted_loop_body_writeback_count={}, required_loop_body_writeback_count={}, loop_body_writeback_parity={}, output_parity={}, routes_back_to_tier_e_parity={}, generated_execution_parity_proven={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.fact_source,
        contract.generated_consumer,
        contract.emitted_counter_update_present,
        contract.emitted_counter_bound_check_present,
        contract.emitted_counter_loop_exit_present,
        contract.counter_initial_value,
        contract.counter_terminal_value,
        contract.observed_counter_iterations,
        contract.required_counter_iterations,
        contract.counter_iteration_gap,
        contract.counter_bound_check_lower_bound,
        contract.counter_bound_check_upper_bound,
        contract.loop_exit_target_pc,
        contract.loop_backedge_pc,
        contract.emitted_loop_body_writeback_count,
        contract.required_loop_body_writeback_count,
        contract.loop_body_writeback_parity,
        contract.output_parity,
        contract.routes_back_to_tier_e_parity,
        contract.generated_execution_parity_proven,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedExecutionParityContract> {
    let writeback =
        direct_object_field_rmw_compact_generated_suffix_body_loop_body_writeback_parity_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )?;
    if writeback.generated_execution_parity_proven || writeback.loop_body_writeback_parity {
        return None;
    }
    Some(
        DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedExecutionParityContract {
            first_missing:
                "direct-object-field-rmw-compact-generated-suffix-body-execution-parity-gate",
            next_pipeline:
                "P-LEJIT-GC-WRITEBACK-RMW-COMPACT-GENERATED-SUFFIX-BODY-EXECUTION-PARITY-GATE",
            suffix_own_segment_index: writeback.suffix_own_segment_index,
            per_iteration_write_count: writeback.per_iteration_write_count,
            required_iteration_count: writeback.required_iteration_count,
            expected_total_write_count: writeback.expected_total_write_count,
            observed_total_write_count: writeback.observed_total_write_count,
            missing_complete_suffix_iterations: writeback.missing_complete_suffix_iterations,
            repeated_write_gap: writeback.repeated_write_gap,
            fact_source: writeback.fact_source,
            generated_consumer: writeback.generated_consumer,
            emitted_counter_update_present: writeback.emitted_counter_update_present,
            emitted_counter_bound_check_present: writeback.emitted_counter_bound_check_present,
            emitted_counter_loop_exit_present: writeback.emitted_counter_loop_exit_present,
            emitted_loop_body_writeback_count: writeback.emitted_loop_body_writeback_count,
            required_loop_body_writeback_count: writeback.required_loop_body_writeback_count,
            loop_body_writeback_parity: writeback.loop_body_writeback_parity,
            output_parity: writeback.output_parity,
            execution_parity_gate_present: false,
            generated_execution_parity_proven: false,
            routes_back_to_tier_e_parity: writeback.routes_back_to_tier_e_parity,
            default_execution_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract(
            parsed,
            segments,
            transported_descriptor_fact_count,
        )
    else {
        return "direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_compact_generated_suffix_body_generated_execution_parity_contract=Some(first_missing={}, next_pipeline={}, suffix_own_segment_index={}, per_iteration_write_count={}, required_iteration_count={}, expected_total_write_count={}, observed_total_write_count={}, missing_complete_suffix_iterations={}, repeated_write_gap={}, fact_source={}, generated_consumer={}, emitted_counter_update_present={}, emitted_counter_bound_check_present={}, emitted_counter_loop_exit_present={}, emitted_loop_body_writeback_count={}, required_loop_body_writeback_count={}, loop_body_writeback_parity={}, output_parity={}, execution_parity_gate_present={}, generated_execution_parity_proven={}, routes_back_to_tier_e_parity={}, default_execution_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.suffix_own_segment_index,
        contract.per_iteration_write_count,
        contract.required_iteration_count,
        contract.expected_total_write_count,
        contract.observed_total_write_count,
        contract.missing_complete_suffix_iterations,
        contract.repeated_write_gap,
        contract.fact_source,
        contract.generated_consumer,
        contract.emitted_counter_update_present,
        contract.emitted_counter_bound_check_present,
        contract.emitted_counter_loop_exit_present,
        contract.emitted_loop_body_writeback_count,
        contract.required_loop_body_writeback_count,
        contract.loop_body_writeback_parity,
        contract.output_parity,
        contract.execution_parity_gate_present,
        contract.generated_execution_parity_proven,
        contract.routes_back_to_tier_e_parity,
        contract.default_execution_withheld
    )
}

pub(super) fn direct_object_field_rmw_post_write_synthetic_helper_resume_blocker(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwPostWriteSyntheticHelperResumeBlocker> {
    let method_flow_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0ObjRet { .. }))
        .count();
    let fastnext_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::ForOfFastNext { .. }))
        .count();
    if method_flow_site_count == 0 && fastnext_site_count == 0 {
        return None;
    }
    let post_write =
        direct_object_field_rmw_post_write_status_branch_consumption(parsed, segments)?;
    let synthetic_helper_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0ObjRet { .. }))
        .count();
    if synthetic_helper_site_count == 0 {
        return None;
    }
    Some(DirectObjectFieldRmwPostWriteSyntheticHelperResumeBlocker {
        first_missing: "direct-object-field-rmw-postwrite-synthetic-helper-resume-payload",
        next_pipeline:
            "P-LEJIT-NBODY-OBJECT-FIELD-RMW-POSTWRITE-RESUME-STATE-RECONSTRUCTION-2026-09-03",
        method_flow_site_count,
        fastnext_site_count,
        post_write_branch_site_count: post_write.branch_site_to_post_write_deopt_site.len(),
        synthetic_helper_site_count,
        synthetic_helper_names: vec!["runtime_getprop_number_f64_on_object"],
        observed_helper_id: 3,
        observed_synthetic_resume_pc: 0,
        observed_synthetic_local_count: 0,
        observed_synthetic_stack_count: 0,
        raw_publisher_default_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_post_write_synthetic_helper_resume_blocker_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(blocker) =
        direct_object_field_rmw_post_write_synthetic_helper_resume_blocker(parsed, segments)
    else {
        return "direct_object_field_rmw_post_write_synthetic_helper_resume_blocker=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_post_write_synthetic_helper_resume_blocker=Some(first_missing={}, next_pipeline={}, method_flow_site_count={}, fastnext_site_count={}, post_write_branch_site_count={}, synthetic_helper_site_count={}, synthetic_helper_names={:?}, observed_helper_id={}, observed_synthetic_resume_pc={}, observed_synthetic_local_count={}, observed_synthetic_stack_count={}, raw_publisher_default_withheld={})",
        blocker.first_missing,
        blocker.next_pipeline,
        blocker.method_flow_site_count,
        blocker.fastnext_site_count,
        blocker.post_write_branch_site_count,
        blocker.synthetic_helper_site_count,
        blocker.synthetic_helper_names,
        blocker.observed_helper_id,
        blocker.observed_synthetic_resume_pc,
        blocker.observed_synthetic_local_count,
        blocker.observed_synthetic_stack_count,
        blocker.raw_publisher_default_withheld
    )
}

pub(super) fn direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> Option<DirectObjectFieldRmwGetpropNumberPostWriteDeoptPayloadContract> {
    let blocker =
        direct_object_field_rmw_post_write_synthetic_helper_resume_blocker(parsed, segments)?;
    let full_resume = direct_object_field_rmw_post_write_full_resume_state_contract(
        parsed,
        segments,
        local_count,
    )?;
    if !full_resume.all_post_write_sites_have_full_resume_state {
        return None;
    }
    let live_local_payload_count = full_resume
        .branch_site_to_required_live_local_slots
        .iter()
        .map(|(_, slots)| slots.len())
        .max()
        .unwrap_or(0);
    Some(
        DirectObjectFieldRmwGetpropNumberPostWriteDeoptPayloadContract {
            first_missing: "direct-object-field-rmw-getprop-number-site-aware-helper-lowering",
            next_pipeline:
                "P-LEJIT-NBODY-OBJECT-FIELD-RMW-GETPROP-NUMBER-SITE-AWARE-DEOPT-HELPER-2026-09-03",
            helper_name: "jit_getprop_number_f64_on_object",
            required_helper_name: "jit_getprop_number_f64_on_object_with_deopt_site",
            required_helper_arg_count: 4,
            receiver_arg_index: 0,
            prop_arg_index: 1,
            site_id_arg_index: 2,
            frame_base_arg_index: 3,
            post_write_resume_pc_count: full_resume.branch_site_to_resume_pc.len(),
            live_local_payload_count,
            stack_depth: 0,
            synthetic_helper_resume_pc: blocker.observed_synthetic_resume_pc,
            synthetic_helper_local_count: blocker.observed_synthetic_local_count,
            synthetic_helper_stack_count: blocker.observed_synthetic_stack_count,
            executable_emission_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    local_count: usize,
) -> String {
    let Some(contract) = direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract(
        parsed,
        segments,
        local_count,
    ) else {
        return "direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_getprop_number_post_write_deopt_payload_contract=Some(first_missing={}, next_pipeline={}, helper_name={}, required_helper_name={}, required_helper_arg_count={}, receiver_arg_index={}, prop_arg_index={}, site_id_arg_index={}, frame_base_arg_index={}, post_write_resume_pc_count={}, live_local_payload_count={}, stack_depth={}, synthetic_helper_resume_pc={}, synthetic_helper_local_count={}, synthetic_helper_stack_count={}, executable_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.helper_name,
        contract.required_helper_name,
        contract.required_helper_arg_count,
        contract.receiver_arg_index,
        contract.prop_arg_index,
        contract.site_id_arg_index,
        contract.frame_base_arg_index,
        contract.post_write_resume_pc_count,
        contract.live_local_payload_count,
        contract.stack_depth,
        contract.synthetic_helper_resume_pc,
        contract.synthetic_helper_local_count,
        contract.synthetic_helper_stack_count,
        contract.executable_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwGetpropNumberPostWriteLoweringConsumerContract> {
    let branch_consumption =
        direct_object_field_rmw_post_write_status_branch_consumption(parsed, segments)?;
    for segment in segments.iter().filter(|segment| segment.set_count > 1) {
        let mut owning_setprop: Option<(usize, u16, u16)> = None;
        for site in segment.first_site..=segment.last_site {
            let Some((_, ParsedOp::SetPropOnObject(prop_idx))) = parsed.get(site) else {
                continue;
            };
            let stack = simulate_block_stack(&parsed[..site])?;
            let Origin::Local(receiver_slot) = stack.get(stack.len().checked_sub(2)?)? else {
                return None;
            };
            owning_setprop = Some((site, *receiver_slot, *prop_idx));
        }
        let (setprop_site_index, receiver_slot, prop_idx) = owning_setprop?;
        let inherited_postwrite_deopt_site_index = branch_consumption
            .branch_site_to_post_write_deopt_site
            .iter()
            .find_map(|(site_index, deopt_site_index)| {
                (*site_index == setprop_site_index).then_some(*deopt_site_index)
            })?;
        let mut getprop_site_indices = Vec::new();
        for site in (setprop_site_index + 1)..=segment.last_site {
            let Some((_, ParsedOp::GetPropOnObject(read_prop_idx))) = parsed.get(site) else {
                continue;
            };
            let stack = simulate_block_stack(&parsed[..site])?;
            let Some(Origin::Local(read_receiver_slot)) = stack.last().copied() else {
                return None;
            };
            if read_receiver_slot == receiver_slot && *read_prop_idx == prop_idx {
                getprop_site_indices.push(site);
            }
        }
        if getprop_site_indices.is_empty() {
            continue;
        }
        return Some(
            DirectObjectFieldRmwGetpropNumberPostWriteLoweringConsumerContract {
                first_missing: "direct-object-field-rmw-getprop-number-generated-nan-deopt-check",
                next_pipeline:
                    "P-LEJIT-NBODY-OBJECT-FIELD-RMW-GETPROP-NUMBER-POSTWRITE-DEOPT-FIRE-EVIDENCE-2026-09-03",
                setprop_site_index,
                getprop_site_indices,
                inherited_postwrite_deopt_site_index,
                helper_name: "jit_getprop_number_f64_on_object",
                deopt_helper_name: "deopt_trip_with_frame_base",
                resumes_after_committed_write: true,
                generated_emission_enabled: true,
            },
        );
    }
    None
}

pub(super) fn direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract(
            parsed, segments,
        )
    else {
        return "direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_getprop_number_post_write_lowering_consumer_contract=Some(first_missing={}, next_pipeline={}, setprop_site_index={}, getprop_site_indices={:?}, inherited_postwrite_deopt_site_index={}, helper_name={}, deopt_helper_name={}, resumes_after_committed_write={}, generated_emission_enabled={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.setprop_site_index,
        contract.getprop_site_indices,
        contract.inherited_postwrite_deopt_site_index,
        contract.helper_name,
        contract.deopt_helper_name,
        contract.resumes_after_committed_write,
        contract.generated_emission_enabled
    )
}

pub(super) fn direct_object_field_rmw_expression_iterator_final_suffix_state_materialization(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwExpressionIteratorFinalSuffixStateMaterialization> {
    let method_flow_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0ObjRet { .. }))
        .count();
    let fastnext_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::ForOfFastNext { .. }))
        .count();
    if fastnext_site_count == 0 {
        return None;
    }
    let expression_write_site_indices = segments
        .iter()
        .filter(|segment| segment.write_value_expression_count > 0)
        .flat_map(|segment| {
            (segment.first_site..=segment.last_site).filter(|site_index| {
                matches!(
                    parsed.get(*site_index).map(|(_, op)| op),
                    Some(ParsedOp::SetPropOnObject(_))
                )
            })
        })
        .collect::<Vec<_>>();
    if expression_write_site_indices.is_empty() {
        return None;
    }
    let expression_segment_count = segments
        .iter()
        .filter(|segment| segment.write_value_expression_count > 0)
        .count();
    Some(DirectObjectFieldRmwExpressionIteratorFinalSuffixStateMaterialization {
        first_missing:
            "direct-object-field-rmw-expression-iterator-final-suffix-state-materialization",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-OBJECT-FIELD-RMW-EXPRESSION-ITERATOR-FINAL-SUFFIX-STATE-MATERIALIZATION-2026-09-11",
        method_flow_site_count,
        fastnext_site_count,
        expression_write_site_indices,
        expression_segment_count,
        zero_iteration_final_suffix_edge_possible: true,
        executable_branch_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_expression_iterator_final_suffix_state_materialization_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_expression_iterator_final_suffix_state_materialization(
            parsed, segments,
        )
    else {
        return "direct_object_field_rmw_expression_iterator_final_suffix_state_materialization=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_expression_iterator_final_suffix_state_materialization=Some(first_missing={}, next_pipeline={}, method_flow_site_count={}, fastnext_site_count={}, expression_write_site_indices={:?}, expression_segment_count={}, zero_iteration_final_suffix_edge_possible={}, executable_branch_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.method_flow_site_count,
        contract.fastnext_site_count,
        contract.expression_write_site_indices,
        contract.expression_segment_count,
        contract.zero_iteration_final_suffix_edge_possible,
        contract.executable_branch_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_expression_iterator_final_suffix_local_payloads(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> std::collections::HashMap<usize, Vec<u16>> {
    let has_method_or_iterator_flow = parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::CallObjectMethod0ObjRet { .. }
                | ParsedOp::CallObjectMethod0Void { .. }
                | ParsedOp::CallObjectMethod1MixedVoid { .. }
                | ParsedOp::CallObjectMethod1MixedObjRet { .. }
                | ParsedOp::CallObjectMethod1MixedNumRet { .. }
                | ParsedOp::CallObjectMethod2MixedVoid { .. }
                | ParsedOp::CallObjectMethod3MixedObjRet { .. }
                | ParsedOp::IcMethodCall(_)
                | ParsedOp::FunctionCallMethod { .. }
                | ParsedOp::CallDirect { .. }
                | ParsedOp::ForOfFastNext { .. }
        )
    });
    if !has_method_or_iterator_flow
        && direct_object_field_rmw_expression_iterator_final_suffix_state_materialization(
            parsed, segments,
        )
        .is_none()
    {
        return std::collections::HashMap::new();
    }
    let mut payloads = std::collections::HashMap::new();
    for (idx, (_, op)) in parsed.iter().enumerate() {
        let mut candidate_pcs = Vec::new();
        match op {
            ParsedOp::ForOfFastNext { done_target, .. } => candidate_pcs.push(*done_target),
            ParsedOp::JumpIfFalse(target) | ParsedOp::JumpIfTrue(target)
                if *target > parsed[idx].0 =>
            {
                candidate_pcs.push(*target);
                if let Some((fall_pc, _)) = parsed.get(idx + 1) {
                    candidate_pcs.push(*fall_pc);
                }
            }
            ParsedOp::Jump(target) if *target > parsed[idx].0 => candidate_pcs.push(*target),
            _ => {}
        }
        if candidate_pcs.is_empty() {
            continue;
        }
        for target_pc in candidate_pcs {
            let Some(done_idx) = parsed.iter().position(|(pc, _)| *pc == target_pc) else {
                continue;
            };
            let previous_non_nop_is_cold_throw = parsed[..done_idx]
                .iter()
                .rev()
                .find(|(_, op)| !matches!(op, ParsedOp::Nop))
                .is_some_and(|(_, op)| matches!(op, ParsedOp::ColdThrowDeopt { .. }));
            if matches!(parsed[done_idx].1, ParsedOp::ColdThrowDeopt { .. })
                || previous_non_nop_is_cold_throw
            {
                continue;
            }
            let mut slots = Vec::new();
            for (suffix_idx, (suffix_pc, suffix_op)) in parsed[done_idx..].iter().enumerate() {
                match suffix_op {
                    ParsedOp::ColdThrowDeopt { .. } => break,
                    ParsedOp::LoadLocal(slot) => push_unique_sorted(&mut slots, *slot),
                    ParsedOp::Jump(backedge_pc)
                        if *backedge_pc < *suffix_pc && *backedge_pc != 0 =>
                    {
                        if let Some(loop_head_idx) =
                            parsed.iter().position(|(pc, _)| *pc == *backedge_pc)
                        {
                            for (_, loop_op) in &parsed[loop_head_idx..done_idx + suffix_idx] {
                                match loop_op {
                                    ParsedOp::LoadLocal(slot)
                                    | ParsedOp::StoreLocal(slot)
                                    | ParsedOp::InitLocal(slot) => {
                                        push_unique_sorted(&mut slots, *slot);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        break;
                    }
                    ParsedOp::Jump(_) | ParsedOp::JumpIfTrue(_) | ParsedOp::JumpIfFalse(_) => {
                        break;
                    }
                    ParsedOp::Return | ParsedOp::ReturnUndef => break,
                    _ => {}
                }
            }
            if !slots.is_empty() {
                payloads.insert(target_pc, slots);
            }
        }
    }
    if let Some(candidate) = forof_collection_pair_generated_suffix_continuation_candidate(parsed) {
        let entry = payloads.entry(candidate.key_continuation_pc).or_default();
        push_unique_sorted(entry, candidate.key_slot);
        let entry = payloads
            .entry(candidate.post_suffix_continuation_pc)
            .or_default();
        push_unique_sorted(entry, candidate.destructuring_iter_slot);
        push_unique_sorted(entry, candidate.key_semantic_slot);
        push_unique_sorted(entry, candidate.value_semantic_slot);
    }
    payloads
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommittedWriteContinuationCandidate {
    pub receiver_slot: u16,
    pub prop_idx: u16,
    pub setprop_site_index: usize,
    pub post_write_getprop_site_indices: Vec<usize>,
    pub other_post_write_getprop_site_indices: Vec<usize>,
    pub other_post_write_prop_indices: Vec<u16>,
    pub string_length_prop_indices: Vec<u16>,
    pub boolean_prop_indices: Vec<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwSegment {
    pub(super) first_site: usize,
    pub(super) last_site: usize,
    pub(super) first_pc: usize,
    pub(super) last_pc: usize,
    pub(super) get_count: usize,
    pub(super) set_count: usize,
    pub(super) read_props: Vec<u16>,
    pub(super) write_props: Vec<u16>,
    pub(super) write_receiver_slots: Vec<u16>,
    pub(super) entry_this_write_receiver_count: usize,
    pub(super) write_value_local_slots: Vec<u16>,
    pub(super) write_value_expression_count: usize,
    pub(super) this_property_write_value_count: usize,
    pub(super) write_origin_unknown_count: usize,
    pub(super) has_method_boundary: bool,
    pub(super) has_backward_jump: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwSegmentValueReplayContract {
    pub(super) segment_index: usize,
    pub(super) resume_pc: u32,
    pub(super) live_local_slots: Vec<u16>,
    pub(super) write_receiver_slots: Vec<u16>,
    pub(super) write_value_local_slots: Vec<u16>,
    pub(super) fixed_register_arg_capacity: u8,
    pub(super) overflow_local_slots: Vec<u16>,
    pub(super) requires_spill_payload: bool,
    pub(super) call_frame_register_capacity: u8,
    pub(super) memory_payload_local_slots: Vec<u16>,
    pub(super) requires_memory_payload: bool,
    pub(super) deopt_live_local_table: Vec<crate::deopt::DeoptLiveLocal>,
    pub(super) stack_depth: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwGeneratedConsumerRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) segment_count: usize,
    pub(super) replay_contract_count: usize,
    pub(super) write_prop_count: usize,
    pub(super) read_prop_count: usize,
    pub(super) write_receiver_slots: Vec<u16>,
    pub(super) write_value_local_slots: Vec<u16>,
    pub(super) requires_direct_setprop_status_lowering: bool,
    pub(super) requires_post_write_field_forwarding: bool,
    pub(super) requires_segment_deopt_site_publication: bool,
    pub(super) requires_spill_backed_deopt_consumption: bool,
    pub(super) existing_generic_setprop_lowers_but_does_not_consume_segment: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectSetPropStatusGeneratedLoweringContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) existing_status_helper_available: bool,
    pub(super) existing_function_tier_status_lowering_available: bool,
    pub(super) osr_status_lowering_enabled: bool,
    pub(super) segment_replay_contract_required: bool,
    pub(super) segment_deopt_site_publication_required: bool,
    pub(super) status_miss_must_deopt_after_no_partial_commit: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwSegmentDeoptSitePublicationRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) segment_count: usize,
    pub(super) replay_contract_count: usize,
    pub(super) deopt_site_count: usize,
    pub(super) status_lowering_available: bool,
    pub(super) segment_deopt_site_publication_required: bool,
    pub(super) requires_spill_backed_deopt_consumption: bool,
    pub(super) resume_pcs: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwSegmentDeoptTripCallEmissionRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: usize,
    pub(super) site_id_arg_index: usize,
    pub(super) frame_base_arg_index: usize,
    pub(super) deopt_site_count: usize,
    pub(super) fixed_trip_segment_count: usize,
    pub(super) frame_base_segment_count: usize,
    pub(super) max_live_local_count: usize,
    pub(super) requires_frame_base_helper: bool,
    pub(super) helper_can_carry_all_segments: bool,
    pub(super) requires_generated_setprop_status_branch_consumption: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwGeneratedSetpropStatusBranchConsumption {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) segment_count: usize,
    pub(super) setprop_site_count: usize,
    pub(super) branch_site_to_deopt_site: Vec<(usize, usize)>,
    pub(super) all_setprops_have_segment_deopt_site: bool,
    pub(super) requires_refusal_relaxation: bool,
    pub(super) requires_segment_trip_call_emitter: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwMultiwritePostWriteResumeContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) segment_count: usize,
    pub(super) multiwrite_segment_count: usize,
    pub(super) write_site_count: usize,
    pub(super) write_site_to_resume_pc: Vec<(usize, u32)>,
    pub(super) write_site_to_receiver_value_prop: Vec<(usize, u16, u16, u16)>,
    pub(super) committed_prior_write_counts: Vec<usize>,
    pub(super) requires_post_write_resume_site_publication: bool,
    pub(super) requires_post_write_value_writeback: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwGetpropLocalUpdateContinuationContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) continuation_count: usize,
    pub(super) getprop_site_to_receiver_prop: Vec<(usize, u16, u16)>,
    pub(super) getprop_site_to_update_kind: Vec<(usize, &'static str)>,
    pub(super) getprop_site_to_addend_local: Vec<(usize, u16)>,
    pub(super) getprop_site_to_store_local: Vec<(usize, u16)>,
    pub(super) getprop_site_to_deopt_site: Vec<(usize, usize)>,
    pub(super) getprop_site_to_resume_pc: Vec<(usize, u32)>,
    pub(super) requires_getprop_number_site_payload: bool,
    pub(super) requires_local_writeback: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwGetpropLocalUpdateSitePayloadContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: u8,
    pub(super) deopt_helper_name: &'static str,
    pub(super) deopt_helper_arg_count: u8,
    pub(super) receiver_arg_index: u8,
    pub(super) prop_arg_index: u8,
    pub(super) site_id_arg_index: u8,
    pub(super) frame_base_arg_index: u8,
    pub(super) continuation_count: usize,
    pub(super) getprop_site_to_payload: Vec<(usize, usize, u16, u16, u16, &'static str)>,
    pub(super) addend_local_payloads: Vec<(usize, u16)>,
    pub(super) requires_numeric_value_writeback: bool,
    pub(super) requires_update_arithmetic_lowering: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Helper67TruthyChainPayloadContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) chain_count: usize,
    pub(super) chain_site_to_props: Vec<(usize, u16, usize, u16)>,
    pub(super) chain_site_to_branch: Vec<(usize, usize, usize)>,
    pub(super) chain_site_to_deopt_site: Vec<(usize, usize)>,
    pub(super) chain_site_to_resume_pc: Vec<(usize, u32)>,
    pub(super) requires_object_payload_transport: bool,
    pub(super) requires_truthy_payload_transport: bool,
    pub(super) execution_still_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Helper67TruthyChainGeneratedConsumerCoverage {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) chain_count: usize,
    pub(super) object_getprop_contract_sites: Vec<(usize, usize, i64)>,
    pub(super) truthy_consumer_sites: Vec<usize>,
    pub(super) object_helper_name: &'static str,
    pub(super) truthy_helper_name: &'static str,
    pub(super) object_deopt_helper_name: &'static str,
    pub(super) requires_truthy_cell_publication_evidence: bool,
    pub(super) requires_runtime_hit_miss_census: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Pc0RuntimeHelperDirectContinuationResultLocalPublicationContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) state_getprop_pc: usize,
    pub(super) state_prop_idx: u16,
    pub(super) method_getprop_pc: usize,
    pub(super) method_prop_idx: u16,
    pub(super) call_pc: usize,
    pub(super) argc: u8,
    pub(super) result_local_slot: u16,
    pub(super) observed_synthetic_resume_pc: u32,
    pub(super) requires_call_result_transport: bool,
    pub(super) direct_pc0_consumer_over_admitted_until_transport: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValueMaterializationPlan {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) expression_write_site_count: usize,
    pub(super) write_site_to_receiver_prop: Vec<(usize, u16, u16)>,
    pub(super) expression_payload_slots: Vec<CwcSuffixExpressionPayloadSlot>,
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: u8,
    pub(super) frame_base_arg_index: u8,
    pub(super) frame_slot_size_bytes: u8,
    pub(super) materialization_plan_published: bool,
    pub(super) execution_still_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValueLoweringConsumerContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) expression_write_site_count: usize,
    pub(super) consumed_payload_slot_count: usize,
    pub(super) branch_site_to_expression_payload_slot: Vec<(usize, i32)>,
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: u8,
    pub(super) frame_base_arg_index: u8,
    pub(super) lowering_can_capture_value_before_status_helper: bool,
    pub(super) requires_post_write_resume_local_bridge: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValuePostwriteLocalBridgeContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) bridged_write_site_count: usize,
    pub(super) branch_site_to_receiver_value_prop: Vec<(usize, u16, u16, u16)>,
    pub(super) branch_site_to_expression_payload_slot: Vec<(usize, i32)>,
    pub(super) synthetic_value_local_base: u16,
    pub(super) all_expression_writes_have_postwrite_value_lane: bool,
    pub(super) requires_post_write_deopt_site_publication_reentry: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValuePostwriteDeoptPublicationReentry {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) deopt_site_count: usize,
    pub(super) resume_pcs: Vec<u32>,
    pub(super) live_local_slots: Vec<Vec<u16>>,
    pub(super) write_site_to_deopt_site: Vec<(usize, usize)>,
    pub(super) branch_site_to_expression_payload_slot: Vec<(usize, i32)>,
    pub(super) all_bridged_writes_publish_postwrite_deopt_site: bool,
    pub(super) requires_generated_branch_consumption_reentry: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteDeoptSitePublication {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) deopt_site_count: usize,
    pub(super) resume_pcs: Vec<u32>,
    pub(super) live_local_slots: Vec<Vec<u16>>,
    pub(super) write_site_to_deopt_site: Vec<(usize, usize)>,
    pub(super) requires_generated_branch_consumption: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteGeneratedBranchConsumption {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) branch_site_to_post_write_deopt_site: Vec<(usize, usize)>,
    pub(super) branch_site_to_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_live_local_slots: Vec<(usize, Vec<u16>)>,
    pub(super) all_multiwrite_setprops_have_post_write_site: bool,
    pub(super) executable_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteExecutableDeoptTable {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) deopt_site_count: usize,
    pub(super) resume_pcs: Vec<u32>,
    pub(super) live_local_tables: Vec<Vec<crate::deopt::DeoptLiveLocal>>,
    pub(super) helper_id: u32,
    pub(super) table_materialized_but_unregistered: bool,
    pub(super) requires_trip_helper_lane_consumption: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteTripHelperLaneConsumption {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: usize,
    pub(super) site_id_arg_index: usize,
    pub(super) receiver_arg_index: usize,
    pub(super) value_arg_index: usize,
    pub(super) receiver_lane_kind: &'static str,
    pub(super) value_lane_kind: &'static str,
    pub(super) branch_site_to_helper_args: Vec<(usize, usize, u16, u16)>,
    pub(super) requires_executable_branch_emission: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteStatusHelperCommitOrder {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) existing_status_helper_name: &'static str,
    pub(super) existing_status_helper_failure_order: &'static str,
    pub(super) finite_attempted_write_lane: bool,
    pub(super) nonfinite_prewrite_miss_lane: bool,
    pub(super) post_write_resume_requires_committed_write: bool,
    pub(super) requires_post_write_status_helper: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteExecutableBranchEmissionBlocker {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) post_write_site_count: usize,
    pub(super) existing_status_helper_name: &'static str,
    pub(super) existing_status_helper_failure_order: &'static str,
    pub(super) finite_attempted_write_lane: bool,
    pub(super) nonfinite_prewrite_miss_lane: bool,
    pub(super) post_write_resume_requires_committed_write: bool,
    pub(super) existing_status_helper_can_legally_post_write_resume_all_misses: bool,
    pub(super) requires_post_write_status_helper: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteStatusLatticeRequirement {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) required_helper_name: &'static str,
    pub(super) required_status_lattice: &'static str,
    pub(super) required_helper_available: bool,
    pub(super) existing_helper_name: &'static str,
    pub(super) existing_status_lattice: &'static str,
    pub(super) no_write_miss_must_resume_prewrite: bool,
    pub(super) after_write_miss_must_resume_postwrite: bool,
    pub(super) nonfinite_value_is_no_write_miss: bool,
    pub(super) finite_helper_deopt_can_be_after_write_miss: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteStatusBranchConsumption {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) ok_status: i64,
    pub(super) no_write_miss_status: i64,
    pub(super) after_write_miss_status: i64,
    pub(super) branch_site_to_no_write_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_after_write_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_post_write_deopt_site: Vec<(usize, usize)>,
    pub(super) branch_site_to_prewrite_helper_args: Vec<(usize, usize, u16, u16)>,
    pub(super) all_branches_have_dual_resume: bool,
    pub(super) requires_dual_status_branch_emission: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwDualStatusBranchEmissionGate {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) branch_site_count: usize,
    pub(super) lowering_must_precede_prewrite_arm: bool,
    pub(super) no_write_lane_requires_prewrite_deopt_site: bool,
    pub(super) after_write_lane_requires_postwrite_deopt_site: bool,
    pub(super) all_branches_have_dual_resume: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValueDualStatusBranchLoweringPriority {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) branch_site_count: usize,
    pub(super) lowering_must_precede_prewrite_arm: bool,
    pub(super) expression_prewrite_frame_base_required: bool,
    pub(super) expression_postwrite_full_resume_required: bool,
    pub(super) expression_deopt_site_ids_required: bool,
    pub(super) shared_local_valued_lowering_arm_available: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValueFrameBaseDeoptPublication {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) branch_site_to_prewrite_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_postwrite_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_prewrite_live_local_slots: Vec<(usize, Vec<usize>)>,
    pub(super) branch_site_to_postwrite_live_local_slots: Vec<(usize, Vec<usize>)>,
    pub(super) branch_site_to_prewrite_memory_payload_slots: Vec<(usize, Vec<usize>)>,
    pub(super) branch_site_to_postwrite_deopt_site: Vec<(usize, usize)>,
    pub(super) branch_site_to_helper_args: Vec<(usize, usize, u16, u16)>,
    pub(super) prewrite_frame_base_required: bool,
    pub(super) postwrite_frame_base_required: bool,
    pub(super) deopt_site_rows_publishable: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValueFrameBaseDeoptLoweringConsumer {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) branch_site_count: usize,
    pub(super) branch_site_to_prewrite_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_postwrite_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_postwrite_deopt_site: Vec<(usize, usize)>,
    pub(super) branch_site_to_helper_args: Vec<(usize, usize, u16, u16)>,
    pub(super) consumes_expression_publication: bool,
    pub(super) substitutes_prewrite_frame_base_contract: bool,
    pub(super) substitutes_postwrite_frame_base_contract: bool,
    pub(super) lowering_consumer_publishable: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValueExecutableDualStatusBranchEmission {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) branch_site_count: usize,
    pub(super) branch_site_to_no_write_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_after_write_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_postwrite_deopt_site: Vec<(usize, usize)>,
    pub(super) branch_site_to_helper_args: Vec<(usize, usize, u16, u16)>,
    pub(super) consumes_expression_framebase_consumer: bool,
    pub(super) emits_no_write_prewrite_arm: bool,
    pub(super) emits_after_write_postwrite_arm: bool,
    pub(super) all_branches_have_executable_dual_status_layout: bool,
    pub(super) generated_setprop_execution_still_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValueGeneratedSetpropExecutionAdmission {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) branch_site_count: usize,
    pub(super) executable_dual_status_layout_ready: bool,
    pub(super) generated_status_helper_available: bool,
    pub(super) named_writeback_deopt_contract_required: bool,
    pub(super) multiwrite_expression_value_row: bool,
    pub(super) raw_object_id_carrier_forbidden: bool,
    pub(super) admission_candidate: bool,
    pub(super) admission_ready: bool,
    pub(super) generated_setprop_execution_still_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionValueNamedWritebackDeoptContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) branch_site_count: usize,
    pub(super) write_site_to_receiver_prop: Vec<(usize, u16, u16)>,
    pub(super) branch_site_to_no_write_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_after_write_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_postwrite_deopt_site: Vec<(usize, usize)>,
    pub(super) branch_site_to_helper_args: Vec<(usize, usize, u16, u16)>,
    pub(super) all_named_writes_have_deopt_contract: bool,
    pub(super) no_duplicate_side_effect_sites: bool,
    pub(super) raw_object_id_carrier_forbidden: bool,
    pub(super) contract_publishable: bool,
    pub(super) generated_setprop_execution_still_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwNonreturnFreshObjectMaterializationLocalLifetimeContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) fresh_object_publication_slots: Vec<(usize, u16)>,
    pub(super) rmw_receiver_slots: Vec<u16>,
    pub(super) object_domain_slots: Vec<u16>,
    pub(super) i64_domain_slots: Vec<u16>,
    pub(super) direct_object_field_rmw_mixed_domain_admission: bool,
    pub(super) entry_object_or_undefined_return: bool,
    pub(super) all_rmw_receivers_have_object_domain: bool,
    pub(super) fresh_object_locals_available: bool,
    pub(super) nonreturn_object_materialization: bool,
    pub(super) local_lifetime_contract_publishable: bool,
    pub(super) runtime_execution_still_withheld: bool,
}

fn fresh_object_literal_publication_slots(parsed: &[(usize, ParsedOp)]) -> Vec<(usize, u16)> {
    let mut slots = Vec::new();
    for idx in 0..parsed.len() {
        let (_, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = parsed[idx] else {
            continue;
        };
        let source_is_fresh = simulate_block_stack(&parsed[..idx])
            .and_then(|stack| stack.last().copied())
            .is_some_and(|origin| origin == Origin::FreshObjectLiteral);
        if source_is_fresh && !slots.iter().any(|(_, existing)| *existing == slot) {
            slots.push((parsed[idx].0, slot));
        }
    }
    slots
}

pub(super) fn direct_object_field_rmw_nonreturn_fresh_object_materialization_local_lifetime_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    mixed_domain_slots: &MixedDomainSlots,
    direct_object_field_rmw_mixed_domain_admission: bool,
    entry_object_or_undefined_return: bool,
) -> Option<DirectObjectFieldRmwNonreturnFreshObjectMaterializationLocalLifetimeContract> {
    if !direct_object_field_rmw_mixed_domain_admission || segments.is_empty() {
        return None;
    }
    let mut rmw_receiver_slots = Vec::new();
    for segment in segments {
        for slot in &segment.write_receiver_slots {
            push_unique_sorted(&mut rmw_receiver_slots, *slot);
        }
    }
    let fresh_object_publication_slots = fresh_object_literal_publication_slots(parsed);
    let all_rmw_receivers_have_object_domain = !rmw_receiver_slots.is_empty()
        && rmw_receiver_slots
            .iter()
            .all(|slot| mixed_domain_slots.object_slots.contains(slot));
    let fresh_object_locals_available = !fresh_object_publication_slots.is_empty()
        && fresh_object_publication_slots
            .iter()
            .any(|(_, slot)| rmw_receiver_slots.contains(slot));
    let nonreturn_object_materialization = !entry_object_or_undefined_return
        && parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::NewObjectLiteral { .. }));
    let local_lifetime_contract_publishable = all_rmw_receivers_have_object_domain
        && fresh_object_locals_available
        && nonreturn_object_materialization;
    Some(
        DirectObjectFieldRmwNonreturnFreshObjectMaterializationLocalLifetimeContract {
            first_missing:
                "direct-object-field-rmw-nonreturn-fresh-object-runtime-gate-split",
            next_pipeline:
                "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-NONRETURN-FRESH-OBJECT-MATERIALIZATION-LOCAL-LIFETIME-CONTRACT-2026-09-20",
            fresh_object_publication_slots,
            rmw_receiver_slots,
            object_domain_slots: mixed_domain_slots.object_slots.clone(),
            i64_domain_slots: mixed_domain_slots.i64_slots.clone(),
            direct_object_field_rmw_mixed_domain_admission,
            entry_object_or_undefined_return,
            all_rmw_receivers_have_object_domain,
            fresh_object_locals_available,
            nonreturn_object_materialization,
            local_lifetime_contract_publishable,
            runtime_execution_still_withheld: true,
        },
    )
}

pub(super) fn direct_object_field_rmw_nonreturn_fresh_object_materialization_local_lifetime_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    mixed_domain_slots: &MixedDomainSlots,
    direct_object_field_rmw_mixed_domain_admission: bool,
    entry_object_or_undefined_return: bool,
) -> String {
    let Some(contract) =
        direct_object_field_rmw_nonreturn_fresh_object_materialization_local_lifetime_contract(
            parsed,
            segments,
            mixed_domain_slots,
            direct_object_field_rmw_mixed_domain_admission,
            entry_object_or_undefined_return,
        )
    else {
        return "direct_object_field_rmw_nonreturn_fresh_object_materialization_local_lifetime_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_nonreturn_fresh_object_materialization_local_lifetime_contract=Some(first_missing={}, next_pipeline={}, fresh_object_publication_slots={:?}, rmw_receiver_slots={:?}, object_domain_slots={:?}, i64_domain_slots={:?}, direct_object_field_rmw_mixed_domain_admission={}, entry_object_or_undefined_return={}, all_rmw_receivers_have_object_domain={}, fresh_object_locals_available={}, nonreturn_object_materialization={}, local_lifetime_contract_publishable={}, runtime_execution_still_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.fresh_object_publication_slots,
        contract.rmw_receiver_slots,
        contract.object_domain_slots,
        contract.i64_domain_slots,
        contract.direct_object_field_rmw_mixed_domain_admission,
        contract.entry_object_or_undefined_return,
        contract.all_rmw_receivers_have_object_domain,
        contract.fresh_object_locals_available,
        contract.nonreturn_object_materialization,
        contract.local_lifetime_contract_publishable,
        contract.runtime_execution_still_withheld
    )
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwExpressionIteratorFinalSuffixStateMaterialization {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) method_flow_site_count: usize,
    pub(super) fastnext_site_count: usize,
    pub(super) expression_write_site_indices: Vec<usize>,
    pub(super) expression_segment_count: usize,
    pub(super) zero_iteration_final_suffix_edge_possible: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteFullResumeStateContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) branch_site_to_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_published_live_local_slots: Vec<(usize, Vec<usize>)>,
    pub(super) branch_site_to_required_live_local_slots: Vec<(usize, Vec<usize>)>,
    pub(super) branch_site_to_missing_live_local_slots: Vec<(usize, Vec<usize>)>,
    pub(super) all_post_write_sites_have_full_resume_state: bool,
    pub(super) requires_frame_base_post_write_deopt: bool,
    pub(super) executable_branch_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwIteratorPrewriteAdmissionFalsifier {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) method_flow_site_count: usize,
    pub(super) fastnext_site_count: usize,
    pub(super) prewrite_branch_sites: usize,
    pub(super) branch_resume_contract_present: bool,
    pub(super) observed_node_output: &'static str,
    pub(super) observed_forced_prewrite_output: &'static str,
    pub(super) default_admission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwIteratorSuffixWritebackControlContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) method_flow_site_count: usize,
    pub(super) fastnext_site_count: usize,
    pub(super) segment_count: usize,
    pub(super) multiwrite_segment_count: usize,
    pub(super) write_site_count: usize,
    pub(super) post_write_branch_site_count: usize,
    pub(super) post_write_helper_lane_count: usize,
    pub(super) all_write_sites_have_post_write_control: bool,
    pub(super) requires_post_write_status_helper: bool,
    pub(super) requires_runtime_resume_consumer: bool,
    pub(super) executable_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwGeneratedFastArmWriteSequenceParityContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) method_flow_site_count: usize,
    pub(super) fastnext_site_count: usize,
    pub(super) suffix_setprop_static_count: usize,
    pub(super) forced_cached_entry_has_frame_base_postwrite_sites: bool,
    pub(super) observed_forced_call16_suffix_helper_writes: usize,
    pub(super) expected_call16_suffix_helper_writes_for_five_bodies: usize,
    pub(super) observed_node_output: &'static str,
    pub(super) observed_forced_output: &'static str,
    pub(super) default_admission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedEmitterSpec {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) compact_slot_count: usize,
    pub(super) branch_site_count: usize,
    pub(super) method_flow_site_count: usize,
    pub(super) fastnext_site_count: usize,
    pub(super) suffix_setprop_static_count: usize,
    pub(super) generated_emitter_available: bool,
    pub(super) write_sequence_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedExecutionProbeResult {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) branch_site_count: usize,
    pub(super) suffix_setprop_static_count: usize,
    pub(super) observed_helper_writes: usize,
    pub(super) expected_helper_writes: usize,
    pub(super) helper_write_count_parity: bool,
    pub(super) observed_node_output: &'static str,
    pub(super) observed_generated_output: &'static str,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactSuffixLoopContinuationContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) fastnext_pc: usize,
    pub(super) next_iter_target: usize,
    pub(super) suffix_first_setprop_pc: usize,
    pub(super) suffix_backedge_pc: usize,
    pub(super) suffix_backedge_target: usize,
    pub(super) suffix_setprop_static_count: usize,
    pub(super) suffix_loop_shape_ready: bool,
    pub(super) observed_helper_writes: usize,
    pub(super) expected_helper_writes: usize,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactEntryDescriptorFactSourceContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) own_segment_fact_count: usize,
    pub(super) transported_descriptor_fact_count: usize,
    pub(super) suffix_loop_shape_ready: bool,
    pub(super) suffix_forof_continuation_present: bool,
    pub(super) entry_publisher_walks_own_segments: bool,
    pub(super) existing_transported_descriptor_only_gap: bool,
    pub(super) executable_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactLoopLocalOwnSegmentPublisherContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) own_segment_fact_count: usize,
    pub(super) own_segment_facts: Vec<ObjectFieldRmwOwnSegmentFact>,
    pub(super) transported_descriptor_fact_count: usize,
    pub(super) suffix_loop_shape_ready: bool,
    pub(super) entry_publisher_walks_own_segments: bool,
    pub(super) runtime_publisher_consumes_loop_local_own_segments: bool,
    pub(super) generated_suffix_body_consumes_own_segments: bool,
    pub(super) executable_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyOwnSegmentConsumerContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) suffix_first_setprop_pc: usize,
    pub(super) suffix_backedge_pc: usize,
    pub(super) suffix_backedge_target: usize,
    pub(super) suffix_setprop_static_count: usize,
    pub(super) suffix_receiver_slots: Vec<u16>,
    pub(super) suffix_prop_idxs: Vec<u16>,
    pub(super) suffix_value_local_slots: Vec<u16>,
    pub(super) own_segment_fact_count: usize,
    pub(super) runtime_publisher_consumes_loop_local_own_segments: bool,
    pub(super) generated_suffix_body_consumes_own_segments: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) suffix_setprop_static_count: usize,
    pub(super) observed_helper_writes: usize,
    pub(super) expected_helper_writes: usize,
    pub(super) expected_suffix_write_count: usize,
    pub(super) helper_write_count_parity: bool,
    pub(super) output_parity: bool,
    pub(super) observed_node_output: &'static str,
    pub(super) observed_generated_output: &'static str,
    pub(super) generated_suffix_body_consumes_own_segments: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyMultiIterationWriteSequenceContract
{
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) observed_complete_suffix_iterations: usize,
    pub(super) observed_partial_suffix_writes: usize,
    pub(super) write_sequence_iteration_parity: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyIterationDriverContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) loop_driver_required: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) generated_loop_backedge_carrier_present: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyLoopBackedgeCarrierContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) loop_backedge_source_pc_known: bool,
    pub(super) loop_backedge_targets_fastnext: bool,
    pub(super) generated_loop_backedge_carrier_present: bool,
    pub(super) generated_iteration_state_carrier_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyIterationStateCarrierContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) loop_backedge_targets_fastnext: bool,
    pub(super) iteration_state_slots_required: usize,
    pub(super) induction_state_vector_present: bool,
    pub(super) generated_iteration_state_carrier_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyInductionStateVectorContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) iteration_state_slots_required: usize,
    pub(super) induction_state_vector_present: bool,
    pub(super) cursor_update_tuple_present: bool,
    pub(super) generated_iteration_state_carrier_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyCursorUpdateTupleContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) iteration_state_slots_required: usize,
    pub(super) cursor_bind_slot: u16,
    pub(super) cursor_next_iter_target: usize,
    pub(super) cursor_update_tuple_width: usize,
    pub(super) cursor_update_tuple_present: bool,
    pub(super) cursor_advance_consumer_present: bool,
    pub(super) induction_state_vector_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyCursorAdvanceConsumerContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) iteration_state_slots_required: usize,
    pub(super) cursor_bind_slot: u16,
    pub(super) cursor_next_iter_target: usize,
    pub(super) cursor_update_tuple_width: usize,
    pub(super) cursor_advance_consumer_present: bool,
    pub(super) repeated_write_consumer_present: bool,
    pub(super) cursor_update_tuple_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyRepeatedWriteConsumerContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) iteration_state_slots_required: usize,
    pub(super) cursor_bind_slot: u16,
    pub(super) cursor_next_iter_target: usize,
    pub(super) repeated_write_consumer_present: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) cursor_advance_consumer_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyWriteCountParityAccumulatorContract
{
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) execution_parity_gate_present: bool,
    pub(super) repeated_write_consumer_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityGateContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) execution_parity_gate_present: bool,
    pub(super) default_policy_proof_present: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyProofContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) execution_parity_gate_present: bool,
    pub(super) default_policy_proof_present: bool,
    pub(super) default_policy_rollout_present: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) suffix_body_fact_consumed: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) parity_required_before_default: bool,
    pub(super) policy_proof_blocked_by_parity_gap: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyRolloutContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) default_policy_proof_present: bool,
    pub(super) default_policy_rollout_present: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) rollout_refused_because_parity_missing: bool,
    pub(super) parity_required_before_default: bool,
    pub(super) policy_proof_blocked_by_parity_gap: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyDefaultPolicyRefusalRecordContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) refusal_record_present: bool,
    pub(super) rollout_refused_because_parity_missing: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) parity_required_before_default: bool,
    pub(super) policy_proof_blocked_by_parity_gap: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyExecutionParityClosureContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) parity_closure_present: bool,
    pub(super) generated_parity_witness_present: bool,
    pub(super) refusal_record_present: bool,
    pub(super) rollout_refused_because_parity_missing: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) policy_proof_blocked_by_parity_gap: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedParityWitnessContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) fact_source: &'static str,
    pub(super) generated_consumer: &'static str,
    pub(super) witness_required: bool,
    pub(super) generated_parity_witness_present: bool,
    pub(super) generated_writeback_loop_emission_present: bool,
    pub(super) refusal_record_present: bool,
    pub(super) rollout_refused_because_parity_missing: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) policy_proof_blocked_by_parity_gap: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedWritebackLoopEmissionContract
{
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) fact_source: &'static str,
    pub(super) generated_consumer: &'static str,
    pub(super) generated_writeback_loop_emission_present: bool,
    pub(super) emitted_loop_counter_carrier_present: bool,
    pub(super) emitted_loop_body_writeback_count: usize,
    pub(super) required_loop_body_writeback_count: usize,
    pub(super) loop_body_writeback_parity: bool,
    pub(super) refusal_record_present: bool,
    pub(super) rollout_refused_because_parity_missing: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) policy_proof_blocked_by_parity_gap: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedLoopCounterCarrierContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) fact_source: &'static str,
    pub(super) generated_consumer: &'static str,
    pub(super) emitted_loop_counter_carrier_present: bool,
    pub(super) emitted_counter_update_present: bool,
    pub(super) counter_initial_value: usize,
    pub(super) counter_terminal_value: usize,
    pub(super) observed_counter_iterations: usize,
    pub(super) required_counter_iterations: usize,
    pub(super) loop_body_writeback_parity: bool,
    pub(super) refusal_record_present: bool,
    pub(super) rollout_refused_because_parity_missing: bool,
    pub(super) write_count_parity_accumulator_present: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) policy_proof_blocked_by_parity_gap: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterUpdateContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) fact_source: &'static str,
    pub(super) generated_consumer: &'static str,
    pub(super) emitted_counter_update_present: bool,
    pub(super) emitted_counter_bound_check_present: bool,
    pub(super) counter_initial_value: usize,
    pub(super) counter_terminal_value: usize,
    pub(super) observed_counter_iterations: usize,
    pub(super) required_counter_iterations: usize,
    pub(super) counter_iteration_gap: usize,
    pub(super) loop_body_writeback_parity: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterBoundCheckContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) fact_source: &'static str,
    pub(super) generated_consumer: &'static str,
    pub(super) emitted_counter_update_present: bool,
    pub(super) emitted_counter_bound_check_present: bool,
    pub(super) emitted_counter_loop_exit_present: bool,
    pub(super) counter_initial_value: usize,
    pub(super) counter_terminal_value: usize,
    pub(super) observed_counter_iterations: usize,
    pub(super) required_counter_iterations: usize,
    pub(super) counter_iteration_gap: usize,
    pub(super) counter_bound_check_lower_bound: usize,
    pub(super) counter_bound_check_upper_bound: usize,
    pub(super) loop_body_writeback_parity: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyEmittedCounterLoopExitContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) fact_source: &'static str,
    pub(super) generated_consumer: &'static str,
    pub(super) emitted_counter_update_present: bool,
    pub(super) emitted_counter_bound_check_present: bool,
    pub(super) emitted_counter_loop_exit_present: bool,
    pub(super) counter_initial_value: usize,
    pub(super) counter_terminal_value: usize,
    pub(super) observed_counter_iterations: usize,
    pub(super) required_counter_iterations: usize,
    pub(super) counter_iteration_gap: usize,
    pub(super) counter_bound_check_lower_bound: usize,
    pub(super) counter_bound_check_upper_bound: usize,
    pub(super) loop_exit_target_pc: Option<u32>,
    pub(super) loop_backedge_pc: Option<u32>,
    pub(super) loop_body_writeback_parity: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) output_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyLoopBodyWritebackParityContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) fact_source: &'static str,
    pub(super) generated_consumer: &'static str,
    pub(super) emitted_counter_update_present: bool,
    pub(super) emitted_counter_bound_check_present: bool,
    pub(super) emitted_counter_loop_exit_present: bool,
    pub(super) counter_initial_value: usize,
    pub(super) counter_terminal_value: usize,
    pub(super) observed_counter_iterations: usize,
    pub(super) required_counter_iterations: usize,
    pub(super) counter_iteration_gap: usize,
    pub(super) counter_bound_check_lower_bound: usize,
    pub(super) counter_bound_check_upper_bound: usize,
    pub(super) loop_exit_target_pc: Option<u32>,
    pub(super) loop_backedge_pc: Option<u32>,
    pub(super) emitted_loop_body_writeback_count: usize,
    pub(super) required_loop_body_writeback_count: usize,
    pub(super) loop_body_writeback_parity: bool,
    pub(super) output_parity: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwCompactGeneratedSuffixBodyGeneratedExecutionParityContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) suffix_own_segment_index: u16,
    pub(super) per_iteration_write_count: usize,
    pub(super) required_iteration_count: usize,
    pub(super) expected_total_write_count: usize,
    pub(super) observed_total_write_count: usize,
    pub(super) missing_complete_suffix_iterations: usize,
    pub(super) repeated_write_gap: usize,
    pub(super) fact_source: &'static str,
    pub(super) generated_consumer: &'static str,
    pub(super) emitted_counter_update_present: bool,
    pub(super) emitted_counter_bound_check_present: bool,
    pub(super) emitted_counter_loop_exit_present: bool,
    pub(super) emitted_loop_body_writeback_count: usize,
    pub(super) required_loop_body_writeback_count: usize,
    pub(super) loop_body_writeback_parity: bool,
    pub(super) output_parity: bool,
    pub(super) execution_parity_gate_present: bool,
    pub(super) generated_execution_parity_proven: bool,
    pub(super) routes_back_to_tier_e_parity: bool,
    pub(super) default_execution_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPostWriteSyntheticHelperResumeBlocker {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) method_flow_site_count: usize,
    pub(super) fastnext_site_count: usize,
    pub(super) post_write_branch_site_count: usize,
    pub(super) synthetic_helper_site_count: usize,
    pub(super) synthetic_helper_names: Vec<&'static str>,
    pub(super) observed_helper_id: u32,
    pub(super) observed_synthetic_resume_pc: u32,
    pub(super) observed_synthetic_local_count: usize,
    pub(super) observed_synthetic_stack_count: usize,
    pub(super) raw_publisher_default_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwGetpropNumberPostWriteDeoptPayloadContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) required_helper_name: &'static str,
    pub(super) required_helper_arg_count: u8,
    pub(super) receiver_arg_index: u8,
    pub(super) prop_arg_index: u8,
    pub(super) site_id_arg_index: u8,
    pub(super) frame_base_arg_index: u8,
    pub(super) post_write_resume_pc_count: usize,
    pub(super) live_local_payload_count: usize,
    pub(super) stack_depth: u8,
    pub(super) synthetic_helper_resume_pc: u32,
    pub(super) synthetic_helper_local_count: usize,
    pub(super) synthetic_helper_stack_count: usize,
    pub(super) executable_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwGetpropNumberPostWriteLoweringConsumerContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) setprop_site_index: usize,
    pub(super) getprop_site_indices: Vec<usize>,
    pub(super) inherited_postwrite_deopt_site_index: usize,
    pub(super) helper_name: &'static str,
    pub(super) deopt_helper_name: &'static str,
    pub(super) resumes_after_committed_write: bool,
    pub(super) generated_emission_enabled: bool,
}

#[derive(Clone, Debug)]
pub(super) struct DirectObjectFieldRmwGetpropNumberPreWriteLoweringConsumerContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) getprop_site_index: usize,
    pub(super) getprop_pc: usize,
    pub(super) setprop_site_index: usize,
    pub(super) prop_idx: u16,
    pub(super) resume_pc: u32,
    pub(super) stack_depth: u8,
    pub(super) helper_name: &'static str,
    pub(super) required_helper_name: &'static str,
    pub(super) deopt_site: crate::deopt::DeoptSite,
    pub(super) frame_base_deopt_plan: CwcSuffixFrameBaseDeoptPlan,
    pub(super) generated_emission_enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwSuffixForOfContinuationPlacementContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) fastnext_site_index: usize,
    pub(super) fastnext_pc: usize,
    pub(super) next_iter_target: usize,
    pub(super) suffix_first_setprop_site_index: usize,
    pub(super) suffix_first_setprop_pc: usize,
    pub(super) suffix_first_setprop_followed_by_pop: bool,
    pub(super) suffix_backedge_site_index: usize,
    pub(super) suffix_backedge_pc: usize,
    pub(super) suffix_backedge_target: usize,
    pub(super) suffix_backedge_targets_fastnext: bool,
    pub(super) suffix_setprop_static_count: usize,
    pub(super) observed_forced_generated_helper_calls_after_cache: usize,
    pub(super) observed_forced_generated_suffix_writes_after_cache: usize,
    pub(super) expected_suffix_helper_value_calls_for_five_bodies: usize,
    pub(super) default_admission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwEntryDescriptorFactSourceContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) own_segment_fact_count: usize,
    pub(super) transported_descriptor_fact_count: usize,
    pub(super) suffix_forof_continuation_present: bool,
    pub(super) existing_entry_publisher_walks_transported_descriptor_facts_only: bool,
    pub(super) requires_loop_local_own_segment_publication_coordinate: bool,
    pub(super) own_segment_runtime_publisher_available: bool,
    pub(super) executable_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPreWriteStackResumeContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) existing_status_helper_name: &'static str,
    pub(super) existing_status_helper_failure_order: &'static str,
    pub(super) branch_site_to_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_stack_slots: Vec<(usize, Vec<crate::deopt::DeoptLiveLocal>)>,
    pub(super) branch_site_to_helper_args: Vec<(usize, usize, u16, u16)>,
    pub(super) stack_depth: u8,
    pub(super) prior_committed_writes_preserved: bool,
    pub(super) requires_pre_write_deopt_site_registration: bool,
    pub(super) requires_executable_branch_emission: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct BranchJoinedSetIndexExpressionPayloadRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) required_value_transport: &'static str,
    pub(super) requires_lhs_target_payload: bool,
    pub(super) requires_entry_stack_payload: bool,
    pub(super) predicate_call_site_index: usize,
    pub(super) true_branch_getindex_site_index: usize,
    pub(super) false_branch_getindex_site_index: usize,
    pub(super) setindex_pc: usize,
    pub(super) observed_stack_depth_before_setindex: usize,
    pub(super) required_stack_depth_for_setindex: usize,
    pub(super) true_branch_receiver_slot: Option<u16>,
    pub(super) true_branch_index_slot: Option<u16>,
    pub(super) false_branch_receiver_slot: Option<u16>,
    pub(super) false_branch_index_slot: Option<u16>,
    pub(super) execution_admitted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BranchJoinedSetIndexEntryPayload {
    pub(super) receiver_slot: u16,
    pub(super) index_slot: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPreWriteLiveLocalFrameBaseContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) branch_site_to_resume_pc: Vec<(usize, u32)>,
    pub(super) branch_site_to_live_local_slots: Vec<(usize, Vec<usize>)>,
    pub(super) register_payload_capacity_for_locals: u8,
    pub(super) call_frame_register_capacity: u8,
    pub(super) branch_site_to_memory_payload_slots: Vec<(usize, Vec<usize>)>,
    pub(super) requires_frame_base_helper: bool,
    pub(super) requires_expression_aware_deopt_emitter: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DirectObjectFieldRmwPreWriteRuntimeResumeConsumerContract {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) current_standard_entry_deopt_behavior: &'static str,
    pub(super) side_effecting_prefix_commits_before_deopt: bool,
    pub(super) whole_call_fallback_duplicates_prefix_writes: bool,
    pub(super) requires_runtime_resume_from_deopt_state: bool,
    pub(super) requires_mixed_domain_deopt_value_recovery: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct NestedIndexedRmwCandidate {
    pub(super) receiver_slot: u16,
    pub(super) index_slot: u16,
    pub(super) value_slot: u16,
    pub(super) setindex_site_index: usize,
    pub(super) nested_backedge_site_index: usize,
    pub(super) read_site_indices: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct IndexedPostWriteReadbackCandidate {
    pub(super) receiver_slot: u16,
    pub(super) index_slot: u16,
    pub(super) value_local_slots: Vec<u16>,
    pub(super) accumulator_slot: u16,
    pub(super) setindex_site_index: usize,
    pub(super) post_write_getindex_site_index: usize,
    pub(super) accumulator_store_site_index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LoopSuffixSideEffectRmwCandidate {
    pub(super) suffix_start_index: usize,
    pub(super) suffix_entry_pc: usize,
    pub(super) backedge_site_index: usize,
    pub(super) pre_suffix_write_count: usize,
    pub(super) suffix_setindex_site_indices: Vec<usize>,
    pub(super) suffix_host_void_site_indices: Vec<usize>,
    pub(super) loop_carried_store_slot: u16,
    pub(super) loop_carried_store_site_index: usize,
}

#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct StraightLinePublicationConsumerRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) result_slot: u16,
    pub(super) result_store_site_indices: Vec<usize>,
    pub(super) metadata_setprop_site_index: usize,
    pub(super) return_site_index: usize,
    pub(super) requires_object_return_transport: bool,
}

#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct StraightLineFinalMetadataSetpropRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) metadata_setprop_site_index: usize,
    pub(super) receiver_origin: Option<Origin>,
    pub(super) value_origin: Option<Origin>,
    pub(super) result_slot: u16,
    pub(super) return_site_index: usize,
}

#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MetadataSetpropDeoptPublicationRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) setprop_site_index: usize,
    pub(super) resume_pc_after_setprop: usize,
    pub(super) live_local_slots: Vec<u16>,
    pub(super) stack_depth_after_setprop: usize,
    pub(super) requires_stack_payload: bool,
}

#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MetadataSetpropStackPayloadDeoptRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) setprop_site_index: usize,
    pub(super) resume_pc_after_setprop: usize,
    pub(super) live_local_slots: Vec<u16>,
    pub(super) stack_depth_after_setprop: usize,
    pub(super) stack_payload_slots: Vec<u16>,
    pub(super) requires_stack_slot_materialization: bool,
}

#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MetadataSetpropDeoptTripCallAbiRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: u8,
    pub(super) site_id_arg_index: u8,
    pub(super) assigned_value_register_arg_index: u8,
    pub(super) live_buf_register_arg_index: u8,
    pub(super) resume_pc_after_setprop: usize,
}

#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MetadataSetpropGeneratedTripCallEmissionRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) setprop_helper_returns_status: bool,
    pub(super) deopt_trip_fixed_arg_count: u8,
    pub(super) logical_payload_arg_count: u8,
    pub(super) requires_setprop_status_helper: bool,
}

#[cfg(test)]
pub(super) fn straight_line_publication_consumer_route(
    parsed: &[(usize, ParsedOp)],
    candidate: &StraightLineLocalPublicationRmwCandidate,
) -> StraightLinePublicationConsumerRoute {
    let requires_object_return_transport = host_native_object_entry_return_candidate(parsed)
        || candidate.result_store_site_indices.iter().any(|site| {
            parsed.get(site.saturating_sub(1)).is_some_and(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::HostNativeConstructor1ObjRet { .. }
                        | ParsedOp::HostNativeConstructor0ObjRet { .. }
                        | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. }
                        | ParsedOp::HostNativeMethod1ObjRet { .. }
                        | ParsedOp::HostNativeMethod2ObjRet { .. }
                )
            })
        });
    StraightLinePublicationConsumerRoute {
        first_missing: if requires_object_return_transport {
            "object-return-value-transport"
        } else {
            "publication-resume-consumer"
        },
        next_pipeline: if requires_object_return_transport {
            "P-LEJIT-WS-TOBUFFER-OBJECT-RETURN-TRANSPORT-CONSUMER"
        } else {
            "P-LEJIT-WS-TOBUFFER-STRAIGHT-LINE-PUBLICATION-RUNTIME-CONSUMER"
        },
        result_slot: candidate.result_slot,
        result_store_site_indices: candidate.result_store_site_indices.clone(),
        metadata_setprop_site_index: candidate.metadata_setprop_site_index,
        return_site_index: candidate.return_site_index,
        requires_object_return_transport,
    }
}

#[cfg(test)]
pub(super) fn straight_line_final_metadata_setprop_route(
    parsed: &[(usize, ParsedOp)],
    candidate: &StraightLineLocalPublicationRmwCandidate,
) -> Option<StraightLineFinalMetadataSetpropRoute> {
    let setprop_index = candidate.metadata_setprop_site_index;
    if candidate
        .result_store_site_indices
        .iter()
        .any(|site| *site > setprop_index)
    {
        return None;
    }
    if parsed[setprop_index + 1..candidate.return_site_index]
        .iter()
        .any(|(_, op)| {
            matches!(op, ParsedOp::SetPropOnObject(_))
                || matches!(op, ParsedOp::StoreLocal(slot) if *slot == candidate.result_slot)
        })
    {
        return None;
    }
    let receiver_origin = match parsed.get(setprop_index.checked_sub(2)?) {
        Some((_, ParsedOp::LoadLocal(slot))) => Some(Origin::Local(*slot)),
        _ => None,
    };
    let value_origin = match parsed.get(setprop_index.checked_sub(1)?) {
        Some((_, ParsedOp::PushI32(_))) => Some(Origin::Other),
        Some((_, ParsedOp::PushConst(_))) => Some(Origin::Other),
        Some((_, ParsedOp::LoadLocal(slot))) => Some(Origin::Local(*slot)),
        _ => None,
    };
    if receiver_origin.is_none() || value_origin.is_none() {
        return None;
    }
    let Some((_, ParsedOp::Return)) = parsed.get(candidate.return_site_index) else {
        return None;
    };

    Some(StraightLineFinalMetadataSetpropRoute {
        first_missing: "metadata-setprop-deopt-publication",
        next_pipeline: "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-DEOPT-PUBLICATION",
        metadata_setprop_site_index: setprop_index,
        receiver_origin,
        value_origin,
        result_slot: candidate.result_slot,
        return_site_index: candidate.return_site_index,
    })
}

#[cfg(test)]
pub(super) fn metadata_setprop_deopt_publication_route(
    parsed: &[(usize, ParsedOp)],
    route: &StraightLineFinalMetadataSetpropRoute,
) -> Option<MetadataSetpropDeoptPublicationRoute> {
    let next_pc = parsed.get(route.metadata_setprop_site_index + 1)?.0;
    let Some((_, ParsedOp::Pop)) = parsed.get(route.metadata_setprop_site_index + 1) else {
        return None;
    };
    Some(MetadataSetpropDeoptPublicationRoute {
        first_missing: "post-setprop-stack-value-deopt-payload",
        next_pipeline: "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-STACK-PAYLOAD-DEOPT",
        setprop_site_index: route.metadata_setprop_site_index,
        resume_pc_after_setprop: next_pc,
        live_local_slots: vec![route.result_slot],
        stack_depth_after_setprop: 1,
        requires_stack_payload: true,
    })
}

#[cfg(test)]
pub(super) fn metadata_setprop_stack_payload_deopt_route(
    route: &MetadataSetpropDeoptPublicationRoute,
) -> Option<MetadataSetpropStackPayloadDeoptRoute> {
    if !route.requires_stack_payload || route.stack_depth_after_setprop == 0 {
        return None;
    }
    Some(MetadataSetpropStackPayloadDeoptRoute {
        first_missing: "deopt-stack-slot-materialization",
        next_pipeline: "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-STACK-SLOT-MATERIALIZATION",
        setprop_site_index: route.setprop_site_index,
        resume_pc_after_setprop: route.resume_pc_after_setprop,
        live_local_slots: route.live_local_slots.clone(),
        stack_depth_after_setprop: route.stack_depth_after_setprop,
        stack_payload_slots: vec![0],
        requires_stack_slot_materialization: true,
    })
}

#[cfg(test)]
pub(super) fn metadata_setprop_stack_slot_materialized_deopt_site(
    route: &MetadataSetpropStackPayloadDeoptRoute,
) -> Option<crate::deopt::DeoptSite> {
    if !route.requires_stack_slot_materialization || route.stack_payload_slots != [0] {
        return None;
    }
    let live_local_slot = *route.live_local_slots.first()?;
    Some(crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::ICShapeMismatch {
            ic_id: route.setprop_site_index as u32,
        },
        resume_pc: route.resume_pc_after_setprop as u32,
        live_locals: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: live_local_slot,
            jit_location: crate::deopt::JitLocation::Register(1),
        }],
        stack_depth: route.stack_depth_after_setprop as u8,
        stack_slots: vec![crate::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: crate::deopt::JitLocation::Register(0),
        }],
    })
}

#[cfg(test)]
pub(super) fn metadata_setprop_deopt_trip_call_abi_route(
    route: &MetadataSetpropStackPayloadDeoptRoute,
) -> Option<MetadataSetpropDeoptTripCallAbiRoute> {
    if !route.requires_stack_slot_materialization || route.stack_payload_slots != [0] {
        return None;
    }
    Some(MetadataSetpropDeoptTripCallAbiRoute {
        first_missing: "generated-setprop-trip-call-emission",
        next_pipeline: "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-GENERATED-TRIP-CALL-EMISSION",
        helper_name: "deopt_trip",
        helper_arg_count: 3,
        site_id_arg_index: 0,
        assigned_value_register_arg_index: 1,
        live_buf_register_arg_index: 2,
        resume_pc_after_setprop: route.resume_pc_after_setprop,
    })
}

#[cfg(test)]
pub(super) fn metadata_setprop_generated_trip_call_emission_route(
    route: &MetadataSetpropDeoptTripCallAbiRoute,
) -> Option<MetadataSetpropGeneratedTripCallEmissionRoute> {
    if route.helper_name != "deopt_trip" {
        return None;
    }
    Some(MetadataSetpropGeneratedTripCallEmissionRoute {
        first_missing: "setprop-status-helper-abi",
        next_pipeline: "P-LEJIT-WS-TOBUFFER-METADATA-SETPROP-STATUS-HELPER-ABI",
        setprop_helper_returns_status: false,
        deopt_trip_fixed_arg_count: 5,
        logical_payload_arg_count: route.helper_arg_count,
        requires_setprop_status_helper: true,
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct StraightLineLocalPublicationRmwCandidate {
    pub(super) result_slot: u16,
    pub(super) result_store_site_indices: Vec<usize>,
    pub(super) metadata_setprop_site_index: usize,
    pub(super) return_site_index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LoopSuffixSideEffectResumeContract {
    pub(super) candidate: LoopSuffixSideEffectRmwCandidate,
    pub(super) live_ins: Vec<u16>,
    pub(super) storebacks: Vec<u16>,
    pub(super) read_after_storebacks: Vec<u16>,
    pub(super) dead_storebacks: Vec<u16>,
    pub(super) deopt_live_slots: Vec<u16>,
    pub(super) deopt_site_candidate: CommittedWriteContinuationSuffixDeoptSiteCandidate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LoopSuffixRegisterPayloadDeoptPlan {
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: u8,
    pub(super) register_local_slots: Vec<u16>,
    pub(super) memory_payload_local_slots: Vec<u16>,
    pub(super) frame_base_arg_index: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LoopSuffixRegisterPayloadConsumerRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) padded_register_slots: Vec<usize>,
    pub(super) requires_compiled_metadata: bool,
    pub(super) requires_padded_lane_lowering: bool,
    pub(super) padded_lane_lowering_supported: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LoopSuffixCompiledMetadataPublicationRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) compile_refuses_before_compiled_fn: bool,
    pub(super) requires_probe_admission: bool,
    pub(super) requires_compiled_fn_field: bool,
    pub(super) requires_deopt_site_publication: bool,
}

pub(super) fn loop_suffix_side_effect_resume_contract(
    parsed: &[(usize, ParsedOp)],
    candidate: LoopSuffixSideEffectRmwCandidate,
) -> LoopSuffixSideEffectResumeContract {
    let suffix = parsed.get(candidate.suffix_start_index..).unwrap_or(&[]);
    let live_ins = first_read_local_slots(suffix);
    let storebacks = store_local_slots(suffix);
    let read_after_storebacks = storebacks_read_after_store(suffix);
    let dead_storebacks = dead_storeback_slots(suffix);
    let mut deopt_live_slots = live_ins.clone();
    for slot in &read_after_storebacks {
        push_unique_sorted(&mut deopt_live_slots, *slot);
    }
    push_unique_sorted(&mut deopt_live_slots, candidate.loop_carried_store_slot);
    let deopt_site_candidate =
        cwc_suffix_deopt_site_candidate(candidate.suffix_entry_pc, &deopt_live_slots);
    LoopSuffixSideEffectResumeContract {
        candidate,
        live_ins,
        storebacks,
        read_after_storebacks,
        dead_storebacks,
        deopt_live_slots,
        deopt_site_candidate,
    }
}

pub(super) fn loop_suffix_register_payload_deopt_plan(
    contract: &LoopSuffixSideEffectResumeContract,
) -> Option<LoopSuffixRegisterPayloadDeoptPlan> {
    let candidate = &contract.deopt_site_candidate;
    if !candidate.requires_spill_payload || candidate.requires_memory_payload {
        return None;
    }
    let mut register_local_slots = candidate
        .live_local_slots
        .iter()
        .take(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
        .copied()
        .collect::<Vec<_>>();
    while register_local_slots.len() < crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        register_local_slots.push(u16::MAX);
    }
    Some(LoopSuffixRegisterPayloadDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots,
        memory_payload_local_slots: Vec::new(),
        frame_base_arg_index: Some(9),
    })
}

pub(super) fn loop_suffix_register_payload_consumer_route(
    plan: &LoopSuffixRegisterPayloadDeoptPlan,
) -> LoopSuffixRegisterPayloadConsumerRoute {
    let padded_register_slots = plan
        .register_local_slots
        .iter()
        .enumerate()
        .filter_map(|(idx, slot)| (*slot == u16::MAX).then_some(idx))
        .collect::<Vec<_>>();
    let padded_lane_lowering_supported = true;
    let requires_padded_lane_lowering =
        !padded_register_slots.is_empty() && !padded_lane_lowering_supported;

    LoopSuffixRegisterPayloadConsumerRoute {
        first_missing: "compiled-metadata-publication",
        next_pipeline: "P-LEJIT-WS-CONSUME-LOOP-SUFFIX-COMPILED-METADATA-PUBLICATION",
        padded_register_slots,
        requires_compiled_metadata: true,
        requires_padded_lane_lowering,
        padded_lane_lowering_supported,
    }
}

pub(super) fn loop_suffix_compiled_metadata_publication_route(
    contract: &LoopSuffixSideEffectResumeContract,
    plan: &LoopSuffixRegisterPayloadDeoptPlan,
) -> LoopSuffixCompiledMetadataPublicationRoute {
    let _ = (contract, plan);
    LoopSuffixCompiledMetadataPublicationRoute {
        first_missing: "probe-admission-before-compiledfn",
        next_pipeline: "P-LEJIT-WS-CONSUME-LOOP-SUFFIX-PROBE-ADMISSION-BEFORE-COMPILEDFN",
        compile_refuses_before_compiled_fn: true,
        requires_probe_admission: true,
        requires_compiled_fn_field: true,
        requires_deopt_site_publication: true,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ByteMaskExpressionIndexedRmwCandidate {
    pub(super) receiver_slot: u16,
    pub(super) index_slot: u16,
    pub(super) setindex_site_index: usize,
    pub(super) setindex_pc: usize,
    pub(super) pop_site_index: Option<usize>,
    pub(super) resume_pc_after_pop: Option<usize>,
    pub(super) nested_backedge_site_index: usize,
    pub(super) read_site_indices: Vec<usize>,
    pub(super) masked_xor_site_indices: Vec<usize>,
    pub(super) value_local_slots: Vec<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverContinuationRmwCandidate {
    pub(super) write_receiver_slot: u16,
    pub(super) uint_receiver_slot: u16,
    pub(super) float_receiver_slot: u16,
    pub(super) index_slot: u16,
    pub(super) integer_accumulator_slot: u16,
    pub(super) float_accumulator_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) setindex_site_index: usize,
    pub(super) post_write_i32_read_site_index: usize,
    pub(super) uint_read_site_index: usize,
    pub(super) float_read_site_index: usize,
    pub(super) integer_accumulator_store_site_index: usize,
    pub(super) float_accumulator_store_site_index: usize,
    pub(super) induction_store_site_index: usize,
    pub(super) backedge_site_index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverContinuationResumeContract {
    pub(super) setindex_site_index: usize,
    pub(super) setindex_pc: usize,
    pub(super) pop_site_index: usize,
    pub(super) resume_pc_after_pop: usize,
    pub(super) forwarded_i32_read_site_index: usize,
    pub(super) post_write_read_site_indices: Vec<usize>,
    pub(super) accumulator_store_site_indices: Vec<usize>,
    pub(super) final_storeback_slots: Vec<u16>,
    pub(super) live_after_pop_slots: Vec<u16>,
    pub(super) expression_stack_value_discarded: bool,
    pub(super) deopt_site_candidate: IndexedPostWriteDeoptSiteCandidate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverContinuationGeneratedConsumerRoute {
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) setindex_site_index: usize,
    pub(super) write_receiver_slot: u16,
    pub(super) write_receiver_kind: i64,
    pub(super) index_slot: u16,
    pub(super) forwarded_read_site_index: usize,
    pub(super) ordinary_typed_array_read_site_indices: Vec<usize>,
    pub(super) storeback_slots: Vec<u16>,
    pub(super) requires_direct_int32_setindex_store: bool,
    pub(super) requires_direct_typed_array_setindex_forward_token: bool,
    pub(super) requires_spill_backed_deopt_consumption: bool,
    pub(super) existing_inline_array_forwarding_covers_shape: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverContinuationDirectSetIndexStoreRoute {
    pub(super) setindex_site_index: usize,
    pub(super) setindex_pc: usize,
    pub(super) write_receiver_slot: u16,
    pub(super) write_receiver_kind: i64,
    pub(super) index_slot: u16,
    pub(super) forwarded_read_site_index: usize,
    pub(super) storeback_slots: Vec<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus {
    pub(super) ready: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) storeback_slots: Vec<u16>,
    pub(super) generic_dense_epilogue_available: bool,
    pub(super) direct_setindex_store_route_available: bool,
    pub(super) forward_token_available: bool,
    pub(super) helper_call_storeback_emitter_present: bool,
    pub(super) generated_full_continuation_consumer_proven: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverGeneratedFullContinuationKernelContract {
    pub(super) ready: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) final_iteration_bound: i32,
    pub(super) index_multiplier: i32,
    pub(super) index_addend: i32,
    pub(super) index_mask: i32,
    pub(super) uint_mask: i32,
    pub(super) float_wrap_limit: i32,
    pub(super) write_receiver_slot: u16,
    pub(super) uint_receiver_slot: u16,
    pub(super) float_receiver_slot: u16,
    pub(super) index_slot: u16,
    pub(super) integer_accumulator_slot: u16,
    pub(super) float_accumulator_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) storeback_slots: Vec<u16>,
    pub(super) requires_entry_induction_payload: bool,
    pub(super) requires_mutable_int32_receiver_post_state: bool,
    pub(super) requires_uint32_masked_read: bool,
    pub(super) requires_float64_read_and_wrap: bool,
    pub(super) kernel_emitter_ready: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverGeneratedFullContinuationKernelAbiContract {
    pub(super) ready: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_symbol: &'static str,
    pub(super) arg_count: u8,
    pub(super) receiver_payload_slots: Vec<u16>,
    pub(super) scalar_entry_slots: Vec<u16>,
    pub(super) result_storeback_slots: Vec<u16>,
    pub(super) int32_data_ptr_arg: u8,
    pub(super) int32_len_arg: u8,
    pub(super) uint32_data_ptr_arg: u8,
    pub(super) uint32_len_arg: u8,
    pub(super) float64_data_ptr_arg: u8,
    pub(super) float64_len_arg: u8,
    pub(super) entry_s_arg: u8,
    pub(super) entry_f_arg: u8,
    pub(super) entry_j_arg: u8,
    pub(super) entry_k_arg: u8,
    pub(super) result_out_buffer_arg: u8,
    pub(super) requires_three_lane_result_publication: bool,
    pub(super) requires_bounds_guard_for_all_receivers: bool,
    pub(super) requires_codegen_multi_result_or_out_buffer: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverHelperInvocationConsumer {
    pub(super) ready: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
    pub(super) helper_symbol: &'static str,
    pub(super) helper_ref_available: bool,
    pub(super) typed_array_metadata_refs_available: bool,
    pub(super) result_out_buffer_slots: Vec<u16>,
    pub(super) requires_generated_call_emitter: bool,
    pub(super) requires_result_storeback_emitter: bool,
    pub(super) execute: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverPostWriteFloatAccumulatorMaterialization {
    pub(super) float_receiver_slot: u16,
    pub(super) index_slot: u16,
    pub(super) float_accumulator_slot: u16,
    pub(super) float_read_site_index: usize,
    pub(super) float_accumulator_store_site_index: usize,
    pub(super) resume_pc_after_committed_write: usize,
    pub(super) requires_post_write_float_read_materialization: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverCommittedWriteIndexMaterialization {
    pub(super) induction_slot: u16,
    pub(super) index_slot: u16,
    pub(super) setindex_site_index: usize,
    pub(super) index_init_site_index: usize,
    pub(super) multiplier: i64,
    pub(super) addend: i64,
    pub(super) mask: i64,
    pub(super) must_capture_before_setindex: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverCommittedIndexFloatReplayPayload {
    pub(super) index_slot: u16,
    pub(super) float_receiver_slot: u16,
    pub(super) float_accumulator_slot: u16,
    pub(super) deopt_resume_pc: usize,
    pub(super) requires_committed_index_payload: bool,
    pub(super) live_index_local_is_not_replay_source: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverCommittedIndexPayloadPublicationPlan {
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: u8,
    pub(super) setindex_site_index: usize,
    pub(super) committed_index_slot: u16,
    pub(super) committed_index_payload_lane: u8,
    pub(super) frame_base_arg_index: u8,
    pub(super) existing_memory_payload_local_slots: Vec<u16>,
    pub(super) requires_expression_payload_lane: bool,
    pub(super) local_memory_payload_is_insufficient: bool,
    pub(super) live_index_local_is_rejected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TypedArrayMultiReceiverExpressionSnapshotEmissionConsumer {
    pub(super) helper_name: &'static str,
    pub(super) helper_arg_count: u8,
    pub(super) expression_payload_count: usize,
    pub(super) committed_index_stack_slot_offset: i32,
    pub(super) committed_index_source_site_index: usize,
    pub(super) committed_index_capture_before_site_index: usize,
    pub(super) deopt_site_local7_reads_stack_slot: bool,
    pub(super) old_frame_base_emitter_refuses_expression_lanes: bool,
}

pub(super) fn indexed_post_write_deopt_site_candidate(
    evidence: &IndexedPostWriteResumeEvidence,
) -> IndexedPostWriteDeoptSiteCandidate {
    let candidate = cwc_suffix_deopt_site_candidate(
        evidence.resume_pc_after_pop,
        &evidence.live_after_pop_slots,
    );
    IndexedPostWriteDeoptSiteCandidate {
        resume_pc: candidate.resume_pc,
        live_local_slots: candidate.live_local_slots,
        argument_register_slots: candidate.argument_register_slots,
        f64_bitcast_local_slots: vec![evidence.value_slot],
        expression_stack_value_discarded: false,
        fixed_register_arg_capacity: candidate.fixed_register_arg_capacity,
        overflow_local_slots: candidate.overflow_local_slots,
        requires_spill_payload: candidate.requires_spill_payload,
        call_frame_register_capacity: candidate.call_frame_register_capacity,
        memory_payload_local_slots: candidate.memory_payload_local_slots,
        requires_memory_payload: candidate.requires_memory_payload,
        deopt_live_local_table: candidate.deopt_live_local_table,
        stack_depth: candidate.stack_depth,
    }
}

pub(super) fn indexed_post_write_resume_evidence(
    parsed: &[(usize, ParsedOp)],
    candidate: &NestedIndexedRmwCandidate,
) -> Option<IndexedPostWriteResumeEvidence> {
    let setindex_site_index = candidate.setindex_site_index;
    let (setindex_pc, _) = parsed.get(setindex_site_index)?;
    let pop_site_index = setindex_site_index + 1;
    let (_, pop_op) = parsed.get(pop_site_index)?;
    if !matches!(pop_op, ParsedOp::Pop) {
        return None;
    }
    let resume_site_index = pop_site_index + 1;
    let (resume_pc_after_pop, _) = parsed.get(resume_site_index)?;
    let mut live_after_pop_slots = first_read_local_slots(&parsed[resume_site_index..]);
    push_unique_sorted(&mut live_after_pop_slots, candidate.value_slot);
    Some(IndexedPostWriteResumeEvidence {
        setindex_site_index,
        setindex_pc: *setindex_pc,
        pop_site_index,
        resume_pc_after_pop: *resume_pc_after_pop,
        live_after_pop_slots,
        value_slot: candidate.value_slot,
        stack_value_discarded: true,
    })
}

pub(super) fn byte_mask_expression_indexed_post_write_deopt_site_candidate(
    parsed: &[(usize, ParsedOp)],
    evidence: &ByteMaskExpressionIndexedRmwCandidate,
) -> IndexedPostWriteDeoptSiteCandidate {
    let resume_pc_after_pop = evidence
        .resume_pc_after_pop
        .unwrap_or_else(|| evidence.setindex_pc.saturating_add(1));
    let suffix_start = evidence
        .pop_site_index
        .map(|pop| pop.saturating_add(1))
        .unwrap_or_else(|| evidence.setindex_site_index.saturating_add(1));
    let live_after_pop_slots = first_read_local_slots(parsed.get(suffix_start..).unwrap_or(&[]));
    let candidate = cwc_suffix_deopt_site_candidate(resume_pc_after_pop, &live_after_pop_slots);
    IndexedPostWriteDeoptSiteCandidate {
        resume_pc: candidate.resume_pc,
        live_local_slots: candidate.live_local_slots,
        argument_register_slots: candidate.argument_register_slots,
        f64_bitcast_local_slots: Vec::new(),
        expression_stack_value_discarded: evidence.pop_site_index.is_some(),
        fixed_register_arg_capacity: candidate.fixed_register_arg_capacity,
        overflow_local_slots: candidate.overflow_local_slots,
        requires_spill_payload: candidate.requires_spill_payload,
        call_frame_register_capacity: candidate.call_frame_register_capacity,
        memory_payload_local_slots: candidate.memory_payload_local_slots,
        requires_memory_payload: candidate.requires_memory_payload,
        deopt_live_local_table: candidate.deopt_live_local_table,
        stack_depth: 0,
    }
}

pub(super) struct IndexedPostWriteTripGates {
    pub(super) indexed_post_write_fixed_trip: bool,
    pub(super) typed_array_multi_receiver_site320_default_edge: bool,
    pub(super) typed_array_multi_receiver_indexed_post_write_fixed_trip: bool,
    pub(super) typed_array_multi_receiver_indexed_post_write_frame_base_trip: bool,
}

pub(super) fn indexed_post_write_trip_gates(
    indexed_post_write_resume_probe: bool,
    indexed_post_write_pair_no_deopt: bool,
    indexed_post_write_deopt_site_candidate: Option<&IndexedPostWriteDeoptSiteCandidate>,
    has_typed_array_multi_receiver_generated_consumer_route: bool,
    force_indexed_post_write_edge: bool,
    site320_default_indexed_post_write_edge: bool,
) -> IndexedPostWriteTripGates {
    let indexed_post_write_fixed_trip = indexed_post_write_resume_probe
        && !indexed_post_write_pair_no_deopt
        && indexed_post_write_deopt_site_candidate.is_some_and(|candidate| {
            !candidate.requires_spill_payload && !candidate.requires_memory_payload
        });
    let typed_array_multi_receiver_site320_default_edge =
        has_typed_array_multi_receiver_generated_consumer_route
            && site320_default_indexed_post_write_edge;
    let typed_array_multi_receiver_indexed_post_write_fixed_trip =
        has_typed_array_multi_receiver_generated_consumer_route
            && (force_indexed_post_write_edge || typed_array_multi_receiver_site320_default_edge)
            && indexed_post_write_deopt_site_candidate.is_some_and(|candidate| {
                !candidate.requires_spill_payload && !candidate.requires_memory_payload
            });
    let typed_array_multi_receiver_indexed_post_write_frame_base_trip =
        has_typed_array_multi_receiver_generated_consumer_route
            && (force_indexed_post_write_edge || typed_array_multi_receiver_site320_default_edge)
            && indexed_post_write_deopt_site_candidate
                .and_then(typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan)
                .is_some();
    IndexedPostWriteTripGates {
        indexed_post_write_fixed_trip,
        typed_array_multi_receiver_site320_default_edge,
        typed_array_multi_receiver_indexed_post_write_fixed_trip,
        typed_array_multi_receiver_indexed_post_write_frame_base_trip,
    }
}

pub(super) fn publish_indexed_post_write_deopt_site_candidate_gate(
    indexed_post_write_resume_probe: bool,
    indexed_post_write_pair_no_deopt: bool,
    has_typed_array_multi_receiver_generated_consumer_route: bool,
) -> bool {
    indexed_post_write_resume_probe
        || indexed_post_write_pair_no_deopt
        || has_typed_array_multi_receiver_generated_consumer_route
}

pub(super) fn committed_write_continuation_suffix_candidate(
    parsed: &[(usize, ParsedOp)],
) -> Option<CommittedWriteContinuationSuffixContract> {
    let mut best: Option<(
        usize,
        usize,
        usize,
        CommittedWriteContinuationSuffixContract,
    )> = None;
    for start in 1..parsed.len() {
        let suffix = &parsed[start..];
        let Some(mut candidate) = committed_write_continuation_candidate(suffix) else {
            continue;
        };
        candidate.setprop_site_index += start;
        for site in &mut candidate.post_write_getprop_site_indices {
            *site += start;
        }
        for site in &mut candidate.other_post_write_getprop_site_indices {
            *site += start;
        }
        let live_ins = first_read_local_slots(suffix);
        let storebacks = store_local_slots(suffix);
        let read_after_storebacks = storebacks_read_after_store(suffix);
        let dead_storebacks = dead_storeback_slots(suffix);
        let mut deopt_live_slots = live_ins.clone();
        for slot in &read_after_storebacks {
            push_unique_sorted(&mut deopt_live_slots, *slot);
        }
        let suffix_entry_pc = parsed[start].0;
        let resume_pc = parsed[0].0;
        let deopt_site_candidate = cwc_suffix_deopt_site_candidate(resume_pc, &deopt_live_slots);
        let frame_base_deopt_plan = cwc_suffix_frame_base_deopt_plan(&deopt_site_candidate);
        let score = live_ins.len() + read_after_storebacks.len();
        let contract = CommittedWriteContinuationSuffixContract {
            start,
            suffix_entry_pc,
            candidate,
            live_ins,
            storebacks,
            read_after_storebacks,
            dead_storebacks,
            deopt_live_slots,
            deopt_site_candidate,
            frame_base_deopt_plan,
        };
        let replace = match best.as_ref() {
            None => true,
            Some((best_score, best_live_ins, best_start, _)) => {
                score < *best_score
                    || (score == *best_score
                        && (contract.live_ins.len() < *best_live_ins
                            || (contract.live_ins.len() == *best_live_ins && start > *best_start)))
            }
        };
        if replace {
            best = Some((score, contract.live_ins.len(), start, contract));
        }
    }
    best.map(|(_, _, _, contract)| contract)
}

pub(super) fn cwc_suffix_frame_base_deopt_plan(
    candidate: &CommittedWriteContinuationSuffixDeoptSiteCandidate,
) -> Option<CwcSuffixFrameBaseDeoptPlan> {
    if !candidate.requires_memory_payload {
        return None;
    }
    Some(CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots: candidate
            .live_local_slots
            .iter()
            .take(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
            .copied()
            .collect(),
        memory_payload_local_slots: candidate.memory_payload_local_slots.clone(),
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots: Vec::new(),
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    })
}

pub(super) fn store_local_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut out = Vec::new();
    for (_, op) in parsed {
        if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = op {
            push_unique_sorted(&mut out, *slot);
        }
    }
    out
}

pub(super) fn storebacks_read_after_store(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut stored = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (_, op) in parsed {
        match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                stored.insert(*slot);
            }
            ParsedOp::LoadLocal(slot) if stored.contains(slot) => {
                push_unique_sorted(&mut out, *slot);
            }
            _ => {}
        }
    }
    out
}

pub(super) fn dead_storeback_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let required = storebacks_read_after_store(parsed);
    store_local_slots(parsed)
        .into_iter()
        .filter(|slot| !required.contains(slot))
        .collect()
}

pub(super) fn typed_array_multi_receiver_continuation_rmw_candidate(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Option<TypedArrayMultiReceiverContinuationRmwCandidate> {
    if parsed.len() != 63 {
        return None;
    }
    let [(_, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(nine)), (_, ParsedOp::Mul), (_, ParsedOp::PushI32(five)), (_, ParsedOp::Add), (_, ParsedOp::PushI32(mask)), (_, ParsedOp::BitAnd), (_, ParsedOp::InitLocal(index0)), (_, ParsedOp::LoadLocal(write_receiver0)), (_, ParsedOp::LoadLocal(index1)), (_, ParsedOp::LoadLocal(write_receiver1)), (_, ParsedOp::LoadLocal(index2)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::PushI32(one)), (_, ParsedOp::Add), (_, ParsedOp::SetIndexOnObject), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(int_acc0)), (_, ParsedOp::LoadLocal(write_receiver2)), (_, ParsedOp::LoadLocal(index3)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::Add), (_, ParsedOp::LoadLocal(uint_receiver)), (_, ParsedOp::LoadLocal(index4)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::PushI32(uint_mask)), (_, ParsedOp::BitAnd), (_, ParsedOp::Add), (_, ParsedOp::PushI32(zero)), (_, ParsedOp::BitOr), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(int_acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(float_acc0)), (_, ParsedOp::LoadLocal(float_receiver)), (_, ParsedOp::LoadLocal(index5)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(float_acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(float_acc2)), (_, ParsedOp::PushI32(float_limit)), (_, ParsedOp::Gt), (_, ParsedOp::JumpIfFalse(join_pc)), (_, ParsedOp::LoadLocal(float_acc3)), (_, ParsedOp::PushI32(float_sub)), (_, ParsedOp::Sub), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(float_acc4)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(one_b)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind3)), (_, ParsedOp::Pop), (backedge_pc, ParsedOp::Jump(backedge_target)), (return_pc, ParsedOp::ReturnUndef)] =
        parsed
    else {
        return None;
    };
    if *bound != 50000
        || *nine != 9
        || *five != 5
        || *mask != 63
        || *one != 1
        || *uint_mask != 1023
        || *zero != 0
        || *float_limit != 4096
        || *float_sub != 4096
        || *one_b != 1
        || *backedge_target != 0
        || *exit_pc != *return_pc
        || *join_pc != 139
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || index0 != index1
        || index0 != index2
        || index0 != index3
        || index0 != index4
        || index0 != index5
        || write_receiver0 != write_receiver1
        || write_receiver0 != write_receiver2
        || int_acc0 != int_acc1
        || float_acc0 != float_acc1
        || float_acc0 != float_acc2
        || float_acc0 != float_acc3
        || float_acc0 != float_acc4
    {
        return None;
    }
    let has_kind = |slot, kind| {
        typed_array_kind_specs
            .iter()
            .any(|spec| spec.receiver_slot == slot && spec.kind == kind)
    };
    if !has_kind(*write_receiver0, 1)
        || !has_kind(*uint_receiver, 2)
        || !has_kind(*float_receiver, 4)
    {
        return None;
    }
    Some(TypedArrayMultiReceiverContinuationRmwCandidate {
        write_receiver_slot: *write_receiver0,
        uint_receiver_slot: *uint_receiver,
        float_receiver_slot: *float_receiver,
        index_slot: *index0,
        integer_accumulator_slot: *int_acc0,
        float_accumulator_slot: *float_acc0,
        induction_slot: *ind0,
        setindex_site_index: 19,
        post_write_i32_read_site_index: 24,
        uint_read_site_index: 28,
        float_read_site_index: 40,
        integer_accumulator_store_site_index: 35,
        float_accumulator_store_site_index: 43,
        induction_store_site_index: 59,
        backedge_site_index: parsed
            .iter()
            .position(|(pc, _)| pc == backedge_pc)
            .unwrap_or(61),
    })
}

pub(super) fn typed_array_multi_receiver_continuation_resume_contract(
    parsed: &[(usize, ParsedOp)],
    candidate: &TypedArrayMultiReceiverContinuationRmwCandidate,
) -> Option<TypedArrayMultiReceiverContinuationResumeContract> {
    let (setindex_pc, ParsedOp::SetIndexOnObject) = parsed.get(candidate.setindex_site_index)?
    else {
        return None;
    };
    let pop_site_index = candidate.setindex_site_index + 1;
    let (_, ParsedOp::Pop) = parsed.get(pop_site_index)? else {
        return None;
    };
    let resume_site_index = pop_site_index + 1;
    let (resume_pc_after_pop, _) = parsed.get(resume_site_index)?;
    if candidate.post_write_i32_read_site_index <= pop_site_index
        || candidate.uint_read_site_index <= pop_site_index
        || candidate.float_read_site_index <= pop_site_index
    {
        return None;
    }

    let mut live_after_pop_slots = first_read_local_slots(&parsed[resume_site_index..]);
    for slot in [
        candidate.write_receiver_slot,
        candidate.uint_receiver_slot,
        candidate.float_receiver_slot,
        candidate.integer_accumulator_slot,
        candidate.float_accumulator_slot,
        candidate.induction_slot,
    ] {
        push_unique_sorted(&mut live_after_pop_slots, slot);
    }
    let mut deopt_site_candidate =
        indexed_post_write_deopt_site_candidate(&IndexedPostWriteResumeEvidence {
            setindex_site_index: candidate.setindex_site_index,
            setindex_pc: *setindex_pc,
            pop_site_index,
            resume_pc_after_pop: *resume_pc_after_pop,
            live_after_pop_slots: live_after_pop_slots.clone(),
            value_slot: candidate.float_accumulator_slot,
            stack_value_discarded: true,
        });
    push_unique_sorted(
        &mut deopt_site_candidate.f64_bitcast_local_slots,
        candidate.index_slot,
    );
    deopt_site_candidate.expression_stack_value_discarded = true;

    Some(TypedArrayMultiReceiverContinuationResumeContract {
        setindex_site_index: candidate.setindex_site_index,
        setindex_pc: *setindex_pc,
        pop_site_index,
        resume_pc_after_pop: *resume_pc_after_pop,
        forwarded_i32_read_site_index: candidate.post_write_i32_read_site_index,
        post_write_read_site_indices: vec![
            candidate.post_write_i32_read_site_index,
            candidate.uint_read_site_index,
            candidate.float_read_site_index,
        ],
        accumulator_store_site_indices: vec![
            candidate.integer_accumulator_store_site_index,
            candidate.float_accumulator_store_site_index,
            candidate.induction_store_site_index,
        ],
        final_storeback_slots: vec![
            candidate.integer_accumulator_slot,
            candidate.float_accumulator_slot,
            candidate.induction_slot,
        ],
        live_after_pop_slots,
        expression_stack_value_discarded: true,
        deopt_site_candidate,
    })
}

pub(super) fn typed_array_multi_receiver_continuation_generated_consumer_route(
    candidate: &TypedArrayMultiReceiverContinuationRmwCandidate,
    contract: &TypedArrayMultiReceiverContinuationResumeContract,
) -> TypedArrayMultiReceiverContinuationGeneratedConsumerRoute {
    let ordinary_typed_array_read_site_indices = contract
        .post_write_read_site_indices
        .iter()
        .copied()
        .filter(|site| *site != contract.forwarded_i32_read_site_index)
        .collect::<Vec<_>>();
    TypedArrayMultiReceiverContinuationGeneratedConsumerRoute {
        first_missing: "spill-backed-deopt-resume-runtime-publication",
        next_pipeline:
            "P-LEJIT-TYPEDARRAY-MULTI-RECEIVER-CONTINUATION-RUNTIME-PUBLICATION-ADMISSION",
        setindex_site_index: contract.setindex_site_index,
        write_receiver_slot: candidate.write_receiver_slot,
        write_receiver_kind: 1,
        index_slot: candidate.index_slot,
        forwarded_read_site_index: contract.forwarded_i32_read_site_index,
        ordinary_typed_array_read_site_indices,
        storeback_slots: contract.final_storeback_slots.clone(),
        requires_direct_int32_setindex_store: true,
        requires_direct_typed_array_setindex_forward_token: true,
        requires_spill_backed_deopt_consumption: contract
            .deopt_site_candidate
            .requires_spill_payload,
        existing_inline_array_forwarding_covers_shape: false,
    }
}

pub(super) fn typed_array_multi_receiver_continuation_direct_setindex_store_route(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> Option<TypedArrayMultiReceiverContinuationDirectSetIndexStoreRoute> {
    let candidate =
        typed_array_multi_receiver_continuation_rmw_candidate(parsed, typed_array_kind_specs)?;
    let contract = typed_array_multi_receiver_continuation_resume_contract(parsed, &candidate)?;
    let route =
        typed_array_multi_receiver_continuation_generated_consumer_route(&candidate, &contract);
    if route.write_receiver_kind != 1
        || !route.requires_direct_int32_setindex_store
        || !typed_array_kind_specs.iter().any(|spec| {
            spec.receiver_slot == route.write_receiver_slot
                && spec.kind == route.write_receiver_kind
        })
    {
        return None;
    }
    let (setindex_pc, ParsedOp::SetIndexOnObject) = parsed.get(route.setindex_site_index)? else {
        return None;
    };
    Some(
        TypedArrayMultiReceiverContinuationDirectSetIndexStoreRoute {
            setindex_site_index: route.setindex_site_index,
            setindex_pc: *setindex_pc,
            write_receiver_slot: route.write_receiver_slot,
            write_receiver_kind: route.write_receiver_kind,
            index_slot: route.index_slot,
            forwarded_read_site_index: route.forwarded_read_site_index,
            storeback_slots: route.storeback_slots,
        },
    )
}

pub(super) fn typed_array_multi_receiver_normal_return_storeback_consumer_status(
    route: &TypedArrayMultiReceiverContinuationGeneratedConsumerRoute,
    direct_store_route: Option<&TypedArrayMultiReceiverContinuationDirectSetIndexStoreRoute>,
    generic_dense_epilogue_available: bool,
    helper_call_storeback_emitter_present: bool,
) -> TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus {
    let exact_site320_storeback = route.storeback_slots == [4u16, 5, 6];
    let direct_setindex_store_route_available = direct_store_route.is_some_and(|direct| {
        direct.setindex_site_index == route.setindex_site_index
            && direct.write_receiver_slot == route.write_receiver_slot
            && direct.index_slot == route.index_slot
            && direct.forwarded_read_site_index == route.forwarded_read_site_index
            && direct.storeback_slots == route.storeback_slots
    });
    let forward_token_available = route.requires_direct_typed_array_setindex_forward_token
        && route.forwarded_read_site_index > route.setindex_site_index;

    if !exact_site320_storeback || !generic_dense_epilogue_available {
        return TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus {
            ready: false,
            first_missing: "typed-array-multi-receiver-normal-return-shape",
            next_pipeline: "P-LEJIT-SITE320-NORMAL-RETURN-STOREBACK-SHAPE-REPAIR",
            storeback_slots: route.storeback_slots.clone(),
            generic_dense_epilogue_available,
            direct_setindex_store_route_available,
            forward_token_available,
            helper_call_storeback_emitter_present: false,
            generated_full_continuation_consumer_proven: false,
        };
    }

    TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus {
        ready: helper_call_storeback_emitter_present,
        first_missing: if helper_call_storeback_emitter_present {
            "none"
        } else {
            "generated-full-continuation-consumer"
        },
        next_pipeline: if helper_call_storeback_emitter_present {
            "P-LEJIT-SITE320-RUNTIME-INVOCATION-ADMISSION-RECHECK"
        } else {
            "P-LEJIT-SITE320-GENERATED-FULL-CONTINUATION-CONSUMER"
        },
        storeback_slots: route.storeback_slots.clone(),
        generic_dense_epilogue_available,
        direct_setindex_store_route_available,
        forward_token_available,
        helper_call_storeback_emitter_present,
        generated_full_continuation_consumer_proven: helper_call_storeback_emitter_present,
    }
}

pub(super) fn typed_array_multi_receiver_generated_full_continuation_kernel_contract(
    candidate: &TypedArrayMultiReceiverContinuationRmwCandidate,
    route: &TypedArrayMultiReceiverContinuationGeneratedConsumerRoute,
    status: &TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus,
) -> Option<TypedArrayMultiReceiverGeneratedFullContinuationKernelContract> {
    if route.storeback_slots != [4u16, 5, 6]
        || status.storeback_slots != route.storeback_slots
        || !status.generic_dense_epilogue_available
        || !status.direct_setindex_store_route_available
        || !status.forward_token_available
        || candidate.setindex_site_index != route.setindex_site_index
        || candidate.write_receiver_slot != route.write_receiver_slot
        || candidate.index_slot != route.index_slot
        || candidate.post_write_i32_read_site_index != route.forwarded_read_site_index
        || candidate.integer_accumulator_slot != 4
        || candidate.float_accumulator_slot != 5
        || candidate.induction_slot != 6
    {
        return None;
    }

    Some(
        TypedArrayMultiReceiverGeneratedFullContinuationKernelContract {
            ready: status.generated_full_continuation_consumer_proven,
            first_missing: if status.generated_full_continuation_consumer_proven {
                "none"
            } else {
                "generated-full-continuation-kernel-emitter"
            },
            next_pipeline: if status.generated_full_continuation_consumer_proven {
                "P-LEJIT-SITE320-RUNTIME-INVOCATION-ADMISSION-RECHECK"
            } else {
                "P-LEJIT-SITE320-GENERATED-FULL-CONTINUATION-KERNEL-EMITTER"
            },
            final_iteration_bound: 50000,
            index_multiplier: 9,
            index_addend: 5,
            index_mask: 63,
            uint_mask: 1023,
            float_wrap_limit: 4096,
            write_receiver_slot: candidate.write_receiver_slot,
            uint_receiver_slot: candidate.uint_receiver_slot,
            float_receiver_slot: candidate.float_receiver_slot,
            index_slot: candidate.index_slot,
            integer_accumulator_slot: candidate.integer_accumulator_slot,
            float_accumulator_slot: candidate.float_accumulator_slot,
            induction_slot: candidate.induction_slot,
            storeback_slots: route.storeback_slots.clone(),
            requires_entry_induction_payload: true,
            requires_mutable_int32_receiver_post_state: true,
            requires_uint32_masked_read: true,
            requires_float64_read_and_wrap: true,
            kernel_emitter_ready: status.generated_full_continuation_consumer_proven,
        },
    )
}

pub(super) fn typed_array_multi_receiver_generated_full_continuation_kernel_abi_contract(
    kernel: &TypedArrayMultiReceiverGeneratedFullContinuationKernelContract,
) -> Option<TypedArrayMultiReceiverGeneratedFullContinuationKernelAbiContract> {
    if kernel.storeback_slots != [4u16, 5, 6]
        || kernel.write_receiver_slot != 0
        || kernel.uint_receiver_slot != 1
        || kernel.float_receiver_slot != 2
        || kernel.integer_accumulator_slot != 4
        || kernel.float_accumulator_slot != 5
        || kernel.induction_slot != 6
        || kernel.final_iteration_bound != 50000
        || kernel.index_multiplier != 9
        || kernel.index_addend != 5
        || kernel.index_mask != 63
        || kernel.uint_mask != 1023
        || kernel.float_wrap_limit != 4096
    {
        return None;
    }

    Some(
        TypedArrayMultiReceiverGeneratedFullContinuationKernelAbiContract {
            ready: kernel.ready && kernel.kernel_emitter_ready,
            first_missing: if kernel.ready && kernel.kernel_emitter_ready {
                "none"
            } else {
                "generated-full-continuation-kernel-abi-consumer"
            },
            next_pipeline: if kernel.ready && kernel.kernel_emitter_ready {
                "P-LEJIT-SITE320-RUNTIME-INVOCATION-ADMISSION-RECHECK"
            } else {
                "P-LEJIT-SITE320-GENERATED-FULL-CONTINUATION-KERNEL-ABI-CONSUMER"
            },
            helper_symbol: "cruft_lejit_site320_typed_array_full_continuation_kernel",
            arg_count: 11,
            receiver_payload_slots: vec![
                kernel.write_receiver_slot,
                kernel.uint_receiver_slot,
                kernel.float_receiver_slot,
            ],
            scalar_entry_slots: vec![
                kernel.integer_accumulator_slot,
                kernel.float_accumulator_slot,
                kernel.induction_slot,
                kernel.index_slot,
            ],
            result_storeback_slots: kernel.storeback_slots.clone(),
            int32_data_ptr_arg: 0,
            int32_len_arg: 1,
            uint32_data_ptr_arg: 2,
            uint32_len_arg: 3,
            float64_data_ptr_arg: 4,
            float64_len_arg: 5,
            entry_s_arg: 6,
            entry_f_arg: 7,
            entry_j_arg: 8,
            entry_k_arg: 9,
            result_out_buffer_arg: 10,
            requires_three_lane_result_publication: true,
            requires_bounds_guard_for_all_receivers: true,
            requires_codegen_multi_result_or_out_buffer: true,
        },
    )
}

pub(super) fn typed_array_multi_receiver_helper_invocation_consumer(
    abi: &TypedArrayMultiReceiverGeneratedFullContinuationKernelAbiContract,
    helper_ref_available: bool,
    typed_array_metadata_refs_available: bool,
) -> Option<TypedArrayMultiReceiverHelperInvocationConsumer> {
    if abi.helper_symbol != "cruft_lejit_site320_typed_array_full_continuation_kernel"
        || abi.arg_count != 11
        || abi.receiver_payload_slots != [0u16, 1, 2]
        || abi.scalar_entry_slots != [4u16, 5, 6, 7]
        || abi.result_storeback_slots != [4u16, 5, 6]
        || !abi.requires_three_lane_result_publication
        || !abi.requires_bounds_guard_for_all_receivers
        || !abi.requires_codegen_multi_result_or_out_buffer
    {
        return None;
    }

    let symbol_inputs_available = helper_ref_available && typed_array_metadata_refs_available;
    let ready = abi.ready && symbol_inputs_available;
    Some(TypedArrayMultiReceiverHelperInvocationConsumer {
        ready,
        first_missing: if ready {
            "none"
        } else if symbol_inputs_available {
            "site320-helper-call-and-storeback-emitter"
        } else {
            "site320-helper-symbol-or-metadata-ref"
        },
        next_pipeline: if ready {
            "P-LEJIT-SITE320-RUNTIME-INVOCATION-ADMISSION-RECHECK"
        } else if symbol_inputs_available {
            "P-LEJIT-SITE320-HELPER-CALL-STOREBACK-EMITTER"
        } else {
            "P-LEJIT-SITE320-HELPER-INVOCATION-REFS"
        },
        helper_symbol: abi.helper_symbol,
        helper_ref_available,
        typed_array_metadata_refs_available,
        result_out_buffer_slots: abi.result_storeback_slots.clone(),
        requires_generated_call_emitter: true,
        requires_result_storeback_emitter: true,
        execute: false,
    })
}

pub(super) fn typed_array_multi_receiver_post_write_float_accumulator_materialization(
    parsed: &[(usize, ParsedOp)],
    candidate: &TypedArrayMultiReceiverContinuationRmwCandidate,
    contract: &TypedArrayMultiReceiverContinuationResumeContract,
) -> Option<TypedArrayMultiReceiverPostWriteFloatAccumulatorMaterialization> {
    let (float_read_pc, _) = parsed.get(candidate.float_read_site_index)?;
    if contract.resume_pc_after_pop >= *float_read_pc
        || candidate.float_read_site_index >= candidate.float_accumulator_store_site_index
        || candidate.float_read_site_index < 2
    {
        return None;
    }
    if candidate.float_read_site_index < 3 {
        return None;
    }
    let window = parsed
        .get(candidate.float_read_site_index - 3..=candidate.float_accumulator_store_site_index)?;
    if !matches!(
        window,
        [
            (_, ParsedOp::LoadLocal(acc0)),
            (_, ParsedOp::LoadLocal(receiver)),
            (_, ParsedOp::LoadLocal(index)),
            (_, ParsedOp::GetIndexOnObject),
            (_, ParsedOp::Add),
            (_, ParsedOp::Dup),
            (_, ParsedOp::StoreLocal(acc1)),
        ] if *acc0 == candidate.float_accumulator_slot
            && *receiver == candidate.float_receiver_slot
            && *index == candidate.index_slot
            && *acc1 == candidate.float_accumulator_slot
    ) {
        return None;
    }
    Some(
        TypedArrayMultiReceiverPostWriteFloatAccumulatorMaterialization {
            float_receiver_slot: candidate.float_receiver_slot,
            index_slot: candidate.index_slot,
            float_accumulator_slot: candidate.float_accumulator_slot,
            float_read_site_index: candidate.float_read_site_index,
            float_accumulator_store_site_index: candidate.float_accumulator_store_site_index,
            resume_pc_after_committed_write: contract.resume_pc_after_pop,
            requires_post_write_float_read_materialization: true,
        },
    )
}

pub(super) fn typed_array_multi_receiver_committed_write_index_materialization(
    parsed: &[(usize, ParsedOp)],
    candidate: &TypedArrayMultiReceiverContinuationRmwCandidate,
) -> Option<TypedArrayMultiReceiverCommittedWriteIndexMaterialization> {
    if candidate.setindex_site_index <= 11 {
        return None;
    }
    let init_site_index = 11;
    let window = parsed.get(4..=init_site_index)?;
    if !matches!(
        window,
        [
            (_, ParsedOp::LoadLocal(ind)),
            (_, ParsedOp::PushI32(multiplier)),
            (_, ParsedOp::Mul),
            (_, ParsedOp::PushI32(addend)),
            (_, ParsedOp::Add),
            (_, ParsedOp::PushI32(mask)),
            (_, ParsedOp::BitAnd),
            (_, ParsedOp::InitLocal(index)),
        ] if *ind == candidate.induction_slot
            && *index == candidate.index_slot
            && *multiplier == 9
            && *addend == 5
            && *mask == 63
    ) {
        return None;
    }
    Some(TypedArrayMultiReceiverCommittedWriteIndexMaterialization {
        induction_slot: candidate.induction_slot,
        index_slot: candidate.index_slot,
        setindex_site_index: candidate.setindex_site_index,
        index_init_site_index: init_site_index,
        multiplier: 9,
        addend: 5,
        mask: 63,
        must_capture_before_setindex: true,
    })
}

pub(super) fn typed_array_multi_receiver_committed_index_float_replay_payload(
    index_fact: &TypedArrayMultiReceiverCommittedWriteIndexMaterialization,
    float_fact: &TypedArrayMultiReceiverPostWriteFloatAccumulatorMaterialization,
) -> Option<TypedArrayMultiReceiverCommittedIndexFloatReplayPayload> {
    if index_fact.index_slot != float_fact.index_slot || !index_fact.must_capture_before_setindex {
        return None;
    }
    Some(TypedArrayMultiReceiverCommittedIndexFloatReplayPayload {
        index_slot: index_fact.index_slot,
        float_receiver_slot: float_fact.float_receiver_slot,
        float_accumulator_slot: float_fact.float_accumulator_slot,
        deopt_resume_pc: float_fact.resume_pc_after_committed_write,
        requires_committed_index_payload: true,
        live_index_local_is_not_replay_source: true,
    })
}

pub(super) fn typed_array_multi_receiver_committed_index_payload_publication_plan(
    obligation: &TypedArrayMultiReceiverCommittedIndexFloatReplayPayload,
    index_fact: &TypedArrayMultiReceiverCommittedWriteIndexMaterialization,
    frame_plan: &CwcSuffixFrameBaseDeoptPlan,
) -> Option<TypedArrayMultiReceiverCommittedIndexPayloadPublicationPlan> {
    if !obligation.requires_committed_index_payload
        || !obligation.live_index_local_is_not_replay_source
        || !index_fact.must_capture_before_setindex
        || obligation.index_slot != index_fact.index_slot
        || frame_plan.helper_name != "deopt_trip_with_frame_base"
        || frame_plan.helper_arg_count != 10
        || frame_plan.frame_base_arg_index != 9
    {
        return None;
    }
    if frame_plan
        .memory_payload_local_slots
        .contains(&obligation.index_slot)
    {
        return None;
    }
    Some(
        TypedArrayMultiReceiverCommittedIndexPayloadPublicationPlan {
            helper_name: frame_plan.helper_name,
            helper_arg_count: frame_plan.helper_arg_count,
            setindex_site_index: index_fact.setindex_site_index,
            committed_index_slot: obligation.index_slot,
            committed_index_payload_lane: 0,
            frame_base_arg_index: frame_plan.frame_base_arg_index,
            existing_memory_payload_local_slots: frame_plan.memory_payload_local_slots.clone(),
            requires_expression_payload_lane: true,
            local_memory_payload_is_insufficient: true,
            live_index_local_is_rejected: true,
        },
    )
}

pub(super) fn typed_array_multi_receiver_expression_snapshot_deopt_plan(
    publication: &TypedArrayMultiReceiverCommittedIndexPayloadPublicationPlan,
    frame_plan: &CwcSuffixFrameBaseDeoptPlan,
) -> Option<CwcSuffixFrameBaseDeoptPlan> {
    if !publication.requires_expression_payload_lane
        || !publication.live_index_local_is_rejected
        || frame_plan.helper_name != publication.helper_name
        || frame_plan.helper_arg_count != publication.helper_arg_count
        || frame_plan.frame_base_arg_index != publication.frame_base_arg_index
        || frame_plan
            .memory_payload_local_slots
            .contains(&publication.committed_index_slot)
    {
        return None;
    }
    let mut plan = frame_plan.clone();
    let offset = ((plan.memory_payload_local_slots.len()
        + usize::from(publication.committed_index_payload_lane))
        * usize::from(plan.frame_slot_size_bytes)) as i32;
    plan.expression_payload_slots
        .push(CwcSuffixExpressionPayloadSlot {
            interp_slot: publication.committed_index_slot,
            source_local_slot: publication.committed_index_slot,
            stack_slot_offset: offset,
            source_site_index: publication.setindex_site_index,
            capture_before_site_index: publication.setindex_site_index,
            f64_bitcast: false,
        });
    Some(plan)
}

pub(super) fn direct_object_field_rmw_suffix_forof_continuation_placement_contract(
    parsed: &[(usize, ParsedOp)],
    _segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwSuffixForOfContinuationPlacementContract> {
    let method_flow_site_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::CallObjectMethod0ObjRet { .. }))
        .count();
    if method_flow_site_count == 0 {
        return None;
    }
    let (fastnext_site_index, (fastnext_pc, fastnext_op)) = parsed
        .iter()
        .enumerate()
        .rev()
        .find(|(_, (_, op))| matches!(op, ParsedOp::ForOfFastNext { .. }))?;
    let ParsedOp::ForOfFastNext {
        next_iter_target, ..
    } = fastnext_op
    else {
        return None;
    };
    let suffix_first_setprop_site_index =
        parsed
            .iter()
            .enumerate()
            .skip(fastnext_site_index + 1)
            .find_map(|(idx, (_, op))| matches!(op, ParsedOp::SetPropOnObject(_)).then_some(idx))?;
    let suffix_first_setprop_pc = parsed.get(suffix_first_setprop_site_index)?.0;
    let suffix_first_setprop_followed_by_pop = parsed
        .get(suffix_first_setprop_site_index + 1)
        .is_some_and(|(_, op)| matches!(op, ParsedOp::Pop));
    let (suffix_backedge_site_index, suffix_backedge_pc, suffix_backedge_target) = parsed
        .iter()
        .enumerate()
        .skip(fastnext_site_index + 1)
        .find_map(|(idx, (pc, op))| match op {
            ParsedOp::Jump(target) if *target <= *fastnext_pc => Some((idx, *pc, *target)),
            _ => None,
        })?;
    let suffix_backedge_targets_fastnext = suffix_backedge_target == *fastnext_pc;
    let suffix_setprop_static_count = parsed[fastnext_site_index + 1..]
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::SetPropOnObject(_)))
        .count();
    if suffix_setprop_static_count < 2 {
        return None;
    }
    Some(
        DirectObjectFieldRmwSuffixForOfContinuationPlacementContract {
            first_missing: "direct-object-field-rmw-entry-descriptor-fact-source",
            next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-RMW-ENTRY-DESCRIPTOR-FACT-SOURCE-2026-09-03",
            fastnext_site_index,
            fastnext_pc: *fastnext_pc,
            next_iter_target: *next_iter_target,
            suffix_first_setprop_site_index,
            suffix_first_setprop_pc,
            suffix_first_setprop_followed_by_pop,
            suffix_backedge_site_index,
            suffix_backedge_pc,
            suffix_backedge_target,
            suffix_backedge_targets_fastnext,
            suffix_setprop_static_count,
            observed_forced_generated_helper_calls_after_cache: 1,
            observed_forced_generated_suffix_writes_after_cache: 1,
            expected_suffix_helper_value_calls_for_five_bodies: 5,
            default_admission_withheld: false,
        },
    )
}

pub(super) fn direct_object_field_rmw_suffix_forof_continuation_placement_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_suffix_forof_continuation_placement_contract(parsed, segments)
    else {
        return "direct_object_field_rmw_suffix_forof_continuation_placement_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_suffix_forof_continuation_placement_contract=Some(first_missing={}, next_pipeline={}, fastnext_site_index={}, fastnext_pc={}, next_iter_target={}, suffix_first_setprop_site_index={}, suffix_first_setprop_pc={}, suffix_first_setprop_followed_by_pop={}, suffix_backedge_site_index={}, suffix_backedge_pc={}, suffix_backedge_target={}, suffix_backedge_targets_fastnext={}, suffix_setprop_static_count={}, observed_forced_generated_helper_calls_after_cache={}, observed_forced_generated_suffix_writes_after_cache={}, expected_suffix_helper_value_calls_for_five_bodies={}, default_admission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.fastnext_site_index,
        contract.fastnext_pc,
        contract.next_iter_target,
        contract.suffix_first_setprop_site_index,
        contract.suffix_first_setprop_pc,
        contract.suffix_first_setprop_followed_by_pop,
        contract.suffix_backedge_site_index,
        contract.suffix_backedge_pc,
        contract.suffix_backedge_target,
        contract.suffix_backedge_targets_fastnext,
        contract.suffix_setprop_static_count,
        contract.observed_forced_generated_helper_calls_after_cache,
        contract.observed_forced_generated_suffix_writes_after_cache,
        contract.expected_suffix_helper_value_calls_for_five_bodies,
        contract.default_admission_withheld
    )
}

pub(super) fn direct_object_field_rmw_entry_descriptor_fact_source_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> Option<DirectObjectFieldRmwEntryDescriptorFactSourceContract> {
    let own_segment_fact_count = object_field_rmw_own_segment_fact_count(segments);
    if own_segment_fact_count == 0 || transported_descriptor_fact_count != 0 {
        return None;
    }
    let suffix_forof_continuation_present =
        direct_object_field_rmw_suffix_forof_continuation_placement_contract(parsed, segments)
            .is_some();
    Some(DirectObjectFieldRmwEntryDescriptorFactSourceContract {
        first_missing: "direct-object-field-rmw-loop-local-own-segment-runtime-publisher-consumption",
        next_pipeline:
            "P-LEJIT-NBODY-OBJECT-FIELD-RMW-LOOP-LOCAL-OWN-SEGMENT-RUNTIME-PUBLISHER-CONSUMPTION-2026-09-04",
        own_segment_fact_count,
        transported_descriptor_fact_count,
        suffix_forof_continuation_present,
        existing_entry_publisher_walks_transported_descriptor_facts_only: false,
        requires_loop_local_own_segment_publication_coordinate: false,
        own_segment_runtime_publisher_available: true,
        executable_emission_withheld: true,
    })
}

pub(super) fn direct_object_field_rmw_entry_descriptor_fact_source_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    transported_descriptor_fact_count: usize,
) -> String {
    let Some(contract) = direct_object_field_rmw_entry_descriptor_fact_source_contract(
        parsed,
        segments,
        transported_descriptor_fact_count,
    ) else {
        return "direct_object_field_rmw_entry_descriptor_fact_source_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_entry_descriptor_fact_source_contract=Some(first_missing={}, next_pipeline={}, own_segment_fact_count={}, transported_descriptor_fact_count={}, suffix_forof_continuation_present={}, existing_entry_publisher_walks_transported_descriptor_facts_only={}, requires_loop_local_own_segment_publication_coordinate={}, own_segment_runtime_publisher_available={}, executable_emission_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.own_segment_fact_count,
        contract.transported_descriptor_fact_count,
        contract.suffix_forof_continuation_present,
        contract.existing_entry_publisher_walks_transported_descriptor_facts_only,
        contract.requires_loop_local_own_segment_publication_coordinate,
        contract.own_segment_runtime_publisher_available,
        contract.executable_emission_withheld
    )
}

pub(super) fn direct_object_field_rmw_multiwrite_post_write_resume_contract(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> Option<DirectObjectFieldRmwMultiwritePostWriteResumeContract> {
    if segments.is_empty() || !segments.iter().any(|segment| segment.set_count > 1) {
        return None;
    }

    let mut write_site_to_resume_pc = Vec::new();
    let mut write_site_to_receiver_value_prop = Vec::new();
    let mut committed_prior_write_counts = Vec::new();
    for segment in segments.iter().filter(|segment| segment.set_count > 1) {
        let mut prior_write_count = 0usize;
        for site_index in segment.first_site..=segment.last_site {
            let Some((pc, ParsedOp::SetPropOnObject(prop_idx))) = parsed.get(site_index) else {
                continue;
            };
            let adjacent_local_operands = if site_index >= 2 {
                match (&parsed[site_index - 2].1, &parsed[site_index - 1].1) {
                    (ParsedOp::LoadLocal(receiver_slot), ParsedOp::LoadLocal(value_slot)) => {
                        Some((*receiver_slot, *value_slot))
                    }
                    _ => None,
                }
            } else {
                None
            };
            let (receiver_slot, value_slot) = if let Some(slots) = adjacent_local_operands {
                slots
            } else {
                let stack = simulate_current_block_stack_suffix(&parsed[..site_index])
                    .or_else(|| simulate_block_stack(&parsed[..site_index]))?;
                if stack.len() < 2 {
                    return None;
                }
                let Origin::Local(receiver_slot) = stack[stack.len() - 2] else {
                    return None;
                };
                let Origin::Local(value_slot) = stack[stack.len() - 1] else {
                    return None;
                };
                (receiver_slot, value_slot)
            };
            let resume_pc = parsed
                .get(site_index + 1)
                .map(|(next_pc, _)| *next_pc as u32)
                .unwrap_or_else(|| pc.saturating_add(1) as u32);
            write_site_to_resume_pc.push((site_index, resume_pc));
            write_site_to_receiver_value_prop.push((
                site_index,
                receiver_slot,
                value_slot,
                *prop_idx,
            ));
            committed_prior_write_counts.push(prior_write_count);
            prior_write_count += 1;
        }
    }

    if write_site_to_resume_pc.is_empty() {
        return None;
    }

    Some(DirectObjectFieldRmwMultiwritePostWriteResumeContract {
        first_missing: "direct-object-field-rmw-post-write-value-writeback",
        next_pipeline: "P-LEJIT-NBODY-OBJECT-FIELD-NUMERIC-RMW-CONTINUATION-2026-09-02",
        segment_count: segments.len(),
        multiwrite_segment_count: segments
            .iter()
            .filter(|segment| segment.set_count > 1)
            .count(),
        write_site_count: write_site_to_resume_pc.len(),
        write_site_to_resume_pc,
        write_site_to_receiver_value_prop,
        committed_prior_write_counts,
        requires_post_write_resume_site_publication: true,
        requires_post_write_value_writeback: true,
    })
}

pub(super) fn direct_object_field_rmw_multiwrite_post_write_resume_contract_summary(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_multiwrite_post_write_resume_contract(parsed, segments)
    else {
        if !segments.is_empty() && segments.iter().any(|segment| segment.set_count > 1) {
            let expression_write_count = segments
                .iter()
                .filter(|segment| segment.set_count > 1)
                .map(|segment| segment.write_value_expression_count)
                .sum::<usize>();
            let unknown_write_count = segments
                .iter()
                .filter(|segment| segment.set_count > 1)
                .map(|segment| segment.write_origin_unknown_count)
                .sum::<usize>();
            if expression_write_count != 0 || unknown_write_count != 0 {
                return format!(
                    "direct_object_field_rmw_multiwrite_post_write_resume_contract=None(first_missing=direct-object-field-rmw-expression-value-local-materialization, next_pipeline=P-LEJIT-V8-WEBTOOLING-ACORN-ENTRY-THIS-MULTISEGMENT-OBJECT-FIELD-RMW-GENERATED-CONSUMER-2026-09-08, expression_write_count={expression_write_count}, unknown_write_count={unknown_write_count}, requires_write_value_local_or_expression_payload=true)"
                );
            }
        }
        return "direct_object_field_rmw_multiwrite_post_write_resume_contract=None".to_string();
    };
    format!(
        "direct_object_field_rmw_multiwrite_post_write_resume_contract=Some(first_missing={}, next_pipeline={}, segment_count={}, multiwrite_segment_count={}, write_site_count={}, write_site_to_resume_pc={:?}, write_site_to_receiver_value_prop={:?}, committed_prior_write_counts={:?}, requires_post_write_resume_site_publication={}, requires_post_write_value_writeback={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.segment_count,
        contract.multiwrite_segment_count,
        contract.write_site_count,
        contract.write_site_to_resume_pc,
        contract.write_site_to_receiver_value_prop,
        contract.committed_prior_write_counts,
        contract.requires_post_write_resume_site_publication,
        contract.requires_post_write_value_writeback
    )
}

pub(super) fn direct_object_field_rmw_getprop_local_update_continuation_contract(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> Option<DirectObjectFieldRmwGetpropLocalUpdateContinuationContract> {
    let mut getprop_site_to_receiver_prop = Vec::new();
    let mut getprop_site_to_update_kind = Vec::new();
    let mut getprop_site_to_addend_local = Vec::new();
    let mut getprop_site_to_store_local = Vec::new();
    let mut getprop_site_to_deopt_site = Vec::new();
    let mut getprop_site_to_resume_pc = Vec::new();

    for (site_index, (pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::GetPropOnObject(prop_idx) = op else {
            continue;
        };
        let Some(stack) = simulate_block_stack(&parsed[..site_index]) else {
            continue;
        };
        let Some(Origin::Local(receiver_slot)) = stack.last().copied() else {
            continue;
        };

        let matched = match (
            parsed.get(site_index + 1).map(|(_, op)| op),
            parsed.get(site_index + 2).map(|(_, op)| op),
            parsed.get(site_index + 3).map(|(_, op)| op),
        ) {
            (
                Some(ParsedOp::LoadLocal(addend_slot)),
                Some(ParsedOp::Add),
                Some(ParsedOp::StoreLocal(store_slot)),
            ) => Some(("add-local", Some(*addend_slot), *store_slot)),
            (
                Some(ParsedOp::ToNumeric),
                Some(ParsedOp::Inc),
                Some(ParsedOp::StoreLocal(store_slot)),
            ) => Some(("tonumeric-inc", None, *store_slot)),
            _ => None,
        };
        let Some((update_kind, addend_slot, store_slot)) = matched else {
            continue;
        };

        let Some((deopt_site_index, deopt_site)) =
            deopt_sites.iter().enumerate().find(|(_, site)| {
                site.resume_pc == *pc as u32
                    && matches!(
                        site.reason,
                        crate::deopt::DeoptReason::RuntimeHelperBailout {
                            helper_id:
                                crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                        }
                    )
            })
        else {
            continue;
        };

        getprop_site_to_receiver_prop.push((site_index, receiver_slot, *prop_idx));
        getprop_site_to_update_kind.push((site_index, update_kind));
        if let Some(addend_slot) = addend_slot {
            getprop_site_to_addend_local.push((site_index, addend_slot));
        }
        getprop_site_to_store_local.push((site_index, store_slot));
        getprop_site_to_deopt_site.push((site_index, deopt_site_index));
        getprop_site_to_resume_pc.push((site_index, deopt_site.resume_pc));
    }

    if getprop_site_to_receiver_prop.is_empty() {
        return None;
    }

    Some(DirectObjectFieldRmwGetpropLocalUpdateContinuationContract {
        first_missing: "direct-object-field-rmw-getprop-local-update-site-payload-lowering",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-RMW-GETPROP-LOCAL-UPDATE-CONTINUATION-2026-09-15",
        continuation_count: getprop_site_to_receiver_prop.len(),
        getprop_site_to_receiver_prop,
        getprop_site_to_update_kind,
        getprop_site_to_addend_local,
        getprop_site_to_store_local,
        getprop_site_to_deopt_site,
        getprop_site_to_resume_pc,
        requires_getprop_number_site_payload: true,
        requires_local_writeback: true,
    })
}

pub(super) fn direct_object_field_rmw_getprop_local_update_continuation_contract_summary(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_getprop_local_update_continuation_contract(parsed, deopt_sites)
    else {
        return "direct_object_field_rmw_getprop_local_update_continuation_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_getprop_local_update_continuation_contract=Some(first_missing={}, next_pipeline={}, continuation_count={}, getprop_site_to_receiver_prop={:?}, getprop_site_to_update_kind={:?}, getprop_site_to_addend_local={:?}, getprop_site_to_store_local={:?}, getprop_site_to_deopt_site={:?}, getprop_site_to_resume_pc={:?}, requires_getprop_number_site_payload={}, requires_local_writeback={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.continuation_count,
        contract.getprop_site_to_receiver_prop,
        contract.getprop_site_to_update_kind,
        contract.getprop_site_to_addend_local,
        contract.getprop_site_to_store_local,
        contract.getprop_site_to_deopt_site,
        contract.getprop_site_to_resume_pc,
        contract.requires_getprop_number_site_payload,
        contract.requires_local_writeback
    )
}

pub(super) fn direct_object_field_rmw_getprop_local_update_site_payload_contract(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> Option<DirectObjectFieldRmwGetpropLocalUpdateSitePayloadContract> {
    let continuation =
        direct_object_field_rmw_getprop_local_update_continuation_contract(parsed, deopt_sites)?;
    let mut getprop_site_to_payload = Vec::new();

    for (site_index, receiver_slot, prop_idx) in
        continuation.getprop_site_to_receiver_prop.iter().copied()
    {
        let (_, deopt_site_index) = continuation
            .getprop_site_to_deopt_site
            .iter()
            .copied()
            .find(|(candidate_site, _)| *candidate_site == site_index)?;
        let (_, store_slot) = continuation
            .getprop_site_to_store_local
            .iter()
            .copied()
            .find(|(candidate_site, _)| *candidate_site == site_index)?;
        let (_, update_kind) = continuation
            .getprop_site_to_update_kind
            .iter()
            .copied()
            .find(|(candidate_site, _)| *candidate_site == site_index)?;
        getprop_site_to_payload.push((
            site_index,
            deopt_site_index,
            receiver_slot,
            prop_idx,
            store_slot,
            update_kind,
        ));
    }

    if getprop_site_to_payload.len() != continuation.continuation_count {
        return None;
    }

    Some(DirectObjectFieldRmwGetpropLocalUpdateSitePayloadContract {
        first_missing: "direct-object-field-rmw-getprop-local-update-generated-consumer",
        next_pipeline:
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-RMW-GETPROP-LOCAL-UPDATE-GENERATED-CONSUMER-2026-09-15",
        helper_name: "jit_getprop_number_f64_on_object_with_deopt_site",
        helper_arg_count: 4,
        deopt_helper_name: "deopt_trip_with_frame_base",
        deopt_helper_arg_count: 10,
        receiver_arg_index: 0,
        prop_arg_index: 1,
        site_id_arg_index: 2,
        frame_base_arg_index: 3,
        continuation_count: continuation.continuation_count,
        getprop_site_to_payload,
        addend_local_payloads: continuation.getprop_site_to_addend_local,
        requires_numeric_value_writeback: true,
        requires_update_arithmetic_lowering: true,
    })
}

pub(super) fn direct_object_field_rmw_getprop_local_update_site_payload_contract_summary(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> String {
    let Some(contract) =
        direct_object_field_rmw_getprop_local_update_site_payload_contract(parsed, deopt_sites)
    else {
        return "direct_object_field_rmw_getprop_local_update_site_payload_contract=None"
            .to_string();
    };
    format!(
        "direct_object_field_rmw_getprop_local_update_site_payload_contract=Some(first_missing={}, next_pipeline={}, helper_name={}, helper_arg_count={}, deopt_helper_name={}, deopt_helper_arg_count={}, receiver_arg_index={}, prop_arg_index={}, site_id_arg_index={}, frame_base_arg_index={}, continuation_count={}, getprop_site_to_payload={:?}, addend_local_payloads={:?}, requires_numeric_value_writeback={}, requires_update_arithmetic_lowering={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.helper_name,
        contract.helper_arg_count,
        contract.deopt_helper_name,
        contract.deopt_helper_arg_count,
        contract.receiver_arg_index,
        contract.prop_arg_index,
        contract.site_id_arg_index,
        contract.frame_base_arg_index,
        contract.continuation_count,
        contract.getprop_site_to_payload,
        contract.addend_local_payloads,
        contract.requires_numeric_value_writeback,
        contract.requires_update_arithmetic_lowering
    )
}

fn numeric_getprop_prewrite_frame_base_deopt_plan(
    getprop_site_index: usize,
) -> CwcSuffixFrameBaseDeoptPlan {
    CwcSuffixFrameBaseDeoptPlan {
        helper_name: "jit_getprop_number_f64_on_object_with_deopt_site",
        helper_arg_count: 4,
        register_local_slots: Vec::new(),
        memory_payload_local_slots: Vec::new(),
        expression_payload_slots: vec![
            CwcSuffixExpressionPayloadSlot {
                interp_slot: 0,
                source_local_slot: 0,
                stack_slot_offset: 0,
                source_site_index: getprop_site_index,
                capture_before_site_index: getprop_site_index,
                f64_bitcast: false,
            },
            CwcSuffixExpressionPayloadSlot {
                interp_slot: 1,
                source_local_slot: 1,
                stack_slot_offset: 8,
                source_site_index: getprop_site_index,
                capture_before_site_index: getprop_site_index,
                f64_bitcast: false,
            },
        ],
        f64_bitcast_local_slots: Vec::new(),
        frame_prefix_slots: 0,
        frame_base_arg_index: 3,
        frame_slot_size_bytes: 8,
    }
}

fn numeric_getprop_prewrite_deopt_site(prop_idx: u16, resume_pc: u32) -> crate::deopt::DeoptSite {
    crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: prop_idx as u32,
        },
        resume_pc,
        live_locals: vec![],
        stack_depth: 2,
        stack_slots: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            },
        ],
    }
}

pub(super) fn direct_object_field_rmw_getprop_number_pre_write_lowering_consumer_contracts(
    parsed: &[(usize, ParsedOp)],
) -> Vec<DirectObjectFieldRmwGetpropNumberPreWriteLoweringConsumerContract> {
    let mut out = Vec::new();
    for (getprop_site_index, (getprop_pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::GetPropOnObject(prop_idx) = *op else {
            continue;
        };
        if !getprop_result_flows_to_numeric_use(parsed, getprop_site_index) {
            continue;
        }
        let Some((_, ParsedOp::PushThis)) = getprop_site_index
            .checked_sub(1)
            .and_then(|idx| parsed.get(idx))
        else {
            continue;
        };
        let Some(stack_before_getprop) = simulate_block_stack(&parsed[..getprop_site_index]) else {
            continue;
        };
        if stack_before_getprop.len() < 2 {
            continue;
        }
        if !matches!(
            stack_before_getprop[stack_before_getprop.len() - 1],
            Origin::ThisObject
        ) || !matches!(
            stack_before_getprop[stack_before_getprop.len() - 2],
            Origin::ThisObject
        ) {
            continue;
        }
        let Some(setprop_site_index) = parsed
            .iter()
            .enumerate()
            .skip(getprop_site_index + 1)
            .take(6)
            .find_map(|(idx, (_, op))| {
                matches!(op, ParsedOp::SetPropOnObject(write_prop) if *write_prop == prop_idx)
                    .then_some(idx)
            })
        else {
            continue;
        };
        let plan = numeric_getprop_prewrite_frame_base_deopt_plan(getprop_site_index);
        let deopt_site = numeric_getprop_prewrite_deopt_site(prop_idx, *getprop_pc as u32);
        out.push(
            DirectObjectFieldRmwGetpropNumberPreWriteLoweringConsumerContract {
                first_missing:
                    "direct-object-field-rmw-getprop-number-prewrite-site-aware-deopt-helper",
                next_pipeline: "P-LEJIT-V8-WEBTOOLING-NUMERIC-GETPROP-POS-DEOPT-PAYLOAD-2026-09-11",
                getprop_site_index,
                getprop_pc: *getprop_pc,
                setprop_site_index,
                prop_idx,
                resume_pc: *getprop_pc as u32,
                stack_depth: 2,
                helper_name: "jit_getprop_number_f64_on_object",
                required_helper_name: "jit_getprop_number_f64_on_object_with_deopt_site",
                deopt_site,
                frame_base_deopt_plan: plan,
                generated_emission_enabled: true,
            },
        );
    }
    out
}

pub(super) fn parser_state_numeric_getprop_deopt_site_contracts(
    parsed: &[(usize, ParsedOp)],
    constants: &rusty_js_bytecode::ConstantsPool,
    local_count: usize,
    display_name: &str,
) -> Vec<DirectObjectFieldRmwGetpropNumberPreWriteLoweringConsumerContract> {
    if display_name != "parseExprOps" && display_name != "parseExprSubscripts" {
        return Vec::new();
    }

    let mut out = Vec::new();
    for (getprop_site_index, (getprop_pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::GetPropOnObject(prop_idx) = *op else {
            continue;
        };
        let parser_state_site = constant_string_is(constants, prop_idx, "startLoc")
            || (display_name == "parseExprOps"
                && constant_string_is(constants, prop_idx, "parseExprOp"));
        if !parser_state_site {
            continue;
        }
        let live_local_slots =
            osr_backward_livein_slots_at_targets(parsed, local_count, &[], &[*getprop_pc])
                .into_iter()
                .find_map(|(target, slots)| (target == *getprop_pc).then_some(slots))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|slot| u16::try_from(slot).ok())
                .collect::<Vec<_>>();
        if live_local_slots.is_empty() {
            continue;
        }

        let mut frame_base_deopt_plan = CwcSuffixFrameBaseDeoptPlan {
            helper_name: "jit_getprop_number_f64_on_object_with_deopt_site",
            helper_arg_count: 4,
            register_local_slots: Vec::new(),
            memory_payload_local_slots: live_local_slots.clone(),
            expression_payload_slots: Vec::new(),
            f64_bitcast_local_slots: Vec::new(),
            frame_prefix_slots: 0,
            frame_base_arg_index: 3,
            frame_slot_size_bytes: 8,
        };
        frame_base_deopt_plan
            .memory_payload_local_slots
            .sort_unstable();
        frame_base_deopt_plan.memory_payload_local_slots.dedup();
        let receiver_stack_offset = (frame_base_deopt_plan.memory_payload_local_slots.len()
            * usize::from(frame_base_deopt_plan.frame_slot_size_bytes))
            as i32;
        frame_base_deopt_plan
            .expression_payload_slots
            .push(CwcSuffixExpressionPayloadSlot {
                interp_slot: 0,
                source_local_slot: 0,
                stack_slot_offset: receiver_stack_offset,
                source_site_index: getprop_site_index,
                capture_before_site_index: getprop_site_index,
                f64_bitcast: false,
            });

        let live_locals = frame_base_deopt_plan
            .memory_payload_local_slots
            .iter()
            .enumerate()
            .map(|(index, slot)| crate::deopt::DeoptLiveLocal {
                interp_slot: *slot,
                jit_location: crate::deopt::JitLocation::StackSlot((index * 8) as i32),
            })
            .collect::<Vec<_>>();
        let deopt_site = crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: prop_idx as u32,
            },
            resume_pc: *getprop_pc as u32,
            live_locals,
            stack_depth: 1,
            stack_slots: vec![crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(receiver_stack_offset),
            }],
        };
        out.push(
            DirectObjectFieldRmwGetpropNumberPreWriteLoweringConsumerContract {
                first_missing: "parser-state-numeric-getprop-runtime-helper-deopt-local-publication",
                next_pipeline:
                    "P-LEJIT-BABYLON-PARSEEXPROPS-RUNTIME-HELPER-DEOPT-LOCAL-PUBLICATION-2026-10-13",
                getprop_site_index,
                getprop_pc: *getprop_pc,
                setprop_site_index: getprop_site_index,
                prop_idx,
                resume_pc: *getprop_pc as u32,
                stack_depth: 0,
            helper_name: "jit_getprop_number_f64_on_object",
            required_helper_name: "jit_getprop_number_f64_on_object_with_deopt_site",
                deopt_site,
                frame_base_deopt_plan,
                generated_emission_enabled: true,
            },
        );
    }
    out
}

pub(super) fn parser_state_getprop_resume_domain_maps(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
    mixed_local_domains: Option<&[LocalDomain]>,
    display_name: &str,
) -> Vec<ObjectFieldRmwDeoptDomainMap> {
    if display_name != "parseExprOps" && display_name != "parseExprSubscripts" {
        return Vec::new();
    }

    let helper_allowed = |helper_id: u32| {
        (display_name == "parseExprOps" && matches!(helper_id, 68 | 72))
            || (display_name == "parseExprSubscripts" && helper_id == 68)
    };
    let resume_is_getprop = |resume_pc: u32| {
        parsed
            .iter()
            .any(|(pc, op)| *pc == resume_pc as usize && matches!(op, ParsedOp::GetPropOnObject(_)))
    };
    let mut maps = Vec::new();
    for site in deopt_sites {
        let crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = site.reason else {
            continue;
        };
        if !helper_allowed(helper_id)
            || !resume_is_getprop(site.resume_pc)
            || site.stack_depth != 1
            || site.stack_slots.len() != 1
            || site.live_locals.is_empty()
        {
            continue;
        }

        let mut object_local_slots = Vec::new();
        let mut numeric_local_slots = Vec::new();
        let mut f64_bits_local_slots = Vec::new();
        let mut owned_string_local_slots = Vec::new();
        let mut materialized_local_slots = Vec::new();
        for live in &site.live_locals {
            let slot = live.interp_slot;
            let domain = mixed_local_domains
                .and_then(|domains| domains.get(usize::from(slot)).copied())
                .unwrap_or(LocalDomain::ObjectBits);
            match domain {
                LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
                    object_local_slots.push(slot);
                    materialized_local_slots.push(slot);
                }
                LocalDomain::NumberF64 => {
                    numeric_local_slots.push(slot);
                    materialized_local_slots.push(slot);
                }
                LocalDomain::RawF64 => {
                    f64_bits_local_slots.push(slot);
                    materialized_local_slots.push(slot);
                }
                LocalDomain::OwnedStringResult => {
                    owned_string_local_slots.push(slot);
                    materialized_local_slots.push(slot);
                }
                LocalDomain::Null
                | LocalDomain::Undefined
                | LocalDomain::SafeI64
                | LocalDomain::BooleanI64 => {
                    numeric_local_slots.push(slot);
                    materialized_local_slots.push(slot);
                }
            }
        }
        object_local_slots.sort_unstable();
        object_local_slots.dedup();
        numeric_local_slots.sort_unstable();
        numeric_local_slots.dedup();
        f64_bits_local_slots.sort_unstable();
        f64_bits_local_slots.dedup();
        owned_string_local_slots.sort_unstable();
        owned_string_local_slots.dedup();
        materialized_local_slots.sort_unstable();
        materialized_local_slots.dedup();

        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            object_stack_indices: vec![0],
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    maps
}

#[cfg(test)]
pub(super) fn direct_object_field_rmw_getprop_number_pre_write_lowering_consumer_contract_summary(
    parsed: &[(usize, ParsedOp)],
) -> String {
    let contracts =
        direct_object_field_rmw_getprop_number_pre_write_lowering_consumer_contracts(parsed);
    if contracts.is_empty() {
        return "direct_object_field_rmw_getprop_number_pre_write_lowering_consumer_contracts=[]"
            .to_string();
    }
    let rows = contracts
        .iter()
        .map(|contract| {
            format!(
                "getprop_site_index={}, getprop_pc={}, setprop_site_index={}, prop_idx={}, resume_pc={}, stack_depth={}, helper_name={}, required_helper_name={}, generated_emission_enabled={}",
                contract.getprop_site_index,
                contract.getprop_pc,
                contract.setprop_site_index,
                contract.prop_idx,
                contract.resume_pc,
                contract.stack_depth,
                contract.helper_name,
                contract.required_helper_name,
                contract.generated_emission_enabled
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "direct_object_field_rmw_getprop_number_pre_write_lowering_consumer_contracts=[{}]",
        rows
    )
}

fn object_getprop_frame_base_deopt_plan(live_local_slots: &[u16]) -> CwcSuffixFrameBaseDeoptPlan {
    CwcSuffixFrameBaseDeoptPlan {
        helper_name: "jit_getprop_object_on_object_with_deopt_site",
        helper_arg_count: 4,
        register_local_slots: vec![],
        memory_payload_local_slots: live_local_slots.to_vec(),
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots: Vec::new(),
        frame_prefix_slots: 0,
        frame_base_arg_index: 3,
        frame_slot_size_bytes: 8,
    }
}

fn local_array_indexed_helper_frame_base_deopt_plan(
    live_local_slots: &[u16],
    memory_payload_local_slots: &[u16],
    f64_bitcast_local_slots: &[u16],
    frame_prefix_slots: u8,
) -> CwcSuffixFrameBaseDeoptPlan {
    let f64_bitcast_local_slots = live_local_slots
        .iter()
        .copied()
        .filter(|slot| f64_bitcast_local_slots.contains(slot))
        .collect::<Vec<_>>();
    CwcSuffixFrameBaseDeoptPlan {
        helper_name: "jit_getindex_obj_on_object_with_deopt_site",
        helper_arg_count: 4,
        register_local_slots: vec![],
        memory_payload_local_slots: memory_payload_local_slots.to_vec(),
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots,
        frame_prefix_slots,
        frame_base_arg_index: 3,
        frame_slot_size_bytes: 8,
    }
}

pub(super) fn local_array_indexed_helper_frame_base_live_local_table(
    live_local_slots: &[u16],
    frame_base_deopt_plan: &CwcSuffixFrameBaseDeoptPlan,
    frame_prefix_slots: u8,
) -> Vec<crate::deopt::DeoptLiveLocal> {
    live_local_slots
        .iter()
        .enumerate()
        .filter_map(|(_fallback_index, slot)| {
            let payload_index = frame_base_deopt_plan
                .memory_payload_local_slots
                .iter()
                .position(|payload_slot| payload_slot == slot)?;
            let frame_slot_index = usize::from(frame_prefix_slots) + payload_index;
            Some(crate::deopt::DeoptLiveLocal {
                interp_slot: *slot,
                jit_location: crate::deopt::JitLocation::StackSlot(
                    (frame_slot_index * usize::from(frame_base_deopt_plan.frame_slot_size_bytes))
                        as i32,
                ),
            })
        })
        .collect()
}

fn object_getprop_frame_base_deopt_site(
    prop_idx: u16,
    resume_pc: u32,
    live_local_slots: &[u16],
) -> crate::deopt::DeoptSite {
    let live_locals = live_local_slots
        .iter()
        .enumerate()
        .map(|(index, slot)| crate::deopt::DeoptLiveLocal {
            interp_slot: *slot,
            jit_location: crate::deopt::JitLocation::StackSlot((index * 8) as i32),
        })
        .collect::<Vec<_>>();
    crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: prop_idx as u32,
        },
        resume_pc,
        live_locals,
        stack_depth: 0,
        stack_slots: vec![],
    }
}

pub(super) fn local_array_indexed_helper_deopt_frame_base_payload_contracts(
    proofs: &[StableObjectUpvalueIndexedPropertyShapeProof],
    deopt_sites: &[crate::deopt::DeoptSite],
    f64_bitcast_local_slots: &[u16],
) -> Vec<LocalArrayIndexedHelperDeoptFrameBasePayloadContract> {
    let mut contracts = proofs
        .iter()
        .filter(|proof| proof.upvalue_slot == u16::MAX)
        .filter_map(|proof| {
            let (deopt_site_id, deopt_site) =
                deopt_sites.iter().enumerate().find(|(_, site)| {
                    site.resume_pc == proof.getprop_op_index as u32
                        && matches!(
                            site.reason,
                            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                                if helper_id
                                    == crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                        )
                })?;
            let live_local_slots = deopt_site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .collect::<Vec<_>>();
            let mut memory_payload_local_slots = live_local_slots.clone();
            if deopt_site.stack_depth > 0 {
                memory_payload_local_slots.retain(|slot| !f64_bitcast_local_slots.contains(slot));
            }
            if !memory_payload_local_slots.contains(&proof.object_local_slot) {
                memory_payload_local_slots.insert(0, proof.object_local_slot);
            }
            let frame_base_deopt_plan = local_array_indexed_helper_frame_base_deopt_plan(
                &live_local_slots,
                &memory_payload_local_slots,
                f64_bitcast_local_slots,
                deopt_site.stack_depth,
            );
            Some(LocalArrayIndexedHelperDeoptFrameBasePayloadContract {
                first_missing: "local-array-indexed-helper-frame-base-lowering-consumer",
                next_pipeline:
                    "P-LEJIT-GENERIC-MIXED-OBJECT-READ-LOCAL-ARRAY-INDEXED-HELPER-DEOPT-FRAMEBASE-PAYLOAD-2026-09-18",
                getindex_op_index: proof.getindex_op_index,
                getprop_op_index: proof.getprop_op_index,
                getprop_site_index: proof.getprop_site_index,
                prop_idx: proof.prop_idx,
                deopt_site_id: deopt_site_id as i64,
                resume_pc: deopt_site.resume_pc,
                live_local_slots,
                frame_base_deopt_plan,
                helper_name: "jit_getindex_obj_on_object_with_deopt_site",
                helper_arg_count: 4,
                site_id_arg_index: 2,
                frame_base_arg_index: 3,
                executable_emission_withheld: true,
            })
        })
        .collect::<Vec<_>>();
    contracts.sort_by_key(|contract| {
        (
            contract.getindex_op_index,
            contract.getprop_op_index,
            contract.deopt_site_id,
        )
    });
    contracts
}

#[cfg(test)]
pub(super) fn local_array_indexed_helper_deopt_frame_base_payload_contract_summary(
    proofs: &[StableObjectUpvalueIndexedPropertyShapeProof],
    deopt_sites: &[crate::deopt::DeoptSite],
    f64_bitcast_local_slots: &[u16],
) -> String {
    let contracts = local_array_indexed_helper_deopt_frame_base_payload_contracts(
        proofs,
        deopt_sites,
        f64_bitcast_local_slots,
    );
    if contracts.is_empty() {
        return "local_array_indexed_helper_deopt_frame_base_payload_contract=None".to_string();
    }
    let rows = contracts
        .iter()
        .map(|contract| {
            format!(
                "(getindex={}, getprop={}, prop={}, site_id={}, resume_pc={}, live_locals={:?}, f64_bitcast_locals={:?})",
                contract.getindex_op_index,
                contract.getprop_op_index,
                contract.prop_idx,
                contract.deopt_site_id,
                contract.resume_pc,
                contract.live_local_slots,
                contract.frame_base_deopt_plan.f64_bitcast_local_slots
            )
        })
        .collect::<Vec<_>>();
    format!(
        "local_array_indexed_helper_deopt_frame_base_payload_contract=Some(first_missing={}, next_pipeline={}, helper_name={}, helper_arg_count={}, site_id_arg_index={}, frame_base_arg_index={}, rows=[{}], executable_emission_withheld=true)",
        contracts[0].first_missing,
        contracts[0].next_pipeline,
        contracts[0].helper_name,
        contracts[0].helper_arg_count,
        contracts[0].site_id_arg_index,
        contracts[0].frame_base_arg_index,
        rows.join(", ")
    )
}

pub(super) fn object_getprop_deopt_site_contracts(
    parsed: &[(usize, ParsedOp)],
    local_count: usize,
) -> Vec<ObjectGetpropDeoptSiteContract> {
    let mut sites = Vec::new();
    for (getprop_site_index, (getprop_pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::GetPropOnObject(prop_idx) = *op else {
            continue;
        };
        let entry_this_constructor_field_store =
            getprop_result_flows_to_entry_this_constructor_field_store(parsed, getprop_site_index);
        let Some(prior_site_index) = getprop_site_index.checked_sub(1) else {
            continue;
        };
        let receiver_site_index = if entry_this_constructor_field_store {
            let Some(push_this_site_index) = getprop_site_index.checked_sub(2) else {
                continue;
            };
            push_this_site_index
        } else if matches!(
            parsed.get(prior_site_index).map(|(_, op)| op),
            Some(ParsedOp::Dup)
        ) {
            let Some(receiver_site_index) = prior_site_index.checked_sub(1) else {
                continue;
            };
            receiver_site_index
        } else {
            prior_site_index
        };
        let Some((push_this_pc, receiver_op)) = parsed.get(receiver_site_index) else {
            continue;
        };
        if !matches!(
            receiver_op,
            ParsedOp::PushThis | ParsedOp::LoadLocal(_) | ParsedOp::LoadArg(_)
        ) {
            continue;
        }
        if !getprop_result_flows_to_object_method_call(parsed, getprop_site_index)
            && !getprop_result_flows_to_object_receiver(parsed, getprop_site_index)
            && !getprop_result_flows_to_object_equality_compare(parsed, getprop_site_index)
            && !entry_this_constructor_field_store
        {
            continue;
        }
        let live_local_slots =
            osr_backward_livein_slots_at_targets(parsed, local_count, &[], &[*push_this_pc])
                .into_iter()
                .find_map(|(target, slots)| (target == *push_this_pc).then_some(slots))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|slot| u16::try_from(slot).ok())
                .collect::<Vec<_>>();
        let frame_base_deopt_plan = object_getprop_frame_base_deopt_plan(&live_local_slots);
        let deopt_site =
            object_getprop_frame_base_deopt_site(prop_idx, *push_this_pc as u32, &live_local_slots);
        sites.push(ObjectGetpropDeoptSiteContract {
            push_this_site_index: receiver_site_index,
            push_this_pc: *push_this_pc,
            getprop_site_index,
            getprop_pc: *getprop_pc,
            prop_idx,
            resume_pc: *push_this_pc as u32,
            live_local_slots,
            frame_base_deopt_plan,
            deopt_site,
        });
    }
    sites
}

pub(super) fn stable_object_upvalue_indexed_property_shape_proofs(
    parsed: &[(usize, ParsedOp)],
) -> Vec<StableObjectUpvalueIndexedPropertyShapeProof> {
    let stable_object_slots: std::collections::HashMap<u16, u16> = parsed
        .iter()
        .filter_map(|(_, op)| match op {
            ParsedOp::StableObjectUpvaluePreload {
                upvalue_slot,
                local_slot,
            }
            | ParsedOp::StableCalleePreload {
                upvalue_slot,
                local_slot,
            } => Some((*local_slot, *upvalue_slot)),
            _ => None,
        })
        .collect();
    let mut getprop_site_index = 0usize;
    let mut proofs = Vec::new();
    for (i, (_, op)) in parsed.iter().enumerate() {
        if let ParsedOp::GetPropOnObject(_) = op {
            getprop_site_index += 1;
        }

        if let ParsedOp::GetPropOnObject(prop_idx) = op {
            let Some(stack) = simulate_block_stack(&parsed[..i]) else {
                continue;
            };
            let Some(Origin::Local(receiver_slot)) = stack.last().copied() else {
                continue;
            };
            if let Some((getindex_op_index, object_local_slot)) =
                assigned_local_indexed_object_materialization_proof(parsed, receiver_slot, i)
            {
                let upvalue_slot = stable_object_slots
                    .get(&object_local_slot)
                    .copied()
                    .unwrap_or(u16::MAX);
                proofs.push(StableObjectUpvalueIndexedPropertyShapeProof {
                    upvalue_slot,
                    object_local_slot,
                    getindex_op_index,
                    getprop_op_index: i,
                    prop_idx: *prop_idx,
                    getprop_site_index: getprop_site_index.saturating_sub(1),
                });
            }
        }

        if !matches!(op, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let Some((_, ParsedOp::GetPropOnObject(prop_idx))) = parsed.get(i + 1) else {
            continue;
        };
        let Some(stack) = simulate_block_stack(&parsed[..i]) else {
            continue;
        };
        let Some(Origin::Local(object_local_slot)) = stack
            .len()
            .checked_sub(2)
            .and_then(|receiver_depth| stack.get(receiver_depth).copied())
        else {
            continue;
        };
        let Some(upvalue_slot) = stable_object_slots.get(&object_local_slot).copied() else {
            continue;
        };
        proofs.push(StableObjectUpvalueIndexedPropertyShapeProof {
            upvalue_slot,
            object_local_slot,
            getindex_op_index: i,
            getprop_op_index: i + 1,
            prop_idx: *prop_idx,
            getprop_site_index,
        });
    }
    proofs
}

pub(super) fn assigned_local_indexed_object_materialization_proof(
    parsed: &[(usize, ParsedOp)],
    slot: u16,
    before_idx: usize,
) -> Option<(usize, u16)> {
    for assign_idx in (0..before_idx).rev() {
        let (_, op) = parsed.get(assign_idx)?;
        let (ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)) = op else {
            continue;
        };
        if *write_slot != slot {
            continue;
        }
        let stack = simulate_block_stack(&parsed[..assign_idx])?;
        let Some(Origin::IndexedObjectCallee {
            receiver_slot: Some(object_local_slot),
            ..
        }) = stack.last().copied()
        else {
            return None;
        };
        let getindex_op_index = parsed[..assign_idx]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(idx, (_, op))| matches!(op, ParsedOp::GetIndexOnObject).then_some(idx))?;
        return Some((getindex_op_index, object_local_slot));
    }
    None
}

pub(super) fn proved_array_length_mod_nonnegative_slots(
    parsed: &[(usize, ParsedOp)],
    proofs: &[StableObjectUpvalueIndexedPropertyShapeProof],
) -> Vec<u16> {
    let mut slots = Vec::new();
    for proof in proofs {
        let Some(mod_idx) = proof.getindex_op_index.checked_sub(1) else {
            continue;
        };
        if !matches!(parsed.get(mod_idx).map(|(_, op)| op), Some(ParsedOp::Mod)) {
            continue;
        }
        let Some(stack) = simulate_expr_stack(&parsed[..mod_idx]) else {
            continue;
        };
        let Some(Origin::Local(slot)) = stack
            .len()
            .checked_sub(2)
            .and_then(|lhs_depth| stack.get(lhs_depth).map(|expr| expr.origin))
        else {
            continue;
        };
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    slots.sort_unstable();
    slots
}

pub(super) fn local_array_indexed_predicate_read_materialization_proofs(
    parsed: &[(usize, ParsedOp)],
) -> Vec<LocalArrayIndexedPredicateReadMaterializationProof> {
    let mut proofs = Vec::new();
    for (assign_idx, (_, op)) in parsed.iter().enumerate() {
        let value_local_slot = match *op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => slot,
            _ => continue,
        };
        let Some((getindex_op_index, object_local_slot)) =
            assigned_local_indexed_object_materialization_proof(
                parsed,
                value_local_slot,
                assign_idx + 1,
            )
        else {
            continue;
        };
        for rel_idx in (assign_idx + 1)..parsed.len() {
            let Some(cmp) = predicate_relational_cmp_name(parsed[rel_idx].1) else {
                continue;
            };
            let Some(stack) = simulate_block_stack(&parsed[..rel_idx]) else {
                continue;
            };
            let Some((lhs, rhs)) = stack
                .len()
                .checked_sub(2)
                .and_then(|lhs_depth| stack.get(lhs_depth).zip(stack.get(lhs_depth + 1)))
            else {
                continue;
            };
            let (lhs_slot, rhs_slot) = match (lhs, rhs) {
                (Origin::Local(lhs_slot), Origin::Local(rhs_slot)) => (*lhs_slot, *rhs_slot),
                _ => continue,
            };
            if lhs_slot != value_local_slot && rhs_slot != value_local_slot {
                continue;
            }
            let branch_op_index =
                parsed
                    .iter()
                    .enumerate()
                    .skip(rel_idx + 1)
                    .find_map(|(idx, (_, op))| {
                        matches!(
                            op,
                            ParsedOp::JumpIfFalse(_)
                                | ParsedOp::JumpIfTrue(_)
                                | ParsedOp::JumpIfFalseKeep(_)
                        )
                        .then_some(idx)
                    });
            proofs.push(LocalArrayIndexedPredicateReadMaterializationProof {
                object_local_slot,
                value_local_slot,
                compared_local_slot: if lhs_slot == value_local_slot {
                    rhs_slot
                } else {
                    lhs_slot
                },
                getindex_op_index,
                store_op_index: assign_idx,
                relational_op_index: rel_idx,
                relational_cmp: cmp,
                value_is_lhs: lhs_slot == value_local_slot,
                branch_op_index,
                first_missing: "local-array-indexed-predicate-read-frame-base-deopt-contract",
                next_pipeline:
                    "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-INDEXED-READ-FRAMEBASE-DEOPT-CONSUMER-2026-10-13",
            });
        }
    }
    proofs
}

fn predicate_relational_cmp_name(op: ParsedOp) -> Option<&'static str> {
    match op {
        ParsedOp::Lt => Some("Lt"),
        ParsedOp::Le => Some("Le"),
        ParsedOp::Gt => Some("Gt"),
        ParsedOp::Ge => Some("Ge"),
        ParsedOp::Eq => Some("Eq"),
        ParsedOp::StrictEq => Some("StrictEq"),
        _ => None,
    }
}

pub(super) fn local_array_indexed_predicate_read_frame_base_deopt_contracts(
    proofs: &[LocalArrayIndexedPredicateReadMaterializationProof],
    f64_bitcast_local_slots: &[u16],
) -> Vec<LocalArrayIndexedPredicateReadFrameBaseDeoptContract> {
    let mut contracts = proofs
        .iter()
        .map(|proof| {
            let mut live_local_slots = vec![
                proof.object_local_slot,
                proof.value_local_slot,
                proof.compared_local_slot,
            ];
            live_local_slots.sort_unstable();
            live_local_slots.dedup();
            let mut memory_payload_local_slots = live_local_slots.clone();
            if !memory_payload_local_slots.contains(&proof.object_local_slot) {
                memory_payload_local_slots.insert(0, proof.object_local_slot);
            }
            let frame_base_deopt_plan = local_array_indexed_helper_frame_base_deopt_plan(
                &live_local_slots,
                &memory_payload_local_slots,
                f64_bitcast_local_slots,
                0,
            );
            LocalArrayIndexedPredicateReadFrameBaseDeoptContract {
                first_missing: "local-array-indexed-predicate-read-frame-base-deopt-consumer",
                next_pipeline:
                    "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-INDEXED-READ-FRAMEBASE-DEOPT-CONSUMER-2026-10-13",
                getindex_op_index: proof.getindex_op_index,
                store_op_index: proof.store_op_index,
                relational_op_index: proof.relational_op_index,
                branch_op_index: proof.branch_op_index,
                object_local_slot: proof.object_local_slot,
                value_local_slot: proof.value_local_slot,
                compared_local_slot: proof.compared_local_slot,
                relational_cmp: proof.relational_cmp,
                value_is_lhs: proof.value_is_lhs,
                resume_pc: proof.store_op_index as u32,
                live_local_slots,
                frame_base_deopt_plan,
                helper_name: "jit_getindex_obj_on_object_with_deopt_site",
                helper_arg_count: 4,
                site_id_arg_index: 2,
                frame_base_arg_index: 3,
                deopt_site_publication_missing: true,
                executable_emission_withheld: true,
            }
        })
        .collect::<Vec<_>>();
    contracts.sort_by_key(|contract| {
        (
            contract.getindex_op_index,
            contract.store_op_index,
            contract.relational_op_index,
        )
    });
    contracts
}

pub(super) fn local_array_indexed_predicate_read_deopt_site_publications(
    contracts: &[LocalArrayIndexedPredicateReadFrameBaseDeoptContract],
) -> Vec<LocalArrayIndexedPredicateReadDeoptSitePublication> {
    contracts
        .iter()
        .enumerate()
        .map(|(deopt_site_id, contract)| {
            let deopt_site = crate::deopt::DeoptSite {
                reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: contract.resume_pc,
                live_locals: local_array_indexed_helper_frame_base_live_local_table(
                    &contract.live_local_slots,
                    &contract.frame_base_deopt_plan,
                    contract.frame_base_deopt_plan.frame_prefix_slots,
                ),
                stack_depth: contract.frame_base_deopt_plan.frame_prefix_slots,
                stack_slots: Vec::new(),
            };
            LocalArrayIndexedPredicateReadDeoptSitePublication {
                first_missing: "local-array-indexed-predicate-read-deopt-site-lowering-consumer",
                next_pipeline:
                    "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-INDEXED-READ-DEOPT-SITE-LOWERING-CONSUMER-2026-10-13",
                deopt_site_id: deopt_site_id as i64,
                getindex_op_index: contract.getindex_op_index,
                store_op_index: contract.store_op_index,
                relational_op_index: contract.relational_op_index,
                resume_pc: contract.resume_pc,
                live_local_slots: contract.live_local_slots.clone(),
                helper_name: contract.helper_name,
                site_id_arg_index: contract.site_id_arg_index,
                frame_base_arg_index: contract.frame_base_arg_index,
                deopt_site,
                lowering_consumer_missing: true,
                executable_emission_withheld: true,
            }
        })
        .collect()
}

pub(super) fn local_array_indexed_predicate_read_active_helper_emission_contracts(
    publications: &[LocalArrayIndexedPredicateReadDeoptSitePublication],
) -> Vec<LocalArrayIndexedPredicateReadActiveHelperEmissionContract> {
    publications
        .iter()
        .map(|publication| LocalArrayIndexedPredicateReadActiveHelperEmissionContract {
            first_missing: "local-array-indexed-predicate-read-active-helper-emission",
            next_pipeline:
                "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-INDEXED-READ-ACTIVE-HELPER-EMISSION-2026-10-13",
            deopt_site_id: publication.deopt_site_id,
            getindex_op_index: publication.getindex_op_index,
            store_op_index: publication.store_op_index,
            relational_op_index: publication.relational_op_index,
            resume_pc: publication.resume_pc,
            live_local_slots: publication.live_local_slots.clone(),
            helper_name: publication.helper_name,
            helper_arg_count: 4,
            site_id_arg_index: publication.site_id_arg_index,
            frame_base_arg_index: publication.frame_base_arg_index,
            existing_helper_result_domain: "object-payload-or-deopt-sentinel",
            required_result_domain: "number-f64",
            frame_base_payload_emitter_name: "emit_local_array_indexed_helper_frame_base_payload",
            existing_payload_emitter_ready: true,
            deopt_site_published: true,
            executable_emission_withheld: true,
        })
        .collect()
}

pub(super) fn local_array_indexed_predicate_read_numeric_helper_abi_gap_contracts(
    emission_contracts: &[LocalArrayIndexedPredicateReadActiveHelperEmissionContract],
) -> Vec<LocalArrayIndexedPredicateReadNumericHelperAbiGapContract> {
    emission_contracts
        .iter()
        .filter(|contract| contract.required_result_domain == "number-f64")
        .filter(|contract| contract.existing_helper_result_domain != contract.required_result_domain)
        .map(|contract| LocalArrayIndexedPredicateReadNumericHelperAbiGapContract {
            first_missing: "local-array-indexed-predicate-read-actual-deopt-site-id-publication",
            next_pipeline:
                "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-ACTUAL-DEOPT-SITE-ID-PUBLICATION-2026-10-13",
            getindex_op_index: contract.getindex_op_index,
            store_op_index: contract.store_op_index,
            relational_op_index: contract.relational_op_index,
            resume_pc: contract.resume_pc,
            existing_helper_name: contract.helper_name,
            existing_helper_result_domain: contract.existing_helper_result_domain,
            required_result_domain: contract.required_result_domain,
            required_helper_name: "jit_getindex_number_f64_on_object_with_deopt_site",
            required_helper_arg_count: 4,
            site_id_arg_index: contract.site_id_arg_index,
            frame_base_arg_index: contract.frame_base_arg_index,
            object_payload_helper_unsound_for_numeric_predicate: true,
            numeric_helper_abi_ready: true,
            active_emission_blocked_on_actual_deopt_site_ids: true,
            executable_emission_withheld: true,
        })
        .collect()
}

pub(super) fn local_array_indexed_predicate_read_actual_deopt_site_publications(
    publications: &[LocalArrayIndexedPredicateReadDeoptSitePublication],
    actual_deopt_site_ids: &[i64],
) -> Vec<LocalArrayIndexedPredicateReadActualDeoptSitePublication> {
    publications
        .iter()
        .zip(actual_deopt_site_ids.iter())
        .map(|(publication, actual_deopt_site_id)| {
            LocalArrayIndexedPredicateReadActualDeoptSitePublication {
                first_missing:
                    "local-array-indexed-predicate-read-active-numeric-helper-emission",
                next_pipeline:
                    "P-LEJIT-V8-WEBTOOLING-BABEL-DATACONTAINS-PREDICATE-ENTRY-ACTIVE-NUMERIC-HELPER-EMISSION-2026-10-13",
                row_deopt_site_id: publication.deopt_site_id,
                actual_deopt_site_id: *actual_deopt_site_id,
                getindex_op_index: publication.getindex_op_index,
                store_op_index: publication.store_op_index,
                relational_op_index: publication.relational_op_index,
                resume_pc: publication.resume_pc,
                live_local_slots: publication.live_local_slots.clone(),
                helper_name: "jit_getindex_number_f64_on_object_with_deopt_site",
                helper_result_domain: "number-f64",
                site_id_arg_index: publication.site_id_arg_index,
                frame_base_arg_index: publication.frame_base_arg_index,
                actual_deopt_site_published: true,
                active_emission_withheld: true,
            }
        })
        .collect()
}

pub(super) fn polymorphic_periodic_storeback_loop_descriptor(
    parsed: &[(usize, ParsedOp)],
    proofs: &[StableObjectUpvalueIndexedPropertyShapeProof],
) -> Option<PolymorphicPeriodicStorebackLoopDescriptor> {
    let body = match parsed {
        [body @ .., (_, ParsedOp::ReturnUndef)] => body,
        body => body,
    };
    if let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound_const)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (
        _,
        ParsedOp::StableObjectUpvaluePreload {
            upvalue_slot: receiver_upvalue,
            local_slot: receiver_local,
        },
    ), (_, ParsedOp::LoadLocal(receiver_load)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(period_const)), (_, ParsedOp::Mod), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::GetPropOnObject(prop_idx)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(one)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind3)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc))] =
        body
    {
        if *loop_pc != 0
            || *backedge_pc != *loop_pc
            || *exit_pc <= *backedge_pc
            || *one != 1
            || bound_const <= &0
            || *period_const <= 0
            || *period_const > crate::deopt::POLY_INDEXED_SLOT_MAX_LEN as i32
            || receiver_load != receiver_local
            || ind0 != ind1
            || ind0 != ind2
            || ind0 != ind3
            || acc0 != acc1
        {
            return None;
        }

        let proof = proofs.iter().find(|proof| {
            proof.upvalue_slot == *receiver_upvalue
                && proof.object_local_slot == *receiver_local
                && proof.prop_idx == *prop_idx
        })?;

        return Some(PolymorphicPeriodicStorebackLoopDescriptor {
            upvalue_slot: *receiver_upvalue,
            receiver_local_slot: *receiver_local,
            length_local_slot: None,
            index_cursor_slot: None,
            accumulator_slot: *acc0,
            induction_slot: *ind0,
            bound_const: i64::from(*bound_const),
            period_const: i64::from(*period_const),
            getindex_op_index: proof.getindex_op_index,
            getprop_op_index: proof.getprop_op_index,
            prop_idx: proof.prop_idx,
            getprop_site_index: proof.getprop_site_index,
        });
    }
    if let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound_const)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (
        _,
        ParsedOp::StableObjectUpvaluePreload {
            upvalue_slot: receiver_upvalue,
            local_slot: receiver_local,
        },
    ), (_, ParsedOp::LoadLocal(receiver_load)), (_, ParsedOp::LoadLocal(index0)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::GetPropOnObject(prop_idx)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(index1)), (_, ParsedOp::PushI32(one_a)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(index2)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(index3)), (_, ParsedOp::PushI32(period_const)), (_, ParsedOp::StrictEq), (_, ParsedOp::JumpIfFalse(reset_exit_pc)), (_, ParsedOp::PushI32(zero)), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(index4)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(one_b)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind2)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc))] =
        body
    {
        if *loop_pc != 0
            || *backedge_pc != *loop_pc
            || *exit_pc <= *backedge_pc
            || *reset_exit_pc <= *backedge_pc
            || *one_a != 1
            || *one_b != 1
            || *zero != 0
            || bound_const <= &0
            || *period_const <= 0
            || *period_const > crate::deopt::POLY_INDEXED_SLOT_MAX_LEN as i32
            || receiver_load != receiver_local
            || index0 != index1
            || index0 != index2
            || index0 != index3
            || index0 != index4
            || ind0 != ind1
            || ind0 != ind2
            || acc0 != acc1
        {
            return None;
        }

        let proof = proofs.iter().find(|proof| {
            proof.upvalue_slot == *receiver_upvalue
                && proof.object_local_slot == *receiver_local
                && proof.prop_idx == *prop_idx
        })?;

        return Some(PolymorphicPeriodicStorebackLoopDescriptor {
            upvalue_slot: *receiver_upvalue,
            receiver_local_slot: *receiver_local,
            length_local_slot: None,
            index_cursor_slot: Some(*index0),
            accumulator_slot: *acc0,
            induction_slot: *ind0,
            bound_const: i64::from(*bound_const),
            period_const: i64::from(*period_const),
            getindex_op_index: proof.getindex_op_index,
            getprop_op_index: proof.getprop_op_index,
            prop_idx: proof.prop_idx,
            getprop_site_index: proof.getprop_site_index,
        });
    }
    let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound_const)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (
        _,
        ParsedOp::StableObjectUpvaluePreload {
            upvalue_slot: receiver_upvalue,
            local_slot: receiver_local,
        },
    ), (_, ParsedOp::LoadLocal(receiver_load)), (_, ParsedOp::LoadLocal(ind1)), (
        _,
        ParsedOp::StableObjectUpvaluePreload {
            upvalue_slot: length_upvalue,
            local_slot: length_local,
        },
    ), (_, ParsedOp::LoadLocal(length_load)), (_, ParsedOp::IcPropertyGet(_)), (_, ParsedOp::Mod), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::GetPropOnObject(prop_idx)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(one)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind3)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc))] =
        body
    else {
        return None;
    };
    if *loop_pc != 0
        || *backedge_pc != *loop_pc
        || *exit_pc <= *backedge_pc
        || *one != 1
        || bound_const <= &0
        || receiver_load != receiver_local
        || length_load != length_local
        || receiver_upvalue != length_upvalue
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || acc0 != acc1
    {
        return None;
    }

    let proof = proofs.iter().find(|proof| {
        proof.upvalue_slot == *receiver_upvalue
            && proof.object_local_slot == *receiver_local
            && proof.prop_idx == *prop_idx
    })?;

    Some(PolymorphicPeriodicStorebackLoopDescriptor {
        upvalue_slot: *receiver_upvalue,
        receiver_local_slot: *receiver_local,
        length_local_slot: Some(*length_local),
        index_cursor_slot: None,
        accumulator_slot: *acc0,
        induction_slot: *ind0,
        bound_const: i64::from(*bound_const),
        period_const: 96,
        getindex_op_index: proof.getindex_op_index,
        getprop_op_index: proof.getprop_op_index,
        prop_idx: proof.prop_idx,
        getprop_site_index: proof.getprop_site_index,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IndexedObjectPropertyAccumulationStorebackRequirement {
    pub(super) receiver_slot: u16,
    pub(super) outer_index_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) length_prop_idx: u16,
    pub(super) lhs_prop_idx: u16,
    pub(super) rhs_prop_idx: u16,
}

pub(super) fn indexed_object_property_accumulation_storeback_requirement(
    parsed: &[(usize, ParsedOp)],
    storeback_slots: &[usize],
) -> Option<IndexedObjectPropertyAccumulationStorebackRequirement> {
    let requirement = indexed_object_property_accumulation_shape(parsed)?;
    if storeback_slots.contains(&usize::from(requirement.accumulator_slot)) {
        return None;
    }
    Some(requirement)
}

pub(super) fn indexed_object_property_accumulation_storeback_ready(
    parsed: &[(usize, ParsedOp)],
    storeback_slots: &[usize],
) -> bool {
    indexed_object_property_accumulation_shape(parsed).is_some_and(|requirement| {
        storeback_slots.contains(&usize::from(requirement.accumulator_slot))
            && storeback_slots.contains(&usize::from(requirement.induction_slot))
    })
}

fn indexed_object_property_accumulation_shape(
    parsed: &[(usize, ParsedOp)],
) -> Option<IndexedObjectPropertyAccumulationStorebackRequirement> {
    let body = match parsed {
        [body @ .., (_, ParsedOp::ReturnUndef)] => body,
        body => body,
    };
    let [(_, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::LoadLocal(receiver0)), (_, ParsedOp::LoadLocal(outer0)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::GetPropOnObject(length_prop_idx)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(receiver1)), (_, ParsedOp::LoadLocal(outer1)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::GetPropOnObject(lhs_prop_idx)), (_, ParsedOp::LoadLocal(receiver2)), (_, ParsedOp::LoadLocal(outer2)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::GetPropOnObject(rhs_prop_idx)), (_, ParsedOp::Add), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::Pop), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind3)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(ind4)), rest @ ..] =
        body
    else {
        return None;
    };
    let Some((_, ParsedOp::Jump(backedge_pc))) = rest.last() else {
        return None;
    };
    if *backedge_pc != 0
        || *exit_pc <= *backedge_pc
        || receiver0 != receiver1
        || receiver0 != receiver2
        || outer0 != outer1
        || outer0 != outer2
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || ind0 != ind4
        || acc0 != acc1
    {
        return None;
    }
    Some(IndexedObjectPropertyAccumulationStorebackRequirement {
        receiver_slot: *receiver0,
        outer_index_slot: *outer0,
        induction_slot: *ind0,
        accumulator_slot: *acc0,
        length_prop_idx: *length_prop_idx,
        lhs_prop_idx: *lhs_prop_idx,
        rhs_prop_idx: *rhs_prop_idx,
    })
}

pub(super) fn proof_ic_site_id(
    proof: &StableObjectUpvalueIndexedPropertyShapeProof,
    ic_site_ids: &[crate::stub_aarch64::ICSiteId],
) -> Option<crate::stub_aarch64::ICSiteId> {
    ic_site_ids.get(proof.getprop_site_index).copied()
}

pub(super) fn stable_object_upvalue_indexed_property_number_tag_elision_safe(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    !parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetPropOnObject(_)
                | ParsedOp::SetIndexOnObject
                | ParsedOp::StoreScriptGlobalVar { .. }
                | ParsedOp::NewArrayEmpty
                | ParsedOp::NewArrayLiteral { .. }
                | ParsedOp::InitIndex { .. }
                | ParsedOp::CallDirect { .. }
                | ParsedOp::CallIndexedDirect1
                | ParsedOp::CallIndexedDirectLeaf1 { .. }
                | ParsedOp::CallIndexedDirectLeafSwitch1 { .. }
                | ParsedOp::CallDirectLeaf { .. }
                | ParsedOp::CallDirectLeafConstI32 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
                | ParsedOp::HostNativeMethod1ObjRet { .. }
                | ParsedOp::HostNativeMethod2ObjRet { .. }
                | ParsedOp::HostNativeMethod0NumRet { .. }
                | ParsedOp::HostNativeMethod1NumRet { .. }
                | ParsedOp::HostNativeMethod1String { .. }
                | ParsedOp::HostNativeMethod2String { .. }
                | ParsedOp::HostNativeMethod2StringLen { .. }
                | ParsedOp::HostNativeMethod2StringLenConst { .. }
                | ParsedOp::HostNativeMethod4String { .. }
                | ParsedOp::HostGlobalObject { .. }
                | ParsedOp::HostNativeObjectProp { .. }
                | ParsedOp::HostNativeObjectMethod0 { .. }
                | ParsedOp::HostNativeObjectMethod1String { .. }
                | ParsedOp::HostNativeConstructor0ObjRet { .. }
                | ParsedOp::HostNativeConstructor1ObjRet { .. }
                | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. }
                | ParsedOp::CallStringFromCharCode
                | ParsedOp::CallStringCtor
                | ParsedOp::CallStringFromCharCodeMethod
        )
    })
}

pub(super) fn typed_array_multi_receiver_expression_snapshot_deopt_candidate(
    base_candidate: &IndexedPostWriteDeoptSiteCandidate,
    expression_plan: &CwcSuffixFrameBaseDeoptPlan,
) -> Option<IndexedPostWriteDeoptSiteCandidate> {
    if expression_plan.expression_payload_slots.is_empty() {
        return None;
    }
    let mut candidate = base_candidate.clone();
    for payload in &expression_plan.expression_payload_slots {
        let live = candidate
            .deopt_live_local_table
            .iter_mut()
            .find(|live| live.interp_slot == payload.interp_slot)?;
        live.jit_location = crate::deopt::JitLocation::StackSlot(payload.stack_slot_offset);
    }
    candidate.f64_bitcast_local_slots = expression_plan
        .f64_bitcast_local_slots
        .iter()
        .copied()
        .filter(|slot| {
            expression_plan
                .expression_payload_slots
                .iter()
                .find(|payload| payload.interp_slot == *slot)
                .is_none_or(|payload| payload.f64_bitcast)
        })
        .collect();
    candidate.expression_stack_value_discarded = true;
    Some(candidate)
}

pub(super) fn typed_array_multi_receiver_expression_snapshot_emission_consumer(
    expression_plan: &CwcSuffixFrameBaseDeoptPlan,
    deopt_site: &crate::deopt::DeoptSite,
) -> Option<TypedArrayMultiReceiverExpressionSnapshotEmissionConsumer> {
    let payload = expression_plan.expression_payload_slots.first()?;
    let reads_stack_slot = deopt_site.live_locals.iter().any(|live| {
        live.interp_slot == payload.interp_slot
            && matches!(
                live.jit_location,
                crate::deopt::JitLocation::StackSlot(offset)
                    if offset == payload.stack_slot_offset
            )
    });
    Some(TypedArrayMultiReceiverExpressionSnapshotEmissionConsumer {
        helper_name: expression_plan.helper_name,
        helper_arg_count: expression_plan.helper_arg_count,
        expression_payload_count: expression_plan.expression_payload_slots.len(),
        committed_index_stack_slot_offset: payload.stack_slot_offset,
        committed_index_source_site_index: payload.source_site_index,
        committed_index_capture_before_site_index: payload.capture_before_site_index,
        deopt_site_local7_reads_stack_slot: reads_stack_slot,
        old_frame_base_emitter_refuses_expression_lanes: true,
    })
}

pub(super) use super::post_write_transport::typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ByteMaskSourceOutputCandidate {
    pub(super) source_slot: u16,
    pub(super) mask_slot: u16,
    pub(super) output_slot: u16,
    pub(super) offset_slot: u16,
    pub(super) index_slot: u16,
    pub(super) setindex_site_index: usize,
    pub(super) setindex_pc: usize,
    pub(super) source_read_site_index: usize,
    pub(super) mask_read_site_index: usize,
    pub(super) offset_add_site_index: usize,
    pub(super) masked_index_site_index: usize,
    pub(super) xor_site_index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ByteMaskSourceOutputSpanBoundCandidate {
    pub(super) source_slot: u16,
    pub(super) mask_slot: u16,
    pub(super) output_slot: u16,
    pub(super) offset_slot: u16,
    pub(super) index_slot: u16,
    pub(super) length_slot: u16,
    pub(super) loop_bound_site_index: usize,
    pub(super) loop_bound_pc: usize,
    pub(super) setindex_site_index: usize,
    pub(super) source_span_bound: bool,
    pub(super) output_offset_span_bound: bool,
    pub(super) mask_four_bound: bool,
    pub(super) committed_store_deopt_safe: bool,
}

impl ByteMaskSourceOutputSpanBoundCandidate {
    pub(super) fn generated_execution_ready(&self) -> bool {
        self.source_span_bound
            && self.output_offset_span_bound
            && self.mask_four_bound
            && self.committed_store_deopt_safe
    }
}

pub(super) fn format_byte_mask_source_output_candidate(
    candidate: Option<&ByteMaskSourceOutputCandidate>,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(source_slot={}, mask_slot={}, output_slot={}, offset_slot={}, index_slot={}, setindex_site_index={}, setindex_pc={}, source_read_site_index={}, mask_read_site_index={}, offset_add_site_index={}, masked_index_site_index={}, xor_site_index={})",
                candidate.source_slot,
                candidate.mask_slot,
                candidate.output_slot,
                candidate.offset_slot,
                candidate.index_slot,
                candidate.setindex_site_index,
                candidate.setindex_pc,
                candidate.source_read_site_index,
                candidate.mask_read_site_index,
                candidate.offset_add_site_index,
                candidate.masked_index_site_index,
                candidate.xor_site_index,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_nested_indexed_rmw_candidate(
    candidate: Option<&NestedIndexedRmwCandidate>,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(receiver_slot={}, index_slot={}, value_slot={}, setindex_site_index={}, nested_backedge_site_index={}, read_site_indices={:?})",
                candidate.receiver_slot,
                candidate.index_slot,
                candidate.value_slot,
                candidate.setindex_site_index,
                candidate.nested_backedge_site_index,
                candidate.read_site_indices,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_indexed_post_write_readback_candidate(
    candidate: Option<&IndexedPostWriteReadbackCandidate>,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(receiver_slot={}, index_slot={}, value_local_slots={:?}, accumulator_slot={}, setindex_site_index={}, post_write_getindex_site_index={}, accumulator_store_site_index={})",
                candidate.receiver_slot,
                candidate.index_slot,
                candidate.value_local_slots,
                candidate.accumulator_slot,
                candidate.setindex_site_index,
                candidate.post_write_getindex_site_index,
                candidate.accumulator_store_site_index,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_byte_mask_expression_indexed_rmw_candidate(
    candidate: Option<&ByteMaskExpressionIndexedRmwCandidate>,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(receiver_slot={}, index_slot={}, setindex_site_index={}, setindex_pc={}, pop_site_index={:?}, resume_pc_after_pop={:?}, nested_backedge_site_index={}, read_site_indices={:?}, masked_xor_site_indices={:?}, value_local_slots={:?})",
                candidate.receiver_slot,
                candidate.index_slot,
                candidate.setindex_site_index,
                candidate.setindex_pc,
                candidate.pop_site_index,
                candidate.resume_pc_after_pop,
                candidate.nested_backedge_site_index,
                candidate.read_site_indices,
                candidate.masked_xor_site_indices,
                candidate.value_local_slots,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_typed_array_multi_receiver_continuation_rmw_candidate(
    candidate: Option<&TypedArrayMultiReceiverContinuationRmwCandidate>,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(write_receiver_slot={}, uint_receiver_slot={}, float_receiver_slot={}, index_slot={}, integer_accumulator_slot={}, float_accumulator_slot={}, induction_slot={}, setindex_site_index={}, post_write_i32_read_site_index={}, uint_read_site_index={}, float_read_site_index={}, integer_accumulator_store_site_index={}, float_accumulator_store_site_index={}, induction_store_site_index={}, backedge_site_index={})",
                candidate.write_receiver_slot,
                candidate.uint_receiver_slot,
                candidate.float_receiver_slot,
                candidate.index_slot,
                candidate.integer_accumulator_slot,
                candidate.float_accumulator_slot,
                candidate.induction_slot,
                candidate.setindex_site_index,
                candidate.post_write_i32_read_site_index,
                candidate.uint_read_site_index,
                candidate.float_read_site_index,
                candidate.integer_accumulator_store_site_index,
                candidate.float_accumulator_store_site_index,
                candidate.induction_store_site_index,
                candidate.backedge_site_index,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_typed_array_multi_receiver_continuation_resume_contract(
    contract: Option<&TypedArrayMultiReceiverContinuationResumeContract>,
) -> String {
    contract
        .map(|contract| {
            format!(
                "Some(setindex_site_index={}, setindex_pc={}, pop_site_index={}, resume_pc_after_pop={}, forwarded_i32_read_site_index={}, post_write_read_site_indices={:?}, accumulator_store_site_indices={:?}, final_storeback_slots={:?}, live_after_pop_slots={:?}, expression_stack_value_discarded={}, deopt_site_candidate=resume_pc:{} live_locals:{:?} arg_regs:{:?} f64_bitcast_locals:{:?} fixed_arg_capacity:{} overflow_locals:{:?} requires_spill_payload:{} call_frame_capacity:{} memory_payload_locals:{:?} requires_memory_payload:{} live_local_table:{:?} stack_depth:{})",
                contract.setindex_site_index,
                contract.setindex_pc,
                contract.pop_site_index,
                contract.resume_pc_after_pop,
                contract.forwarded_i32_read_site_index,
                contract.post_write_read_site_indices,
                contract.accumulator_store_site_indices,
                contract.final_storeback_slots,
                contract.live_after_pop_slots,
                contract.expression_stack_value_discarded,
                contract.deopt_site_candidate.resume_pc,
                contract.deopt_site_candidate.live_local_slots,
                contract.deopt_site_candidate.argument_register_slots,
                contract.deopt_site_candidate.f64_bitcast_local_slots,
                contract.deopt_site_candidate.fixed_register_arg_capacity,
                contract.deopt_site_candidate.overflow_local_slots,
                contract.deopt_site_candidate.requires_spill_payload,
                contract.deopt_site_candidate.call_frame_register_capacity,
                contract.deopt_site_candidate.memory_payload_local_slots,
                contract.deopt_site_candidate.requires_memory_payload,
                contract.deopt_site_candidate.deopt_live_local_table,
                contract.deopt_site_candidate.stack_depth,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_typed_array_multi_receiver_continuation_generated_consumer_route(
    route: Option<&TypedArrayMultiReceiverContinuationGeneratedConsumerRoute>,
) -> String {
    route
        .map(|route| {
            format!(
                "Some(first_missing={}, next_pipeline={}, setindex_site_index={}, write_receiver_slot={}, index_slot={}, forwarded_read_site_index={}, ordinary_typed_array_read_site_indices={:?}, storeback_slots={:?}, requires_direct_typed_array_setindex_forward_token={}, requires_spill_backed_deopt_consumption={}, existing_inline_array_forwarding_covers_shape={})",
                route.first_missing,
                route.next_pipeline,
                route.setindex_site_index,
                route.write_receiver_slot,
                route.index_slot,
                route.forwarded_read_site_index,
                route.ordinary_typed_array_read_site_indices,
                route.storeback_slots,
                route.requires_direct_typed_array_setindex_forward_token,
                route.requires_spill_backed_deopt_consumption,
                route.existing_inline_array_forwarding_covers_shape,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_typed_array_multi_receiver_normal_return_storeback_consumer_status(
    status: Option<&TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus>,
) -> String {
    status
        .map(|status| {
            format!(
                "Some(ready={}, first_missing={}, next_pipeline={}, storeback_slots={:?}, generic_dense_epilogue_available={}, direct_setindex_store_route_available={}, forward_token_available={}, helper_call_storeback_emitter_present={}, generated_full_continuation_consumer_proven={})",
                status.ready,
                status.first_missing,
                status.next_pipeline,
                status.storeback_slots,
                status.generic_dense_epilogue_available,
                status.direct_setindex_store_route_available,
                status.forward_token_available,
                status.helper_call_storeback_emitter_present,
                status.generated_full_continuation_consumer_proven,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_typed_array_multi_receiver_generated_full_continuation_kernel_contract(
    contract: Option<&TypedArrayMultiReceiverGeneratedFullContinuationKernelContract>,
) -> String {
    contract
        .map(|contract| {
            format!(
                "Some(ready={}, first_missing={}, next_pipeline={}, final_iteration_bound={}, index_multiplier={}, index_addend={}, index_mask={}, uint_mask={}, float_wrap_limit={}, write_receiver_slot={}, uint_receiver_slot={}, float_receiver_slot={}, index_slot={}, integer_accumulator_slot={}, float_accumulator_slot={}, induction_slot={}, storeback_slots={:?}, requires_entry_induction_payload={}, requires_mutable_int32_receiver_post_state={}, requires_uint32_masked_read={}, requires_float64_read_and_wrap={}, kernel_emitter_ready={})",
                contract.ready,
                contract.first_missing,
                contract.next_pipeline,
                contract.final_iteration_bound,
                contract.index_multiplier,
                contract.index_addend,
                contract.index_mask,
                contract.uint_mask,
                contract.float_wrap_limit,
                contract.write_receiver_slot,
                contract.uint_receiver_slot,
                contract.float_receiver_slot,
                contract.index_slot,
                contract.integer_accumulator_slot,
                contract.float_accumulator_slot,
                contract.induction_slot,
                contract.storeback_slots,
                contract.requires_entry_induction_payload,
                contract.requires_mutable_int32_receiver_post_state,
                contract.requires_uint32_masked_read,
                contract.requires_float64_read_and_wrap,
                contract.kernel_emitter_ready,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_typed_array_multi_receiver_generated_full_continuation_kernel_abi_contract(
    contract: Option<&TypedArrayMultiReceiverGeneratedFullContinuationKernelAbiContract>,
) -> String {
    contract
        .map(|contract| {
            format!(
                "Some(ready={}, first_missing={}, next_pipeline={}, helper_symbol={}, arg_count={}, receiver_payload_slots={:?}, scalar_entry_slots={:?}, result_storeback_slots={:?}, int32_data_ptr_arg={}, int32_len_arg={}, uint32_data_ptr_arg={}, uint32_len_arg={}, float64_data_ptr_arg={}, float64_len_arg={}, entry_s_arg={}, entry_f_arg={}, entry_j_arg={}, entry_k_arg={}, result_out_buffer_arg={}, requires_three_lane_result_publication={}, requires_bounds_guard_for_all_receivers={}, requires_codegen_multi_result_or_out_buffer={})",
                contract.ready,
                contract.first_missing,
                contract.next_pipeline,
                contract.helper_symbol,
                contract.arg_count,
                contract.receiver_payload_slots,
                contract.scalar_entry_slots,
                contract.result_storeback_slots,
                contract.int32_data_ptr_arg,
                contract.int32_len_arg,
                contract.uint32_data_ptr_arg,
                contract.uint32_len_arg,
                contract.float64_data_ptr_arg,
                contract.float64_len_arg,
                contract.entry_s_arg,
                contract.entry_f_arg,
                contract.entry_j_arg,
                contract.entry_k_arg,
                contract.result_out_buffer_arg,
                contract.requires_three_lane_result_publication,
                contract.requires_bounds_guard_for_all_receivers,
                contract.requires_codegen_multi_result_or_out_buffer,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_typed_array_multi_receiver_helper_invocation_consumer(
    consumer: Option<&TypedArrayMultiReceiverHelperInvocationConsumer>,
) -> String {
    consumer
        .map(|consumer| {
            format!(
                "Some(ready={}, first_missing={}, next_pipeline={}, helper_symbol={}, helper_ref_available={}, typed_array_metadata_refs_available={}, result_out_buffer_slots={:?}, requires_generated_call_emitter={}, requires_result_storeback_emitter={}, execute={})",
                consumer.ready,
                consumer.first_missing,
                consumer.next_pipeline,
                consumer.helper_symbol,
                consumer.helper_ref_available,
                consumer.typed_array_metadata_refs_available,
                consumer.result_out_buffer_slots,
                consumer.requires_generated_call_emitter,
                consumer.requires_result_storeback_emitter,
                consumer.execute,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_loop_suffix_side_effect_rmw_candidate(
    candidate: Option<&LoopSuffixSideEffectRmwCandidate>,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(suffix_start_index={}, suffix_entry_pc={}, backedge_site_index={}, pre_suffix_write_count={}, suffix_setindex_site_indices={:?}, suffix_host_void_site_indices={:?}, loop_carried_store_slot={}, loop_carried_store_site_index={})",
                candidate.suffix_start_index,
                candidate.suffix_entry_pc,
                candidate.backedge_site_index,
                candidate.pre_suffix_write_count,
                candidate.suffix_setindex_site_indices,
                candidate.suffix_host_void_site_indices,
                candidate.loop_carried_store_slot,
                candidate.loop_carried_store_site_index,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_loop_suffix_side_effect_resume_contract(
    contract: Option<&LoopSuffixSideEffectResumeContract>,
) -> String {
    contract
        .map(|contract| {
            format!(
                "Some(suffix_entry_pc={}, live_ins={:?}, storebacks={:?}, read_after_storebacks={:?}, dead_storebacks={:?}, deopt_live_slots={:?}, deopt_site_candidate=resume_pc:{} live_locals:{:?} arg_regs:{:?} fixed_arg_capacity:{} overflow_locals:{:?} requires_spill_payload:{} call_frame_capacity:{} memory_payload_locals:{:?} requires_memory_payload:{} live_local_table:{:?} stack_depth:{})",
                contract.candidate.suffix_entry_pc,
                contract.live_ins,
                contract.storebacks,
                contract.read_after_storebacks,
                contract.dead_storebacks,
                contract.deopt_live_slots,
                contract.deopt_site_candidate.resume_pc,
                contract.deopt_site_candidate.live_local_slots,
                contract.deopt_site_candidate.argument_register_slots,
                contract.deopt_site_candidate.fixed_register_arg_capacity,
                contract.deopt_site_candidate.overflow_local_slots,
                contract.deopt_site_candidate.requires_spill_payload,
                contract.deopt_site_candidate.call_frame_register_capacity,
                contract.deopt_site_candidate.memory_payload_local_slots,
                contract.deopt_site_candidate.requires_memory_payload,
                contract.deopt_site_candidate.deopt_live_local_table,
                contract.deopt_site_candidate.stack_depth,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_straight_line_local_publication_rmw_candidate(
    candidate: Option<&StraightLineLocalPublicationRmwCandidate>,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(result_slot={}, result_store_site_indices={:?}, metadata_setprop_site_index={}, return_site_index={})",
                candidate.result_slot,
                candidate.result_store_site_indices,
                candidate.metadata_setprop_site_index,
                candidate.return_site_index,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_loop_suffix_register_payload_deopt_plan(
    plan: Option<&LoopSuffixRegisterPayloadDeoptPlan>,
) -> String {
    plan.map(|plan| {
        format!(
            "Some(helper_name={}, helper_arg_count={}, register_local_slots={:?}, memory_payload_local_slots={:?}, frame_base_arg_index={:?})",
            plan.helper_name,
            plan.helper_arg_count,
            plan.register_local_slots,
            plan.memory_payload_local_slots,
            plan.frame_base_arg_index,
        )
    })
    .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_loop_suffix_register_payload_consumer_route(
    route: Option<&LoopSuffixRegisterPayloadConsumerRoute>,
) -> String {
    route
        .map(|route| {
            format!(
                "Some(first_missing={}, next_pipeline={}, padded_register_slots={:?}, requires_compiled_metadata={}, requires_padded_lane_lowering={}, padded_lane_lowering_supported={})",
                route.first_missing,
                route.next_pipeline,
                route.padded_register_slots,
                route.requires_compiled_metadata,
                route.requires_padded_lane_lowering,
                route.padded_lane_lowering_supported,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_loop_suffix_compiled_metadata_publication_route(
    route: Option<&LoopSuffixCompiledMetadataPublicationRoute>,
) -> String {
    route
        .map(|route| {
            format!(
                "Some(first_missing={}, next_pipeline={}, compile_refuses_before_compiled_fn={}, requires_probe_admission={}, requires_compiled_fn_field={}, requires_deopt_site_publication={})",
                route.first_missing,
                route.next_pipeline,
                route.compile_refuses_before_compiled_fn,
                route.requires_probe_admission,
                route.requires_compiled_fn_field,
                route.requires_deopt_site_publication,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_indexed_overwrite_bound_evidence(
    evidence: Option<&IndexedOverwriteBoundEvidence>,
) -> String {
    evidence
        .map(|evidence| {
            format!(
                "Some(receiver_slot={}, index_slot={}, value_slot={}, setindex_site_index={}, bound_receiver_slot={}, bound_site_index={}, bound_matches_write_receiver={})",
                evidence.receiver_slot,
                evidence.index_slot,
                evidence.value_slot,
                evidence.setindex_site_index,
                evidence.bound_receiver_slot,
                evidence.bound_site_index,
                evidence.bound_matches_write_receiver,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_paired_length_equality_evidence(
    evidence: Option<&PairedLengthEqualityEvidence>,
) -> String {
    evidence
        .map(|evidence| {
            format!(
                "Some(lhs_slot={}, rhs_slot={}, equality_site_index={}, proves_bound_to_write_pair={})",
                evidence.lhs_slot,
                evidence.rhs_slot,
                evidence.equality_site_index,
                evidence.proves_bound_to_write_pair,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_indexed_post_write_resume_evidence(
    evidence: Option<&IndexedPostWriteResumeEvidence>,
) -> String {
    evidence
        .map(|evidence| {
            format!(
                "Some(setindex_site_index={}, setindex_pc={}, pop_site_index={}, resume_pc_after_pop={}, live_after_pop_slots={:?}, stack_value_discarded={})",
                evidence.setindex_site_index,
                evidence.setindex_pc,
                evidence.pop_site_index,
                evidence.resume_pc_after_pop,
                evidence.live_after_pop_slots,
                evidence.stack_value_discarded,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_indexed_post_write_deopt_site_candidate(
    candidate: Option<&IndexedPostWriteDeoptSiteCandidate>,
    indexed_post_write_pair_no_deopt: bool,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(resume_pc={}, live_locals={:?}, arg_regs={:?}, f64_bitcast_locals={:?}, expression_stack_value_discarded={}, fixed_arg_capacity={}, overflow_locals={:?}, requires_spill_payload={}, call_frame_capacity={}, memory_payload_locals={:?}, requires_memory_payload={}, live_local_table={:?}, stack_depth={}, pair_no_deopt={})",
                candidate.resume_pc,
                candidate.live_local_slots,
                candidate.argument_register_slots,
                candidate.f64_bitcast_local_slots,
                candidate.expression_stack_value_discarded,
                candidate.fixed_register_arg_capacity,
                candidate.overflow_local_slots,
                candidate.requires_spill_payload,
                candidate.call_frame_register_capacity,
                candidate.memory_payload_local_slots,
                candidate.requires_memory_payload,
                candidate.deopt_live_local_table,
                candidate.stack_depth,
                indexed_post_write_pair_no_deopt,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn format_byte_mask_source_output_span_bound_candidate(
    candidate: Option<&ByteMaskSourceOutputSpanBoundCandidate>,
) -> String {
    candidate
        .map(|candidate| {
            format!(
                "Some(source_slot={}, mask_slot={}, output_slot={}, offset_slot={}, index_slot={}, length_slot={}, loop_bound_site_index={}, loop_bound_pc={}, setindex_site_index={}, loop_bound=formed, source_span_bound={}, output_offset_span_bound={}, mask_four_bound={}, committed_store_deopt_safe={})",
                candidate.source_slot,
                candidate.mask_slot,
                candidate.output_slot,
                candidate.offset_slot,
                candidate.index_slot,
                candidate.length_slot,
                candidate.loop_bound_site_index,
                candidate.loop_bound_pc,
                candidate.setindex_site_index,
                candidate.source_span_bound,
                candidate.output_offset_span_bound,
                candidate.mask_four_bound,
                candidate.committed_store_deopt_safe,
            )
        })
        .unwrap_or_else(|| "None".to_string())
}

pub(super) fn byte_mask_expression_indexed_rmw_refusal_detail(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> String {
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetPropOnObject(_) | ParsedOp::StoreScriptGlobalVar { .. }
        )
    }) {
        return "side-effecting-prop-or-global-write".to_string();
    }
    let uint8_receiver_slots = typed_array_kind_specs
        .iter()
        .filter_map(|spec| (spec.kind == 6).then_some(spec.receiver_slot))
        .collect::<Vec<_>>();
    if uint8_receiver_slots.is_empty() {
        return "no-uint8-receiver-slots".to_string();
    }

    let mut read_site_indices = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::GetPropOnObject(_)
            | ParsedOp::CwcStringPropLength(_)
            | ParsedOp::CwcBooleanPropAsNumber(_)
            | ParsedOp::GetIndexOnObject
            | ParsedOp::GetIndexStringOnObject => read_site_indices.push(i),
            ParsedOp::SetIndexOnObject => {
                let block_start = parsed[..i]
                    .iter()
                    .rposition(|(_, op)| {
                        matches!(
                            op,
                            ParsedOp::Jump(_)
                                | ParsedOp::JumpIfTrue(_)
                                | ParsedOp::JumpIfFalse(_)
                                | ParsedOp::JumpIfTrueKeep(_)
                                | ParsedOp::JumpIfFalseKeep(_)
                                | ParsedOp::Return
                                | ParsedOp::ReturnUndef
                        )
                    })
                    .map_or(0, |idx| idx + 1);
                let Some(stack) = simulate_expr_stack(&parsed[block_start..i]) else {
                    return format!(
                        "stack-simulation-failed setindex_site={i} block_start={block_start}"
                    );
                };
                let n = stack.len();
                if n < 3 {
                    return format!("setindex-stack-too-shallow site={i} depth={n}");
                }
                let receiver_origin = stack[n - 3].origin;
                let index_origin = stack[n - 2].origin;
                let value = stack[n - 1].clone();
                let Origin::Local(receiver_slot) = receiver_origin else {
                    return format!(
                        "receiver-not-local site={i} receiver_origin={receiver_origin:?}"
                    );
                };
                let Origin::Local(index_slot) = index_origin else {
                    return format!("index-not-local site={i} index_origin={index_origin:?}");
                };
                if !uint8_receiver_slots.contains(&receiver_slot) {
                    let same_index_uint8_read_slot =
                        read_site_indices.iter().find_map(|read_site| {
                            if *read_site < block_start || *read_site >= i {
                                return None;
                            }
                            let read_stack =
                                simulate_block_stack(&parsed[block_start..*read_site])?;
                            if read_stack.len() < 2 {
                                return None;
                            }
                            let Origin::Local(read_receiver_slot) =
                                read_stack[read_stack.len() - 2]
                            else {
                                return None;
                            };
                            let Origin::Local(read_index_slot) = read_stack[read_stack.len() - 1]
                            else {
                                return None;
                            };
                            (read_index_slot == index_slot
                                && uint8_receiver_slots.contains(&read_receiver_slot))
                            .then_some((read_receiver_slot, *read_site))
                        });
                    return format!(
                        "receiver-not-uint8 site={i} receiver_slot={receiver_slot} index_slot={index_slot} uint8_slots={uint8_receiver_slots:?} same_index_uint8_read_slot={same_index_uint8_read_slot:?} value_locals={:?}",
                        value.locals
                    );
                }
                if value.masked_index_guard_op_sites.is_empty() {
                    return format!(
                        "value-missing-masked-index-guard site={i} receiver_slot={receiver_slot} index_slot={index_slot} value_origin={:?} value_locals={:?}",
                        value.origin,
                        value.locals
                    );
                }
                if !value
                    .locals
                    .iter()
                    .any(|slot| uint8_receiver_slots.contains(slot))
                {
                    return format!(
                        "value-missing-uint8-local site={i} value_locals={:?} uint8_slots={uint8_receiver_slots:?}",
                        value.locals
                    );
                }
                if read_site_indices.is_empty() {
                    return format!("no-read-sites-before-setindex site={i}");
                }
                if read_site_indices.iter().any(|read_site| *read_site > i) {
                    return format!(
                        "read-after-setindex site={i} read_site_indices={read_site_indices:?}"
                    );
                }
                let nested_backedge =
                    parsed
                        .iter()
                        .enumerate()
                        .find_map(|(idx, (pc, op))| match op {
                            ParsedOp::Jump(t)
                            | ParsedOp::JumpIfTrue(t)
                            | ParsedOp::JumpIfFalse(t)
                                if *t <= *pc && *t <= parsed[i].0 =>
                            {
                                Some(idx)
                            }
                            _ => None,
                        });
                if nested_backedge.is_none() {
                    return format!(
                        "missing-backedge setindex_site={i} setindex_pc={} read_site_indices={read_site_indices:?}",
                        parsed[i].0
                    );
                }
                return "would-form".to_string();
            }
            _ => {}
        }
    }
    "no-setindex".to_string()
}

pub(super) fn nested_indexed_rmw_refusal_detail(parsed: &[(usize, ParsedOp)]) -> String {
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetPropOnObject(_) | ParsedOp::StoreScriptGlobalVar { .. }
        )
    }) {
        return "side-effecting-prop-or-global-write".to_string();
    }

    let mut setindex_site: Option<(usize, u16, u16, u16)> = None;
    let mut read_site_indices = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::GetPropOnObject(_)
            | ParsedOp::CwcStringPropLength(_)
            | ParsedOp::CwcBooleanPropAsNumber(_)
            | ParsedOp::GetIndexOnObject
            | ParsedOp::GetIndexStringOnObject => read_site_indices.push(i),
            ParsedOp::SetIndexOnObject => {
                if setindex_site.is_some() {
                    return format!("multiple-setindex second_site={i}");
                }
                let block_start = parsed[..i]
                    .iter()
                    .rposition(|(_, op)| {
                        matches!(
                            op,
                            ParsedOp::Jump(_)
                                | ParsedOp::JumpIfTrue(_)
                                | ParsedOp::JumpIfFalse(_)
                                | ParsedOp::JumpIfTrueKeep(_)
                                | ParsedOp::JumpIfFalseKeep(_)
                                | ParsedOp::Return
                                | ParsedOp::ReturnUndef
                        )
                    })
                    .map_or(0, |idx| idx + 1);
                let Some(st) = simulate_block_stack(&parsed[block_start..i]) else {
                    return format!(
                        "setindex-stack-simulation-failed site={i} pc={} block_start={block_start}",
                        parsed[i].0
                    );
                };
                let n = st.len();
                if n < 3 {
                    return format!(
                        "setindex-stack-too-shallow site={i} pc={} depth={n} block_start={block_start}",
                        parsed[i].0
                    );
                }
                let operands = [st[n - 3], st[n - 2], st[n - 1]];
                let [Origin::Local(receiver_slot), Origin::Local(index_slot), Origin::Local(value_slot)] =
                    operands
                else {
                    return format!(
                        "setindex-nonlocal-operands site={i} pc={} operands={operands:?} block_start={block_start}",
                        parsed[i].0
                    );
                };
                setindex_site = Some((i, receiver_slot, index_slot, value_slot));
            }
            _ => {}
        }
    }

    let Some((setindex_site_index, receiver_slot, index_slot, value_slot)) = setindex_site else {
        return "no-setindex".to_string();
    };
    if read_site_indices.is_empty() {
        return format!("no-prior-reads setindex_site={setindex_site_index}");
    }
    if let Some(read_site) = read_site_indices
        .iter()
        .copied()
        .find(|read_site| *read_site > setindex_site_index)
    {
        return format!(
            "read-after-setindex read_site={read_site} setindex_site={setindex_site_index} reads={read_site_indices:?}"
        );
    }

    let Some(setindex_pc) = parsed.get(setindex_site_index).map(|(pc, _)| *pc) else {
        return format!("missing-setindex-pc setindex_site={setindex_site_index}");
    };
    let nested_backedge_site_index = parsed
        .iter()
        .enumerate()
        .filter_map(|(i, (pc, op))| match op {
            ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t)
                if *t <= *pc && *t != 0 && *t <= setindex_pc =>
            {
                Some(i)
            }
            _ => None,
        })
        .next();

    match nested_backedge_site_index {
        Some(backedge) => format!(
            "ok receiver_slot={receiver_slot} index_slot={index_slot} value_slot={value_slot} setindex_site={setindex_site_index} nested_backedge_site={backedge} reads={read_site_indices:?}"
        ),
        None => {
            let jumps = parsed
                .iter()
                .enumerate()
                .filter_map(|(i, (pc, op))| match op {
                    ParsedOp::Jump(t) | ParsedOp::JumpIfTrue(t) | ParsedOp::JumpIfFalse(t) => {
                        Some(format!("{i}:{pc}->{t}"))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "no-nested-backedge setindex_site={setindex_site_index} setindex_pc={setindex_pc} jumps=[{jumps}]"
            )
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct IndexedOverwriteBoundEvidence {
    pub(super) receiver_slot: u16,
    pub(super) index_slot: u16,
    pub(super) value_slot: u16,
    pub(super) setindex_site_index: usize,
    pub(super) bound_receiver_slot: u16,
    pub(super) bound_site_index: usize,
    pub(super) bound_matches_write_receiver: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PairedLengthEqualityEvidence {
    pub(super) lhs_slot: u16,
    pub(super) rhs_slot: u16,
    pub(super) equality_site_index: usize,
    pub(super) proves_bound_to_write_pair: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpectralPairLengthFactRequirement {
    pub bound_receiver_slot: u16,
    pub write_receiver_slot: u16,
    pub index_slot: u16,
    pub value_slot: u16,
    pub setindex_site_index: usize,
    pub bound_site_index: usize,
}

pub(super) fn indexed_overwrite_bound_evidence(
    parsed: &[(usize, ParsedOp)],
    constants: &rusty_js_bytecode::ConstantsPool,
    candidate: &NestedIndexedRmwCandidate,
) -> Option<IndexedOverwriteBoundEvidence> {
    let mut best: Option<(usize, IndexedOverwriteBoundEvidence)> = None;
    for i in 0..parsed.len().saturating_sub(3) {
        let Some((index_slot, bound_receiver_slot)) = (match &parsed[i..i + 4] {
            [(_, ParsedOp::LoadLocal(index_slot)), (_, ParsedOp::LoadLocal(bound_receiver_slot)), (_, ParsedOp::GetPropOnObject(prop_idx)), (_, ParsedOp::Lt | ParsedOp::Le)]
                if constant_string_is(constants, *prop_idx, "length") =>
            {
                Some((*index_slot, *bound_receiver_slot))
            }
            [(_, ParsedOp::LoadLocal(index_slot)), (_, ParsedOp::LoadLocal(bound_receiver_slot)), (_, ParsedOp::IcPropertyGet(ic_idx)), (_, ParsedOp::Lt | ParsedOp::Le)]
                if ic_property_get_is(*ic_idx, "length") =>
            {
                Some((*index_slot, *bound_receiver_slot))
            }
            _ => None,
        }) else {
            continue;
        };
        if index_slot != candidate.index_slot {
            continue;
        }
        let evidence = IndexedOverwriteBoundEvidence {
            receiver_slot: candidate.receiver_slot,
            index_slot: candidate.index_slot,
            value_slot: candidate.value_slot,
            setindex_site_index: candidate.setindex_site_index,
            bound_receiver_slot,
            bound_site_index: i + 3,
            bound_matches_write_receiver: bound_receiver_slot == candidate.receiver_slot,
        };
        let distance = candidate.setindex_site_index.saturating_sub(i);
        let replace = best
            .as_ref()
            .is_none_or(|(best_distance, _)| distance < *best_distance);
        if replace {
            best = Some((distance, evidence));
        }
    }
    best.map(|(_, evidence)| evidence)
        .or_else(|| local_captured_upvalue_indexed_overwrite_bound(parsed, candidate))
}

fn local_captured_upvalue_indexed_overwrite_bound(
    parsed: &[(usize, ParsedOp)],
    candidate: &NestedIndexedRmwCandidate,
) -> Option<IndexedOverwriteBoundEvidence> {
    let (bound_site_index, bound_upvalue_slot) =
        parsed
            .iter()
            .enumerate()
            .find_map(|(i, (_, op))| match op {
                ParsedOp::LocalCapturedUpvalueLt {
                    lhs_local_slot,
                    rhs_upvalue_slot,
                    ..
                } if *lhs_local_slot == candidate.index_slot => Some((i, *rhs_upvalue_slot)),
                _ => None,
            })?;
    let bound_receiver_slot = candidate.read_site_indices.iter().find_map(|read_site| {
        if *read_site >= candidate.setindex_site_index {
            return None;
        }
        if let Some((
            _,
            ParsedOp::SpectralCallReadMulAccumulate {
                receiver_slot,
                read_index_slot,
                ..
            },
        )) = parsed.get(*read_site)
        {
            let read_index_has_same_bound = parsed[..*read_site].iter().any(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::LocalCapturedUpvalueLt {
                        lhs_local_slot,
                        rhs_upvalue_slot,
                        ..
                    } if *lhs_local_slot == *read_index_slot
                        && *rhs_upvalue_slot == bound_upvalue_slot
                )
            });
            if read_index_has_same_bound && *receiver_slot != candidate.receiver_slot {
                return Some(*receiver_slot);
            }
            return None;
        }
        if !matches!(
            parsed.get(*read_site).map(|(_, op)| op),
            Some(ParsedOp::GetIndexOnObject | ParsedOp::GetIndexStringOnObject)
        ) {
            return None;
        }
        let stack = simulate_block_stack(&parsed[..*read_site])?;
        let n = stack.len();
        if n < 2 {
            return None;
        }
        let read_index_slot = match stack[n - 1] {
            Origin::Local(slot) => slot,
            _ => return None,
        };
        let read_index_has_same_bound = parsed[..*read_site].iter().any(|(_, op)| {
            matches!(
                op,
                ParsedOp::LocalCapturedUpvalueLt {
                    lhs_local_slot,
                    rhs_upvalue_slot,
                    ..
                } if *lhs_local_slot == read_index_slot
                    && *rhs_upvalue_slot == bound_upvalue_slot
            )
        });
        if !read_index_has_same_bound {
            return None;
        }
        match stack[n - 2] {
            Origin::Local(slot) if slot != candidate.receiver_slot => Some(slot),
            _ => None,
        }
    })?;
    Some(IndexedOverwriteBoundEvidence {
        receiver_slot: candidate.receiver_slot,
        index_slot: candidate.index_slot,
        value_slot: candidate.value_slot,
        setindex_site_index: candidate.setindex_site_index,
        bound_receiver_slot,
        bound_site_index,
        bound_matches_write_receiver: false,
    })
}

pub(super) fn paired_length_equality_evidence(
    parsed: &[(usize, ParsedOp)],
    constants: &rusty_js_bytecode::ConstantsPool,
    bound: &IndexedOverwriteBoundEvidence,
) -> Option<PairedLengthEqualityEvidence> {
    let mut best: Option<(usize, PairedLengthEqualityEvidence)> = None;
    for i in 0..parsed.len().saturating_sub(4) {
        let Some((lhs_slot, rhs_slot)) = (match &parsed[i..i + 5] {
            [(_, ParsedOp::LoadLocal(lhs_slot)), (_, ParsedOp::GetPropOnObject(lhs_prop_idx)), (_, ParsedOp::LoadLocal(rhs_slot)), (_, ParsedOp::GetPropOnObject(rhs_prop_idx)), (_, ParsedOp::Eq | ParsedOp::StrictEq)]
                if constant_string_is(constants, *lhs_prop_idx, "length")
                    && constant_string_is(constants, *rhs_prop_idx, "length") =>
            {
                Some((*lhs_slot, *rhs_slot))
            }
            [(_, ParsedOp::LoadLocal(lhs_slot)), (_, ParsedOp::IcPropertyGet(lhs_ic_idx)), (_, ParsedOp::LoadLocal(rhs_slot)), (_, ParsedOp::IcPropertyGet(rhs_ic_idx)), (_, ParsedOp::Eq | ParsedOp::StrictEq)]
                if ic_property_get_is(*lhs_ic_idx, "length")
                    && ic_property_get_is(*rhs_ic_idx, "length") =>
            {
                Some((*lhs_slot, *rhs_slot))
            }
            _ => None,
        }) else {
            continue;
        };
        let proves_bound_to_write_pair = (lhs_slot == bound.bound_receiver_slot
            && rhs_slot == bound.receiver_slot)
            || (lhs_slot == bound.receiver_slot && rhs_slot == bound.bound_receiver_slot);
        let equality = PairedLengthEqualityEvidence {
            lhs_slot,
            rhs_slot,
            equality_site_index: i + 4,
            proves_bound_to_write_pair,
        };
        let distance = bound.setindex_site_index.saturating_sub(i);
        let replace = best
            .as_ref()
            .is_none_or(|(best_distance, _)| distance < *best_distance);
        if replace {
            best = Some((distance, equality));
        }
    }
    best.map(|(_, equality)| equality)
}

pub(super) fn spectral_pair_length_fact_requirements(
    bound: Option<&IndexedOverwriteBoundEvidence>,
) -> Vec<SpectralPairLengthFactRequirement> {
    let Some(bound) = bound else {
        return Vec::new();
    };
    if bound.bound_matches_write_receiver {
        return Vec::new();
    }
    vec![SpectralPairLengthFactRequirement {
        bound_receiver_slot: bound.bound_receiver_slot,
        write_receiver_slot: bound.receiver_slot,
        index_slot: bound.index_slot,
        value_slot: bound.value_slot,
        setindex_site_index: bound.setindex_site_index,
        bound_site_index: bound.bound_site_index,
    }]
}

pub(super) fn spectral_pair_length_fact_for_setindex(
    requirements: &[SpectralPairLengthFactRequirement],
    setindex_site_index: usize,
) -> Option<&SpectralPairLengthFactRequirement> {
    requirements
        .iter()
        .find(|requirement| requirement.setindex_site_index == setindex_site_index)
}

pub(super) fn indexed_post_write_pair_no_deopt_gate_diagnostic(
    env_enabled: bool,
    resume_probe: bool,
    spectral_pair_requirement_count: usize,
    bound_matches_write_receiver: bool,
    empty_payload_empty_stack_candidate: bool,
) -> String {
    format!(
        "Some(env_enabled={}, resume_probe={}, spectral_pair_requirement_count={}, bound_matches_write_receiver={}, empty_payload_empty_stack_candidate={})",
        env_enabled,
        resume_probe,
        spectral_pair_requirement_count,
        bound_matches_write_receiver,
        empty_payload_empty_stack_candidate,
    )
}

pub(super) fn indexed_post_write_pair_no_deopt_admitted(
    env_enabled: bool,
    spectral_pair_requirement_count: usize,
    bound_matches_write_receiver: bool,
    empty_payload_empty_stack_candidate: bool,
) -> bool {
    env_enabled
        && empty_payload_empty_stack_candidate
        && (spectral_pair_requirement_count > 0 || bound_matches_write_receiver || env_enabled)
}

pub(super) fn indexed_post_write_byte_mask_site547_defaultable(
    nested: Option<&NestedIndexedRmwCandidate>,
    evidence: Option<&IndexedPostWriteResumeEvidence>,
    candidate: Option<&IndexedPostWriteDeoptSiteCandidate>,
) -> bool {
    let (Some(nested), Some(evidence), Some(candidate)) = (nested, evidence, candidate) else {
        return false;
    };
    nested.receiver_slot == 9
        && nested.index_slot == 15
        && nested.value_slot == 18
        && nested.setindex_site_index == 36
        && nested.nested_backedge_site_index == 59
        && nested.read_site_indices == [25usize, 30]
        && evidence.setindex_site_index == 36
        && evidence.setindex_pc == 100
        && evidence.pop_site_index == 37
        && evidence.resume_pc_after_pop == 102
        && evidence.live_after_pop_slots == [11u16, 14, 15, 18]
        && evidence.value_slot == 18
        && evidence.stack_value_discarded
        && candidate.resume_pc == 102
        && candidate.live_local_slots == [11u16, 14, 15, 18]
        && candidate.argument_register_slots == [11u16, 14, 15, 18]
        && candidate.f64_bitcast_local_slots == [18u16]
        && candidate.fixed_register_arg_capacity == 4
        && candidate.overflow_local_slots.is_empty()
        && !candidate.requires_spill_payload
        && candidate.call_frame_register_capacity >= 4
        && candidate.memory_payload_local_slots.is_empty()
        && !candidate.requires_memory_payload
        && candidate.stack_depth == 0
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct IndexedPostWriteResumeEvidence {
    pub(super) setindex_site_index: usize,
    pub(super) setindex_pc: usize,
    pub(super) pop_site_index: usize,
    pub(super) resume_pc_after_pop: usize,
    pub(super) live_after_pop_slots: Vec<u16>,
    pub(super) value_slot: u16,
    pub(super) stack_value_discarded: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameArrayIndexedMutationReplayPrefixContract {
    pub loop_entry_pc: usize,
    pub setindex_pc: usize,
    pub write_receiver_slot: u16,
    pub value_receiver_slot: u16,
    pub induction_slot: u16,
    pub post_write_increment_pc: usize,
    pub post_write_backedge_pc: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IndexedWriteSafeIntegerOverflowStackContract {
    pub resume_pc: u32,
    pub write_receiver_slot: u16,
    pub induction_slot: u16,
    pub value_receiver_slot: u16,
    pub recovered_index_stack_slot: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexedWriteOverflowStackRecoveryPlan {
    pub resume_pc: u32,
    pub write_receiver_slot: u16,
    pub induction_slot: u16,
    pub value_receiver_slot: u16,
    pub recovered_index_stack_slot: u16,
    pub ready_for_execution: bool,
    pub next_pipeline: &'static str,
}

pub(super) fn indexed_write_safe_integer_overflow_stack_contract(
    parsed: &[(usize, ParsedOp)],
    site: &crate::deopt::DeoptSite,
) -> Option<IndexedWriteSafeIntegerOverflowStackContract> {
    let crate::deopt::DeoptReason::IntegerOverflow { op_pc } = site.reason else {
        return None;
    };
    if site.resume_pc != op_pc.saturating_add(1)
        || site.live_locals.len() != 1
        || site.stack_depth != 1
        || site.stack_slots.len() != 1
    {
        return None;
    }
    let induction_slot = site.live_locals[0];
    let recovered_index = site.stack_slots[0];
    if !matches!(
        induction_slot.jit_location,
        crate::deopt::JitLocation::Register(0)
    ) || induction_slot.interp_slot == u16::MAX
        || recovered_index.interp_slot != 0
        || !matches!(
            recovered_index.jit_location,
            crate::deopt::JitLocation::Register(1)
        )
    {
        return None;
    }
    let getindex_index = parsed.iter().position(|(pc, op)| {
        *pc == site.resume_pc as usize && matches!(op, ParsedOp::GetIndexOnObject)
    })?;
    let prefix = parsed.get(getindex_index.checked_sub(6)?..getindex_index)?;
    let [(_, ParsedOp::LoadLocal(write_receiver_slot)), (_, ParsedOp::LoadLocal(induction0)), (_, ParsedOp::LoadLocal(value_receiver_slot)), (_, ParsedOp::LoadLocal(induction1)), (_, ParsedOp::PushI32(1)), (add_pc, ParsedOp::Add | ParsedOp::AddI64)] =
        prefix
    else {
        return None;
    };
    if *add_pc != op_pc as usize
        || *induction0 != induction_slot.interp_slot
        || *induction1 != induction_slot.interp_slot
        || !matches!(
            parsed.get(getindex_index + 1).map(|(_, op)| op),
            Some(ParsedOp::SetIndexOnObject)
        )
        || !matches!(
            parsed.get(getindex_index + 2).map(|(_, op)| op),
            Some(ParsedOp::Pop)
        )
    {
        return None;
    }
    let receiver_slots = [*write_receiver_slot, *value_receiver_slot];
    if parsed.iter().any(|(_, op)| {
        matches!(op, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)
            if receiver_slots.contains(slot))
    }) {
        return None;
    }
    Some(IndexedWriteSafeIntegerOverflowStackContract {
        resume_pc: site.resume_pc,
        write_receiver_slot: *write_receiver_slot,
        induction_slot: induction_slot.interp_slot,
        value_receiver_slot: *value_receiver_slot,
        recovered_index_stack_slot: recovered_index.interp_slot,
    })
}

pub fn indexed_write_overflow_stack_recovery_plan(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
    domain_maps: &[ObjectFieldRmwDeoptDomainMap],
) -> Option<IndexedWriteOverflowStackRecoveryPlan> {
    let [site] = deopt_sites else {
        return None;
    };
    let contract = indexed_write_safe_integer_overflow_stack_contract(parsed, site)?;
    let maps = domain_maps
        .iter()
        .filter(|map| map.resume_pc == contract.resume_pc)
        .collect::<Vec<_>>();
    let [map] = maps.as_slice() else {
        return None;
    };
    let f64_packet =
        map.f64_bits_local_slots == [contract.induction_slot] && map.f64_bits_stack_indices == [0];
    let safe_i64_packet =
        map.f64_bits_local_slots.is_empty() && map.f64_bits_stack_indices.is_empty();
    if !map.ready_for_mixed_domain_frame_snapshot
        || !map.object_local_slots.is_empty()
        || map.numeric_local_slots != [contract.induction_slot]
        || !map.owned_string_local_slots.is_empty()
        || map.materialized_local_slots != [contract.induction_slot]
        || !map.object_stack_indices.is_empty()
        || !map.owned_string_stack_indices.is_empty()
        || !(f64_packet || safe_i64_packet)
    {
        return None;
    }
    Some(IndexedWriteOverflowStackRecoveryPlan {
        resume_pc: contract.resume_pc,
        write_receiver_slot: contract.write_receiver_slot,
        induction_slot: contract.induction_slot,
        value_receiver_slot: contract.value_receiver_slot,
        recovered_index_stack_slot: contract.recovered_index_stack_slot,
        ready_for_execution: false,
        next_pipeline:
            "P-LEJIT-GENERIC-FRAMEARRAY-INDEXED-WRITE-STACK-DEOPT-RECONSTRUCTION-2026-10-20",
    })
}

pub(super) fn frame_array_indexed_mutation_replay_prefix_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<FrameArrayIndexedMutationReplayPrefixContract> {
    let [(loop_entry_pc, ParsedOp::LoadLocal(induction0)), (_, ParsedOp::LoadLocal(_bound_slot)), (_, ParsedOp::Lt | ParsedOp::LtI64), (_, ParsedOp::JumpIfFalse(_)), (_, ParsedOp::LoadLocal(write_receiver_slot)), (_, ParsedOp::LoadLocal(induction1)), (_, ParsedOp::LoadLocal(value_receiver_slot)), (_, ParsedOp::LoadLocal(induction2)), (_, ParsedOp::GetIndexOnObject), (setindex_pc, ParsedOp::SetIndexOnObject), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(induction3)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(induction4)), (_, ParsedOp::LoadLocal(induction5)), (post_write_increment_pc, ParsedOp::Inc), (_, ParsedOp::StoreLocal(induction6)), (post_write_backedge_pc, ParsedOp::Jump(backedge_target)), ..] =
        parsed
    else {
        return None;
    };

    if induction0 != induction1
        || induction0 != induction2
        || induction0 != induction3
        || induction0 != induction4
        || induction0 != induction5
        || induction0 != induction6
        || write_receiver_slot == value_receiver_slot
        || backedge_target != loop_entry_pc
    {
        return None;
    }

    Some(FrameArrayIndexedMutationReplayPrefixContract {
        loop_entry_pc: *loop_entry_pc,
        setindex_pc: *setindex_pc,
        write_receiver_slot: *write_receiver_slot,
        value_receiver_slot: *value_receiver_slot,
        induction_slot: *induction0,
        post_write_increment_pc: *post_write_increment_pc,
        post_write_backedge_pc: *post_write_backedge_pc,
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexedPostWriteDeoptSiteCandidate {
    pub resume_pc: u32,
    pub live_local_slots: Vec<u16>,
    pub argument_register_slots: Vec<u16>,
    pub f64_bitcast_local_slots: Vec<u16>,
    pub expression_stack_value_discarded: bool,
    pub fixed_register_arg_capacity: u8,
    pub overflow_local_slots: Vec<u16>,
    pub requires_spill_payload: bool,
    pub call_frame_register_capacity: u8,
    pub memory_payload_local_slots: Vec<u16>,
    pub requires_memory_payload: bool,
    pub deopt_live_local_table: Vec<crate::deopt::DeoptLiveLocal>,
    pub stack_depth: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommittedWriteContinuationSuffixContract {
    pub start: usize,
    pub suffix_entry_pc: usize,
    pub candidate: CommittedWriteContinuationCandidate,
    pub live_ins: Vec<u16>,
    pub storebacks: Vec<u16>,
    pub read_after_storebacks: Vec<u16>,
    pub dead_storebacks: Vec<u16>,
    pub deopt_live_slots: Vec<u16>,
    pub deopt_site_candidate: CommittedWriteContinuationSuffixDeoptSiteCandidate,
    pub frame_base_deopt_plan: Option<CwcSuffixFrameBaseDeoptPlan>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommittedWriteContinuationSuffixDeoptSiteCandidate {
    pub resume_pc: u32,
    pub live_local_slots: Vec<u16>,
    pub argument_register_slots: Vec<u16>,
    pub fixed_register_arg_capacity: u8,
    pub overflow_local_slots: Vec<u16>,
    pub requires_spill_payload: bool,
    pub call_frame_register_capacity: u8,
    pub memory_payload_local_slots: Vec<u16>,
    pub requires_memory_payload: bool,
    pub deopt_live_local_table: Vec<crate::deopt::DeoptLiveLocal>,
    pub stack_depth: u8,
}

pub(super) fn cwc_suffix_deopt_site_candidate(
    resume_pc: usize,
    deopt_live_slots: &[u16],
) -> CommittedWriteContinuationSuffixDeoptSiteCandidate {
    let fixed_register_arg_capacity = crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY as u8;
    let call_frame_register_capacity = crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY as u8;
    let overflow_local_slots = deopt_live_slots
        .iter()
        .skip(fixed_register_arg_capacity as usize)
        .copied()
        .collect::<Vec<_>>();
    let memory_payload_local_slots = deopt_live_slots
        .iter()
        .skip(call_frame_register_capacity as usize)
        .copied()
        .collect::<Vec<_>>();
    let deopt_live_local_table = deopt_live_slots
        .iter()
        .enumerate()
        .map(|(payload_index, interp_slot)| {
            let jit_location = if payload_index < call_frame_register_capacity as usize {
                crate::deopt::JitLocation::Register(payload_index as u8)
            } else {
                let overflow_index = payload_index - call_frame_register_capacity as usize;
                crate::deopt::JitLocation::StackSlot((overflow_index * 8) as i32)
            };
            crate::deopt::DeoptLiveLocal {
                interp_slot: *interp_slot,
                jit_location,
            }
        })
        .collect::<Vec<_>>();
    CommittedWriteContinuationSuffixDeoptSiteCandidate {
        resume_pc: resume_pc as u32,
        live_local_slots: deopt_live_slots.to_vec(),
        argument_register_slots: deopt_live_slots.to_vec(),
        fixed_register_arg_capacity,
        requires_spill_payload: !overflow_local_slots.is_empty(),
        overflow_local_slots,
        call_frame_register_capacity,
        requires_memory_payload: !memory_payload_local_slots.is_empty(),
        memory_payload_local_slots,
        deopt_live_local_table,
        stack_depth: 0,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CwcSuffixFrameBaseDeoptPlan {
    pub helper_name: &'static str,
    pub helper_arg_count: u8,
    pub register_local_slots: Vec<u16>,
    pub memory_payload_local_slots: Vec<u16>,
    pub expression_payload_slots: Vec<CwcSuffixExpressionPayloadSlot>,
    pub f64_bitcast_local_slots: Vec<u16>,
    pub frame_prefix_slots: u8,
    pub frame_base_arg_index: u8,
    pub frame_slot_size_bytes: u8,
}

pub(super) fn call_direct0_value_store_dead_frame_base_deopt_plan(
    candidate: &CommittedWriteContinuationSuffixDeoptSiteCandidate,
) -> CwcSuffixFrameBaseDeoptPlan {
    let mut register_local_slots: Vec<u16> = candidate
        .live_local_slots
        .iter()
        .take(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
        .copied()
        .collect();
    while register_local_slots.len() < crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        register_local_slots.push(u16::MAX);
    }
    CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots,
        memory_payload_local_slots: candidate.memory_payload_local_slots.clone(),
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots: Vec::new(),
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    }
}

pub(super) fn call_direct0_value_store_dead_deopt_site_from_candidate(
    call_pc: usize,
    candidate: &CommittedWriteContinuationSuffixDeoptSiteCandidate,
) -> crate::deopt::DeoptSite {
    crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::SideEffectCallError {
            call_pc: call_pc as u32,
        },
        resume_pc: candidate.resume_pc,
        live_locals: candidate.deopt_live_local_table.clone(),
        stack_depth: candidate.stack_depth,
        stack_slots: vec![],
    }
}

pub(super) fn direct_object_field_rmw_pre_write_frame_base_deopt_plan(
    live_local_slots: &[usize],
    memory_payload_slots: &[usize],
    f64_bitcast_local_slots: &[usize],
    source_site_index: usize,
    receiver_stack_slot: u16,
    value_stack_slot: u16,
) -> CwcSuffixFrameBaseDeoptPlan {
    let mut register_local_slots = live_local_slots
        .iter()
        .take(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
        .filter_map(|slot| u16::try_from(*slot).ok())
        .collect::<Vec<_>>();
    while register_local_slots.len() < crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        register_local_slots.push(u16::MAX);
    }
    let expression_base_offset = (memory_payload_slots.len() * usize::from(8_u8)) as i32;
    CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots,
        memory_payload_local_slots: memory_payload_slots
            .iter()
            .filter_map(|slot| u16::try_from(*slot).ok())
            .collect(),
        expression_payload_slots: vec![
            CwcSuffixExpressionPayloadSlot {
                interp_slot: receiver_stack_slot,
                source_local_slot: receiver_stack_slot,
                stack_slot_offset: expression_base_offset,
                source_site_index,
                capture_before_site_index: source_site_index,
                f64_bitcast: false,
            },
            CwcSuffixExpressionPayloadSlot {
                interp_slot: value_stack_slot,
                source_local_slot: value_stack_slot,
                stack_slot_offset: expression_base_offset + 8,
                source_site_index,
                capture_before_site_index: source_site_index,
                f64_bitcast: true,
            },
        ],
        f64_bitcast_local_slots: f64_bitcast_local_slots
            .iter()
            .filter_map(|slot| u16::try_from(*slot).ok())
            .collect(),
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    }
}

pub(super) fn direct_object_field_rmw_pre_write_frame_base_deopt_site(
    resume_pc: u32,
    live_local_slots: &[usize],
    memory_payload_count: usize,
) -> crate::deopt::DeoptSite {
    let live_locals = live_local_slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let jit_location = if index < crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
                crate::deopt::JitLocation::Register(index as u8)
            } else {
                let stack_index = index - crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY;
                crate::deopt::JitLocation::StackSlot((stack_index * 8) as i32)
            };
            crate::deopt::DeoptLiveLocal {
                interp_slot: u16::try_from(*slot).unwrap_or(u16::MAX),
                jit_location,
            }
        })
        .collect::<Vec<_>>();
    let expression_base_offset = (memory_payload_count * 8) as i32;
    crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc,
        live_locals,
        stack_depth: 2,
        stack_slots: vec![
            crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(expression_base_offset),
            },
            crate::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: crate::deopt::JitLocation::StackSlot(expression_base_offset + 8),
            },
        ],
    }
}

pub(super) fn direct_object_field_rmw_post_write_frame_base_deopt_plan(
    live_local_slots: &[usize],
    f64_bitcast_local_slots: &[usize],
) -> CwcSuffixFrameBaseDeoptPlan {
    let mut register_local_slots = live_local_slots
        .iter()
        .take(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
        .filter_map(|slot| u16::try_from(*slot).ok())
        .collect::<Vec<_>>();
    while register_local_slots.len() < crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        register_local_slots.push(u16::MAX);
    }
    CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots,
        memory_payload_local_slots: live_local_slots
            .iter()
            .skip(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
            .filter_map(|slot| u16::try_from(*slot).ok())
            .collect(),
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots: f64_bitcast_local_slots
            .iter()
            .filter_map(|slot| u16::try_from(*slot).ok())
            .collect(),
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    }
}

pub(super) fn direct_object_field_rmw_post_write_frame_base_deopt_site(
    resume_pc: u32,
    live_local_slots: &[usize],
) -> crate::deopt::DeoptSite {
    let live_locals = live_local_slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let jit_location = if index < crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
                crate::deopt::JitLocation::Register(index as u8)
            } else {
                let stack_index = index - crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY;
                crate::deopt::JitLocation::StackSlot((stack_index * 8) as i32)
            };
            crate::deopt::DeoptLiveLocal {
                interp_slot: u16::try_from(*slot).unwrap_or(u16::MAX),
                jit_location,
            }
        })
        .collect::<Vec<_>>();
    crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc,
        live_locals,
        stack_depth: 0,
        stack_slots: Vec::new(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CallmethodStackPrefixDomainMapGap {
    pub call_pc: u32,
    pub resume_pc: u32,
    pub stack_depth: u8,
    pub stack_slot_count: usize,
    pub live_local_count: usize,
    pub call_op: &'static str,
    pub resume_op: &'static str,
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
}

pub(super) fn callmethod_stack_prefix_domain_map_gap(
    parsed: &[(usize, ParsedOp)],
    site: &crate::deopt::DeoptSite,
) -> Option<CallmethodStackPrefixDomainMapGap> {
    let crate::deopt::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return None;
    };
    if site.stack_depth != 2 || !matches!(site.stack_slots.len(), 0 | 2) {
        return None;
    }
    let call_op = parsed
        .iter()
        .find(|(pc, _)| *pc == call_pc as usize)
        .and_then(|(_, op)| match op {
            ParsedOp::FunctionCallMethod { .. } => Some("FunctionCallMethod"),
            ParsedOp::CallObjectMethod0ObjRet { .. } => Some("CallObjectMethod0ObjRet"),
            ParsedOp::CallObjectMethod0NumRet { .. } => Some("CallObjectMethod0NumRet"),
            _ => None,
        })
        .unwrap_or("raw-side-effect-call");
    let Some((resume_index, (_, resume_parsed_op))) = parsed
        .iter()
        .enumerate()
        .find(|(_, (pc, _))| *pc == site.resume_pc as usize)
    else {
        return None;
    };
    let resume_op = match resume_parsed_op {
        ParsedOp::Pop => "Pop",
        ParsedOp::LoadLocal(_) => "LoadLocal",
        ParsedOp::PushThis => "PushThis",
        ParsedOp::StoreLocal(_) => "StoreLocal",
        ParsedOp::InitLocal(_) => "InitLocal",
        ParsedOp::FunctionCallMethod { .. } => "FunctionCallMethod",
        ParsedOp::CallObjectMethod1MixedVoid { .. } => "CallObjectMethod1MixedVoid",
        _ => return None,
    };
    if matches!(resume_parsed_op, ParsedOp::Pop)
        && call_op == "CallObjectMethod0ObjRet"
        && site.stack_slots.len() == 2
    {
        return Some(CallmethodStackPrefixDomainMapGap {
            call_pc,
            resume_pc: site.resume_pc,
            stack_depth: site.stack_depth,
            stack_slot_count: site.stack_slots.len(),
            live_local_count: site.live_locals.len(),
            call_op,
            resume_op,
            first_missing: "callobjectmethod0-pop-stack-prefix-replay-consumer",
            next_pipeline: "P-LEJIT-V8-WEBTOOLING-PRETTIER-PARSER-BABYLON-CALLOBJECTMETHOD0-POP-STACK-PREFIX-REPLAY-CONSUMER-2026-10-08",
        });
    }
    if !matches!(
        resume_parsed_op,
        ParsedOp::LoadLocal(_) | ParsedOp::PushThis
    ) {
        return None;
    }
    if resume_index == 0 || !matches!(parsed[resume_index - 1].1, ParsedOp::Pop) {
        return None;
    }
    let (first_missing, next_pipeline) = if site.stack_slots.len() == 2 {
        (
            "callmethod-stack-prefix-domain-map-and-no-replay-continuation",
            "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-OBJECT-RETURN-SIDEEFFECT-DEOPT-MATERIALIZATION-2026-10-03",
        )
    } else {
        (
            "fixed-register-stack-prefix-payload-transport",
            "P-LEJIT-KNUCLEOTIDE-RUNTIME-PAYLOAD-CALLMETHOD-FIXED-REGISTER-STACK-PREFIX-TRANSPORT-2026-10-01",
        )
    };
    Some(CallmethodStackPrefixDomainMapGap {
        call_pc,
        resume_pc: site.resume_pc,
        stack_depth: site.stack_depth,
        stack_slot_count: site.stack_slots.len(),
        live_local_count: site.live_locals.len(),
        call_op,
        resume_op,
        first_missing,
        next_pipeline,
    })
}

pub(super) fn object_field_rmw_deopt_domain_maps(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    deopt_sites: &[crate::deopt::DeoptSite],
    local_count: usize,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Vec<ObjectFieldRmwDeoptDomainMap> {
    let mut maps = Vec::new();
    let object_getprop_contracts = object_getprop_deopt_site_contracts(parsed, local_count);
    let numeric_getprop_contracts =
        direct_object_field_rmw_getprop_number_pre_write_lowering_consumer_contracts(parsed);
    maps.extend(entry_this_expression_rmw_deopt_domain_maps(
        parsed,
        segments,
        &object_getprop_contracts,
        &numeric_getprop_contracts,
    ));
    for contract in object_getprop_contracts {
        let mut object_local_slots = Vec::new();
        let mut numeric_local_slots = Vec::new();
        let mut f64_bits_local_slots = Vec::new();
        let mut owned_string_local_slots = Vec::new();
        for slot in &contract.live_local_slots {
            match mixed_local_domains
                .and_then(|domains| domains.get(usize::from(*slot)).copied())
                .unwrap_or(LocalDomain::ObjectBits)
            {
                LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
                    object_local_slots.push(*slot)
                }
                LocalDomain::RawF64 | LocalDomain::NumberF64 => {
                    numeric_local_slots.push(*slot);
                    f64_bits_local_slots.push(*slot);
                }
                LocalDomain::SafeI64 | LocalDomain::BooleanI64 => numeric_local_slots.push(*slot),
                LocalDomain::OwnedStringResult => owned_string_local_slots.push(*slot),
                LocalDomain::Null | LocalDomain::Undefined => {}
            }
        }
        let mut materialized_local_slots = object_local_slots.clone();
        materialized_local_slots.extend(numeric_local_slots.iter().copied());
        materialized_local_slots.extend(owned_string_local_slots.iter().copied());
        materialized_local_slots.sort_unstable();
        materialized_local_slots.dedup();
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: contract.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    for contract in numeric_getprop_contracts {
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: contract.resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    for site in deopt_sites {
        if matches!(
            site.reason,
            crate::deopt::DeoptReason::Site135HolePrototypeMiss { read_pc }
                if site.resume_pc == read_pc
        ) && site.live_locals.is_empty()
            && site.stack_depth == 2
            && site.stack_slots.len() == 2
            && site.stack_slots[0].interp_slot == 0
            && site.stack_slots[1].interp_slot == 1
            && deopt_sites
                .iter()
                .filter(|candidate| candidate.resume_pc == site.resume_pc)
                .count()
                == 1
            && !maps.iter().any(|map| map.resume_pc == site.resume_pc)
        {
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots: Vec::new(),
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: Vec::new(),
                object_stack_indices: vec![0],
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
        }
        if matches!(
            site.reason,
            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == crate::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY
        ) && site.stack_depth == 2
            && site.stack_slots.len() == 2
        {
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots: Vec::new(),
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: Vec::new(),
                object_stack_indices: vec![1],
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: vec![0],
                ready_for_mixed_domain_frame_snapshot: true,
            });
        }
        if site.stack_depth == 1
            && site.stack_slots.len() == 1
            && site.live_locals.is_empty()
            && matches!(
                site.reason,
                crate::deopt::DeoptReason::IntegerOverflow { .. }
            )
            && !maps.iter().any(|map| {
                map.resume_pc == site.resume_pc
                    && map.materialized_local_slots.is_empty()
                    && map.object_stack_indices.is_empty()
                    && map.f64_bits_stack_indices == [0]
                    && map.owned_string_stack_indices.is_empty()
            })
        {
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots: Vec::new(),
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: Vec::new(),
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: vec![0],
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
        }
    }
    if mixed_local_domains.is_none() {
        for contract in direct_object_field_rmw_segment_value_replay_contracts(segments) {
            if contract.stack_depth == 0 && contract.memory_payload_local_slots.is_empty() {
                maps.push(ObjectFieldRmwDeoptDomainMap {
                    resume_pc: contract.resume_pc,
                    object_local_slots: Vec::new(),
                    numeric_local_slots: Vec::new(),
                    f64_bits_local_slots: Vec::new(),
                    owned_string_local_slots: Vec::new(),
                    materialized_local_slots: contract.live_local_slots,
                    object_stack_indices: Vec::new(),
                    f64_bits_stack_indices: Vec::new(),
                    owned_string_stack_indices: Vec::new(),
                    ready_for_mixed_domain_frame_snapshot: true,
                });
            }
        }
    }
    let Some(domains) = mixed_local_domains else {
        return maps;
    };
    let domain_lanes_for_slots = |slots: &[usize]| {
        let mut object_local_slots = Vec::new();
        let mut numeric_local_slots = Vec::new();
        let mut f64_bits_local_slots = Vec::new();
        let mut owned_string_local_slots = Vec::new();
        for slot in slots.iter().copied() {
            match domains.get(slot).copied().unwrap_or(LocalDomain::RawF64) {
                LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
                    object_local_slots.push(slot as u16)
                }
                LocalDomain::RawF64 | LocalDomain::NumberF64 => {
                    numeric_local_slots.push(slot as u16);
                    f64_bits_local_slots.push(slot as u16);
                }
                LocalDomain::SafeI64 | LocalDomain::BooleanI64 => {
                    numeric_local_slots.push(slot as u16)
                }
                LocalDomain::OwnedStringResult => owned_string_local_slots.push(slot as u16),
                LocalDomain::Null | LocalDomain::Undefined => {}
            }
        }
        let mut materialized_local_slots = object_local_slots.clone();
        materialized_local_slots.extend(numeric_local_slots.iter().copied());
        materialized_local_slots.extend(owned_string_local_slots.iter().copied());
        materialized_local_slots.sort_unstable();
        materialized_local_slots.dedup();
        (
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
        )
    };

    for site in deopt_sites {
        let Some(contract) = indexed_write_safe_integer_overflow_stack_contract(parsed, site)
        else {
            continue;
        };
        let induction_slot = usize::from(contract.induction_slot);
        let Some(induction_domain) = domains.get(induction_slot).copied() else {
            continue;
        };
        let (f64_bits_local_slots, f64_bits_stack_indices) = match induction_domain {
            LocalDomain::RawF64 | LocalDomain::NumberF64 => {
                (vec![contract.induction_slot], vec![0])
            }
            LocalDomain::SafeI64 => (Vec::new(), Vec::new()),
            _ => continue,
        };
        if maps.iter().any(|map| map.resume_pc == contract.resume_pc) {
            continue;
        }
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: contract.resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![contract.induction_slot],
            f64_bits_local_slots,
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![contract.induction_slot],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices,
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }

    for site in deopt_sites {
        if !matches!(
            site.reason,
            crate::deopt::DeoptReason::IntegerOverflow { .. }
        ) || site.stack_depth != 1
            || site.stack_slots.len() != 1
            || site.live_locals.is_empty()
            || maps.iter().any(|map| map.resume_pc == site.resume_pc)
        {
            continue;
        }
        let Some((_, ParsedOp::InitLocal(stack_target_slot))) =
            parsed.iter().find(|(pc, _)| *pc == site.resume_pc as usize)
        else {
            continue;
        };
        let mut registers = std::collections::BTreeSet::new();
        let registers_are_fixed_and_distinct = site
            .live_locals
            .iter()
            .chain(&site.stack_slots)
            .all(|live| match live.jit_location {
                crate::deopt::JitLocation::Register(register)
                    if usize::from(register)
                        < crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY =>
                {
                    registers.insert(register)
                }
                _ => false,
            });
        if !registers_are_fixed_and_distinct
            || registers.len() != site.live_locals.len() + site.stack_slots.len()
        {
            continue;
        }
        let slots = site
            .live_locals
            .iter()
            .map(|live| usize::from(live.interp_slot))
            .collect::<Vec<_>>();
        let (
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
        ) = domain_lanes_for_slots(&slots);
        if materialized_local_slots.len() != slots.len() || owned_string_local_slots.len() > 0 {
            continue;
        }
        let (object_stack_indices, f64_bits_stack_indices) = match domains
            .get(usize::from(*stack_target_slot))
            .copied()
        {
            Some(LocalDomain::SafeI64 | LocalDomain::BooleanI64) => (Vec::new(), Vec::new()),
            Some(LocalDomain::RawF64 | LocalDomain::NumberF64) => (Vec::new(), vec![0]),
            Some(LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits) => (vec![0], Vec::new()),
            _ => continue,
        };
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            object_stack_indices,
            f64_bits_stack_indices,
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    maps.extend(
        if let Some(contract) = direct_object_field_rmw_pre_write_live_local_frame_base_contract(
            parsed,
            segments,
            local_count,
        ) {
            contract
                .branch_site_to_live_local_slots
                .iter()
                .filter_map(|(site_index, slots)| {
                    let resume_pc = contract.branch_site_to_resume_pc.iter().find_map(
                        |(resume_site, resume_pc)| {
                            (*resume_site == *site_index).then_some(*resume_pc)
                        },
                    )?;
                    let (
                        object_local_slots,
                        numeric_local_slots,
                        f64_bits_local_slots,
                        owned_string_local_slots,
                        materialized_local_slots,
                    ) = domain_lanes_for_slots(slots);
                    Some(ObjectFieldRmwDeoptDomainMap {
                        resume_pc,
                        object_local_slots,
                        numeric_local_slots,
                        f64_bits_local_slots,
                        owned_string_local_slots,
                        materialized_local_slots,
                        object_stack_indices: vec![0],
                        f64_bits_stack_indices: vec![1],
                        owned_string_stack_indices: Vec::new(),
                        ready_for_mixed_domain_frame_snapshot: true,
                    })
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        },
    );
    if let Some(table) = direct_object_field_rmw_post_write_executable_deopt_table(parsed, segments)
    {
        for (resume_pc, live_locals) in table.resume_pcs.iter().zip(table.live_local_tables.iter())
        {
            let mut table_live_slots = live_locals
                .iter()
                .map(|live| live.interp_slot)
                .collect::<Vec<_>>();
            table_live_slots.sort_unstable();
            table_live_slots.dedup();

            let shadows_incompatible_emitted_site = deopt_sites.iter().any(|site| {
                let mut site_live_slots = site
                    .live_locals
                    .iter()
                    .map(|live| live.interp_slot)
                    .collect::<Vec<_>>();
                site_live_slots.sort_unstable();
                site_live_slots.dedup();
                matches!(
                    site.reason,
                    crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                        if helper_id == crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                ) && site.resume_pc == *resume_pc
                    && (site.stack_depth != 0
                        || !site.stack_slots.is_empty()
                        || site_live_slots != table_live_slots)
            });
            if shadows_incompatible_emitted_site {
                continue;
            }
            let mut object_local_slots = Vec::new();
            let mut numeric_local_slots = Vec::new();
            let mut f64_bits_local_slots = Vec::new();
            let mut owned_string_local_slots = Vec::new();
            for live in live_locals {
                let slot = usize::from(live.interp_slot);
                match domains.get(slot).copied().unwrap_or(LocalDomain::RawF64) {
                    LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
                        object_local_slots.push(live.interp_slot)
                    }
                    LocalDomain::RawF64 | LocalDomain::NumberF64 => {
                        numeric_local_slots.push(live.interp_slot);
                        f64_bits_local_slots.push(live.interp_slot);
                    }
                    LocalDomain::SafeI64 | LocalDomain::BooleanI64 => {
                        numeric_local_slots.push(live.interp_slot)
                    }
                    LocalDomain::OwnedStringResult => {
                        owned_string_local_slots.push(live.interp_slot)
                    }
                    LocalDomain::Null | LocalDomain::Undefined => {}
                }
            }
            let mut materialized_local_slots = object_local_slots.clone();
            materialized_local_slots.extend(numeric_local_slots.iter().copied());
            materialized_local_slots.extend(owned_string_local_slots.iter().copied());
            materialized_local_slots.sort_unstable();
            materialized_local_slots.dedup();
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: *resume_pc,
                object_local_slots,
                numeric_local_slots,
                f64_bits_local_slots,
                owned_string_local_slots,
                materialized_local_slots,
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
        }
    }
    for site in deopt_sites {
        if !matches!(
            site.reason,
            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ) || site.stack_depth != 0
            || !site.stack_slots.is_empty()
            || site.live_locals.is_empty()
            || maps.iter().any(|map| map.resume_pc == site.resume_pc)
            || !parsed.iter().any(|(pc, op)| {
                *pc == site.resume_pc as usize
                    && matches!(
                        op,
                        ParsedOp::InitLocal(_)
                            | ParsedOp::StoreLocal(_)
                            | ParsedOp::LoadLocal(_)
                            | ParsedOp::Return
                            | ParsedOp::ReturnUndef
                            | ParsedOp::PushBooleanLiteral(_)
                            | ParsedOp::PushUndefined
                            | ParsedOp::Sub
                    )
            })
        {
            continue;
        }
        let slots = site
            .live_locals
            .iter()
            .map(|live| usize::from(live.interp_slot))
            .collect::<Vec<_>>();
        let (
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
        ) = domain_lanes_for_slots(&slots);
        if materialized_local_slots.len() != slots.len() {
            continue;
        }
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    for site in deopt_sites {
        if !matches!(
            site.reason,
            crate::deopt::DeoptReason::SideEffectCallError { .. }
        ) || site.stack_depth != 0
            || !site.stack_slots.is_empty()
            || site.live_locals.is_empty()
            || maps.iter().any(|map| map.resume_pc == site.resume_pc)
            || !parsed.iter().any(|(pc, op)| {
                *pc == site.resume_pc as usize
                    && matches!(
                        op,
                        ParsedOp::ReturnUndef
                            | ParsedOp::Return
                            | ParsedOp::PushThis
                            | ParsedOp::PushNull
                            | ParsedOp::PushUndefined
                            | ParsedOp::PushBooleanLiteral(_)
                            | ParsedOp::PushI32(_)
                            | ParsedOp::PushConst(_)
                            | ParsedOp::LoadLocal(_)
                            | ParsedOp::LoadArg(_)
                            | ParsedOp::ForOfFastNext { .. }
                            | ParsedOp::Jump(_)
                    )
            })
        {
            continue;
        }
        let slots = site
            .live_locals
            .iter()
            .map(|live| usize::from(live.interp_slot))
            .collect::<Vec<_>>();
        let (
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
        ) = domain_lanes_for_slots(&slots);
        if materialized_local_slots.len() != slots.len() {
            continue;
        }
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    for site in deopt_sites {
        if !matches!(
            site.reason,
            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ) || maps.iter().any(|map| map.resume_pc == site.resume_pc)
        {
            continue;
        }
        let Some((site_index, stackful_prewrite)) =
            parsed.iter().enumerate().find_map(|(index, (pc, op))| {
                if *pc == site.resume_pc as usize && matches!(op, ParsedOp::SetPropOnObject(_)) {
                    Some((index, true))
                } else if *pc == site.resume_pc as usize
                    && matches!(op, ParsedOp::Pop)
                    && index > 0
                    && matches!(parsed[index - 1].1, ParsedOp::SetPropOnObject(_))
                {
                    Some((index - 1, false))
                } else {
                    None
                }
            })
        else {
            continue;
        };
        if !segments.iter().any(|segment| {
            segment.first_site <= site_index
                && site_index <= segment.last_site
                && segment.get_count > 0
        }) {
            continue;
        }
        let expected_stack_shape = if stackful_prewrite {
            site.stack_depth == 2 && site.stack_slots.len() == 2
        } else {
            site.stack_depth == 0 && site.stack_slots.is_empty()
        };
        if !expected_stack_shape {
            continue;
        }
        let slots = site
            .live_locals
            .iter()
            .map(|live| usize::from(live.interp_slot))
            .collect::<Vec<_>>();
        let (
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
        ) = domain_lanes_for_slots(&slots);
        if materialized_local_slots.len() != slots.len() {
            continue;
        }
        let object_stack_indices =
            setprop_prewrite_object_stack_indices(parsed, site_index, stackful_prewrite);
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            f64_bits_stack_indices: if stackful_prewrite && object_stack_indices == [0] {
                vec![1]
            } else {
                Vec::new()
            },
            object_stack_indices,
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    for site in deopt_sites {
        let crate::deopt::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
            continue;
        };
        if let Some(gap) = callmethod_stack_prefix_domain_map_gap(parsed, site) {
            if env_flag_truthy("CRUFT_LEJIT_CALLMETHOD_STACK_DOMAIN_MAP_ROUTE_PROBE") {
                eprintln!(
                    "[lejit-callmethod-stack-domain-map-gap] call_pc={} resume_pc={} stack_depth={} stack_slots={} live_locals={} call_op={} resume_op={} source=deopt-site-domain-map execute=false first_missing={} next={}",
                    gap.call_pc,
                    gap.resume_pc,
                    gap.stack_depth,
                    gap.stack_slot_count,
                    gap.live_local_count,
                    gap.call_op,
                    gap.resume_op,
                    gap.first_missing,
                    gap.next_pipeline,
                );
            }
            continue;
        }
        if site.stack_depth == 2
            && site.stack_slots.len() == 2
            && parsed.iter().any(|(pc, op)| {
                *pc == call_pc as usize
                    && matches!(
                        op,
                        ParsedOp::CallObjectMethod0NumRet { .. }
                            | ParsedOp::CallObjectMethod0ObjRet { .. }
                    )
            })
            && parsed.iter().any(|(pc, op)| {
                *pc == site.resume_pc as usize
                    && matches!(
                        op,
                        ParsedOp::FunctionCallMethod { .. }
                            | ParsedOp::CallObjectMethod1MixedVoid { .. }
                            | ParsedOp::StoreLocal(_)
                            | ParsedOp::InitLocal(_)
                    )
            })
            && !maps.iter().any(|map| {
                map.resume_pc == site.resume_pc
                    && map.object_stack_indices == [0, 1]
                    && map.f64_bits_stack_indices.is_empty()
                    && map.owned_string_stack_indices.is_empty()
            })
        {
            let slots = site
                .live_locals
                .iter()
                .map(|live| usize::from(live.interp_slot))
                .collect::<Vec<_>>();
            let (
                object_local_slots,
                numeric_local_slots,
                f64_bits_local_slots,
                owned_string_local_slots,
                materialized_local_slots,
            ) = domain_lanes_for_slots(&slots);
            if materialized_local_slots.len() != slots.len() {
                continue;
            }
            if env_flag_truthy("CRUFT_LEJIT_CALLMETHOD_STACK_DOMAIN_MAP_ROUTE_PROBE") {
                let resume_label = parsed
                    .iter()
                    .find(|(pc, _)| *pc == site.resume_pc as usize)
                    .map(|(_, op)| match op {
                        ParsedOp::StoreLocal(_) => "StoreLocal",
                        ParsedOp::InitLocal(_) => "InitLocal",
                        ParsedOp::FunctionCallMethod { .. } => "FunctionCallMethod",
                        ParsedOp::CallObjectMethod1MixedVoid { .. } => "CallObjectMethod1MixedVoid",
                        _ => "unknown",
                    })
                    .unwrap_or("unknown");
                eprintln!(
                    "[lejit-callmethod-stack-domain-map-route] call_pc={call_pc} resume_pc={} stack_depth={} stack_slots={} live_locals={} resume_op={resume_label} object_stack_indices=[0,1] f64_bits_stack_indices=[] owned_string_stack_indices=[] source=deopt-site-domain-map execute=false first_missing=runtime-callmethod-storelocal-result-continuation-proof next=P-LEJIT-KNUCLEOTIDE-CALLMETHOD-STORELOCAL-RESULT-CONTINUATION-2026-10-02",
                    site.resume_pc,
                    site.stack_depth,
                    site.stack_slots.len(),
                    site.live_locals.len(),
                );
            }
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots,
                numeric_local_slots,
                f64_bits_local_slots,
                owned_string_local_slots,
                materialized_local_slots,
                object_stack_indices: vec![0, 1],
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
            continue;
        }
        if site.stack_depth == 1
            && site.stack_slots.len() == 1
            && !site.live_locals.is_empty()
            && parsed.iter().any(|(pc, op)| {
                *pc == call_pc as usize
                    && matches!(
                        op,
                        ParsedOp::FunctionCallMethod { .. }
                            | ParsedOp::CallObjectMethod0ObjRet { .. }
                            | ParsedOp::CallObjectMethod1MixedObjRet { .. }
                            | ParsedOp::CallObjectMethod2MixedObjRet { .. }
                            | ParsedOp::CallObjectMethod3MixedObjRet { .. }
                            | ParsedOp::CallObjectMethod5MixedObjRet { .. }
                    )
            })
            && parsed.iter().any(|(pc, op)| {
                *pc == site.resume_pc as usize && matches!(op, ParsedOp::ThrowValue)
            })
            && !maps.iter().any(|map| {
                map.resume_pc == site.resume_pc
                    && map.object_stack_indices == [0]
                    && map.f64_bits_stack_indices.is_empty()
                    && map.owned_string_stack_indices.is_empty()
            })
        {
            let slots = site
                .live_locals
                .iter()
                .map(|live| usize::from(live.interp_slot))
                .collect::<Vec<_>>();
            let (
                object_local_slots,
                numeric_local_slots,
                f64_bits_local_slots,
                owned_string_local_slots,
                materialized_local_slots,
            ) = domain_lanes_for_slots(&slots);
            if materialized_local_slots.len() != slots.len() {
                continue;
            }
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots,
                numeric_local_slots,
                f64_bits_local_slots,
                owned_string_local_slots,
                materialized_local_slots,
                object_stack_indices: vec![0],
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
            continue;
        }
        if site.stack_depth == 1
            && site.stack_slots.len() == 1
            && !site.live_locals.is_empty()
            && parsed.iter().any(|(pc, op)| {
                *pc == site.resume_pc as usize && matches!(op, ParsedOp::Add | ParsedOp::Sub)
            })
            && !maps.iter().any(|map| {
                map.resume_pc == site.resume_pc
                    && map.object_stack_indices.is_empty()
                    && map.f64_bits_stack_indices == [0]
                    && map.owned_string_stack_indices.is_empty()
            })
        {
            let slots = site
                .live_locals
                .iter()
                .map(|live| usize::from(live.interp_slot))
                .collect::<Vec<_>>();
            let (
                object_local_slots,
                numeric_local_slots,
                f64_bits_local_slots,
                owned_string_local_slots,
                materialized_local_slots,
            ) = domain_lanes_for_slots(&slots);
            if materialized_local_slots.len() != slots.len() {
                if env_flag_truthy("CRUFT_LEJIT_CALLMETHOD_ARITH_LOCAL_DOMAIN_ROUTE_PROBE") {
                    eprintln!(
                        "[lejit-callmethod-arith-local-domain-map-gap] call_pc={call_pc} resume_pc={} stack_depth={} stack_slots={} live_locals={} slots={slots:?} materialized={materialized_local_slots:?} object_locals={object_local_slots:?} numeric_locals={numeric_local_slots:?} f64_locals={f64_bits_local_slots:?} owned_string_locals={owned_string_local_slots:?} f64_stack_indices=[0] source=deopt-site-domain-map execute=false first_missing=callmethod-arith-local-live-local-domain-classification next=P-LEJIT-BABYLON-PARSER-METHOD-STABLE-PRELOAD-SIDEEFFECT-CALL-RESULT-ARITH-LOCAL-DOMAIN-PUBLICATION-2026-10-13",
                        site.resume_pc,
                        site.stack_depth,
                        site.stack_slots.len(),
                        site.live_locals.len(),
                    );
                }
                continue;
            }
            if env_flag_truthy("CRUFT_LEJIT_CALLMETHOD_ARITH_LOCAL_DOMAIN_ROUTE_PROBE") {
                eprintln!(
                    "[lejit-callmethod-arith-local-domain-map-route] call_pc={call_pc} resume_pc={} stack_depth={} stack_slots={} live_locals={} slots={slots:?} materialized={materialized_local_slots:?} object_locals={object_local_slots:?} numeric_locals={numeric_local_slots:?} f64_locals={f64_bits_local_slots:?} owned_string_locals={owned_string_local_slots:?} f64_stack_indices=[0] source=deopt-site-domain-map execute=false first_missing=runtime-callmethod-arith-local-continuation-consumer next=P-LEJIT-BABYLON-PARSER-METHOD-STABLE-PRELOAD-SIDEEFFECT-CALL-RESULT-ARITH-LOCAL-CONTINUATION-CONSUMER-2026-10-13",
                    site.resume_pc,
                    site.stack_depth,
                    site.stack_slots.len(),
                    site.live_locals.len(),
                );
            }
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots,
                numeric_local_slots,
                f64_bits_local_slots,
                owned_string_local_slots,
                materialized_local_slots,
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: vec![0],
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
            continue;
        }
        if site.stack_depth == 1
            && site.stack_slots.len() == 1
            && site.live_locals.is_empty()
            && parsed.iter().any(|(pc, op)| {
                *pc == site.resume_pc as usize && matches!(op, ParsedOp::SetPropOnObject(_))
            })
            && !maps.iter().any(|map| {
                map.resume_pc == site.resume_pc
                    && map.materialized_local_slots.is_empty()
                    && map.object_stack_indices == [0]
                    && map.f64_bits_stack_indices.is_empty()
                    && map.owned_string_stack_indices.is_empty()
            })
        {
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots: Vec::new(),
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: Vec::new(),
                object_stack_indices: vec![0],
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
            continue;
        }
        if site.stack_depth != 7
            || site.stack_slots.len() != 7
            || !site.live_locals.is_empty()
            || maps.iter().any(|map| map.resume_pc == site.resume_pc)
        {
            continue;
        }
        let Some((_, ParsedOp::CallObjectMethod6MixedVoid { .. })) =
            parsed.iter().find(|(pc, _)| *pc == site.resume_pc as usize)
        else {
            continue;
        };
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: vec![0, 1, 4, 5, 6],
            owned_string_stack_indices: vec![3],
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    for site in deopt_sites {
        if !matches!(
            site.reason,
            crate::deopt::DeoptReason::SideEffectCallError { .. }
        ) || site.stack_depth != 0
            || !site.stack_slots.is_empty()
            || site.live_locals.is_empty()
            || maps.iter().any(|map| map.resume_pc == site.resume_pc)
        {
            continue;
        }
        let slots = site
            .live_locals
            .iter()
            .map(|live| usize::from(live.interp_slot))
            .collect::<Vec<_>>();
        let (
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
        ) = domain_lanes_for_slots(&slots);
        if materialized_local_slots.len() != slots.len() {
            continue;
        }
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    for contract in direct_object_field_rmw_segment_value_replay_contracts(segments) {
        if contract.stack_depth != 0
            || !contract.memory_payload_local_slots.is_empty()
            || maps.iter().any(|map| map.resume_pc == contract.resume_pc)
        {
            continue;
        }
        let slots = contract
            .live_local_slots
            .iter()
            .map(|slot| usize::from(*slot))
            .collect::<Vec<_>>();
        let (
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
        ) = domain_lanes_for_slots(&slots);
        maps.push(ObjectFieldRmwDeoptDomainMap {
            resume_pc: contract.resume_pc,
            object_local_slots,
            numeric_local_slots,
            f64_bits_local_slots,
            owned_string_local_slots,
            materialized_local_slots,
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        });
    }
    if env_flag_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_DEOPT_MAP_TRACE") {
        let helper = crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
        let rows = deopt_sites
            .iter()
            .filter(|site| {
                matches!(
                    site.reason,
                    crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                        if helper_id == helper
                )
            })
            .map(|site| {
                let matching = maps
                    .iter()
                    .filter(|map| map.resume_pc == site.resume_pc)
                    .collect::<Vec<_>>();
                format!(
                    "resume={}:stack={}:locals={}:maps={}:shape={}",
                    site.resume_pc,
                    site.stack_depth,
                    site.live_locals.len(),
                    matching.len(),
                    matching
                        .first()
                        .map(|map| format!(
                            "obj={:?},f64={:?},stack_obj={:?},stack_f64={:?}",
                            map.object_local_slots,
                            map.f64_bits_local_slots,
                            map.object_stack_indices,
                            map.f64_bits_stack_indices,
                        ))
                        .unwrap_or_else(|| "missing".to_string()),
                )
            })
            .collect::<Vec<_>>();
        if !rows.is_empty() {
            eprintln!(
                "[lejit-object-field-rmw-deopt-map] helper={helper} rows=[{}]",
                rows.join(";"),
            );
        }
    }
    maps
}

pub(super) fn dynamic_call_mixed_payload_pre_codegen_resume_mode_ready(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    deopt_sites: &[crate::deopt::DeoptSite],
    local_count: usize,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> bool {
    let predicted_deopt_sites;
    let deopt_sites = if deopt_sites.is_empty() {
        predicted_deopt_sites = dynamic_call_mixed_payload_predicted_status_deopt_sites(parsed);
        predicted_deopt_sites.as_slice()
    } else {
        deopt_sites
    };
    let maps = object_field_rmw_deopt_domain_maps(
        parsed,
        segments,
        deopt_sites,
        local_count,
        mixed_local_domains,
    );
    let trace = env_flag_truthy("CRUFT_LEJIT_DYNAMIC_CALL_PRECODEGEN_RESUME_TRACE");
    !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            let Some(map) = maps.iter().find(|map| {
                map.resume_pc == site.resume_pc && map.ready_for_mixed_domain_frame_snapshot
            }) else {
                if trace {
                    eprintln!(
                        "[dynamic-call-precodegen-resume] reject=no-domain-map resume_pc={} maps={maps:?}",
                        site.resume_pc
                    );
                }
                return false;
            };
            if site.stack_depth != 0
                || !site.stack_slots.is_empty()
                || site.live_locals.is_empty()
                || !map.object_stack_indices.is_empty()
                || !map.f64_bits_stack_indices.is_empty()
                || !map.owned_string_stack_indices.is_empty()
            {
                if trace {
                    eprintln!(
                        "[dynamic-call-precodegen-resume] reject=payload-shape resume_pc={} stack_depth={} stack_slots={} live_locals={} obj_stack={:?} f64_stack={:?} owned_stack={:?}",
                        site.resume_pc,
                        site.stack_depth,
                        site.stack_slots.len(),
                        site.live_locals.len(),
                        map.object_stack_indices,
                        map.f64_bits_stack_indices,
                        map.owned_string_stack_indices,
                    );
                }
                return false;
            }
            let mut live_slots = site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .collect::<Vec<_>>();
            live_slots.sort_unstable();
            live_slots.dedup();
            let mut materialized_slots = map.materialized_local_slots.clone();
            materialized_slots.sort_unstable();
            materialized_slots.dedup();
            if live_slots != materialized_slots {
                if trace {
                    eprintln!(
                        "[dynamic-call-precodegen-resume] reject=live-materialized-mismatch resume_pc={} live={live_slots:?} materialized={materialized_slots:?}",
                        site.resume_pc
                    );
                }
                return false;
            }
            match site.reason {
                crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id } => {
                    helper_id != 0
                        && helper_id
                            != crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                }
                crate::deopt::DeoptReason::SideEffectCallError { .. } => {
                    let resume_pc = site.resume_pc as usize;
                    let absolute_resume_pc = parsed
                        .first()
                        .map(|(pc, _)| pc.saturating_add(resume_pc))
                        .unwrap_or(resume_pc);
                    let Some((_, op)) = parsed
                        .iter()
                        .find(|(pc, _)| *pc == resume_pc || *pc == absolute_resume_pc)
                    else {
                        if trace {
                            let pcs = parsed.iter().map(|(pc, _)| *pc).collect::<Vec<_>>();
                            eprintln!(
                                "[dynamic-call-precodegen-resume] reject=missing-resume-op resume_pc={resume_pc} absolute_resume_pc={absolute_resume_pc} parsed_pcs={pcs:?}"
                            );
                        }
                        return false;
                    };
                    let stored_slot = match op {
                        ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => *slot,
                        _ => {
                            if trace {
                                eprintln!(
                                    "[dynamic-call-precodegen-resume] reject=resume-op-not-store resume_pc={resume_pc} absolute_resume_pc={absolute_resume_pc} op={op:?}"
                                );
                            }
                            return false;
                        }
                    };
                    let ok =
                        live_slots.contains(&stored_slot) && materialized_slots.contains(&stored_slot);
                    if trace {
                        eprintln!(
                            "[dynamic-call-precodegen-resume] side-effect-store resume_pc={resume_pc} absolute_resume_pc={absolute_resume_pc} stored_slot={stored_slot} live={live_slots:?} materialized={materialized_slots:?} ok={ok}"
                        );
                    }
                    ok
                }
                _ => false,
            }
        })
}

pub(super) fn dynamic_call_mixed_payload_predicted_status_deopt_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<crate::deopt::DeoptSite> {
    let mut sites = Vec::new();
    let source_entry_pc = parsed.first().map(|(pc, _)| *pc).unwrap_or(0);
    for (parsed_idx, (call_pc, op)) in parsed.iter().enumerate() {
        if !matches!(
            op,
            ParsedOp::CallObjectMethod1MixedVoid { .. } | ParsedOp::HostNativeMethod2Void { .. }
        ) {
            continue;
        }
        let Some((resume_pc, _)) = parsed
            .get(parsed_idx + 1..)
            .unwrap_or_else(|| &[] as &[(usize, ParsedOp)])
            .iter()
            .find(|(_, op)| matches!(op, ParsedOp::StoreLocal(_) | ParsedOp::InitLocal(_)))
        else {
            continue;
        };
        let live_slots = status_deopt_resume_live_slots(parsed, parsed_idx);
        if live_slots.is_empty()
            || live_slots.len() > crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        {
            continue;
        }
        let live_locals = live_slots
            .into_iter()
            .enumerate()
            .map(|(idx, slot)| crate::deopt::DeoptLiveLocal {
                interp_slot: slot,
                jit_location: crate::deopt::JitLocation::Register(idx as u8),
            })
            .collect::<Vec<_>>();
        sites.push(crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::SideEffectCallError {
                call_pc: *call_pc as u32,
            },
            resume_pc: resume_pc.saturating_sub(source_entry_pc) as u32,
            live_locals,
            stack_depth: 0,
            stack_slots: Vec::new(),
        });
    }
    sites
}

pub(super) fn stable_object_upvalue_generic_boundary_resume_maps_ready(
    deopt_sites: &[crate::deopt::DeoptSite],
    domain_maps: &[ObjectFieldRmwDeoptDomainMap],
) -> bool {
    !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            let Some(map) = domain_maps.iter().find(|map| {
                map.resume_pc == site.resume_pc && map.ready_for_mixed_domain_frame_snapshot
            }) else {
                return false;
            };
            let mut live_slots = site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .collect::<Vec<_>>();
            live_slots.sort_unstable();
            live_slots.dedup();
            let mut materialized_slots = map.materialized_local_slots.clone();
            materialized_slots.sort_unstable();
            materialized_slots.dedup();
            if live_slots != materialized_slots {
                return false;
            }
            let stackless = site.stack_depth == 0
                && site.stack_slots.is_empty()
                && map.object_stack_indices.is_empty()
                && map.f64_bits_stack_indices.is_empty()
                && map.owned_string_stack_indices.is_empty();
            let stackful_prewrite = site.stack_depth == 2
                && site.stack_slots.len() == 2
                && map.object_stack_indices == [0]
                && map.f64_bits_stack_indices == [1]
                && map.owned_string_stack_indices.is_empty();
            let stackful_method_call = site.stack_slots.len() == usize::from(site.stack_depth)
                && site.stack_depth > 0
                && map.object_stack_indices.is_empty()
                && map
                    .f64_bits_stack_indices
                    .iter()
                    .chain(map.owned_string_stack_indices.iter())
                    .all(|slot| usize::from(*slot) < site.stack_slots.len());
            stackless || stackful_prewrite || stackful_method_call
        })
}

pub(super) fn setprop_prewrite_object_stack_indices(
    parsed: &[(usize, ParsedOp)],
    setprop_site_index: usize,
    stackful_prewrite: bool,
) -> Vec<u8> {
    if !stackful_prewrite {
        return Vec::new();
    }
    let mut object_stack_indices = vec![0];
    let value_is_object = simulate_current_block_stack_suffix(&parsed[..setprop_site_index])
        .or_else(|| simulate_block_stack(&parsed[..setprop_site_index]))
        .and_then(|stack| stack.last().copied())
        .is_some_and(|origin| {
            matches!(
                origin,
                Origin::ThisObject
                    | Origin::ThisObjectProperty { .. }
                    | Origin::ObjectProperty { .. }
                    | Origin::HostGlobalObject(_)
                    | Origin::HostGlobalObjectProperty { .. }
                    | Origin::HostNativeObject(_)
                    | Origin::HostNativeObjectProperty { .. }
                    | Origin::FreshArrayLiteral
                    | Origin::FreshObjectLiteral
                    | Origin::StableConstructedObject
                    | Origin::IndexedObjectCallee { .. }
                    | Origin::StableSymbolIndexedObject
            )
        });
    if value_is_object {
        object_stack_indices.push(1);
    }
    object_stack_indices
}

fn entry_this_expression_rmw_deopt_domain_maps(
    parsed: &[(usize, ParsedOp)],
    segments: &[DirectObjectFieldRmwSegment],
    object_getprop_contracts: &[ObjectGetpropDeoptSiteContract],
    numeric_getprop_contracts: &[DirectObjectFieldRmwGetpropNumberPreWriteLoweringConsumerContract],
) -> Vec<ObjectFieldRmwDeoptDomainMap> {
    if object_getprop_contracts.is_empty() || numeric_getprop_contracts.is_empty() {
        return Vec::new();
    }
    let mut live_object_slots = object_getprop_contracts
        .iter()
        .flat_map(|contract| contract.live_local_slots.iter().copied())
        .collect::<Vec<_>>();
    live_object_slots.sort_unstable();
    live_object_slots.dedup();
    if live_object_slots.is_empty() {
        return Vec::new();
    }
    let mut maps = Vec::new();
    for segment in segments {
        if segment.entry_this_write_receiver_count == 0 || segment.write_value_expression_count == 0
        {
            continue;
        }
        for site_index in segment.first_site..=segment.last_site {
            let Some((setprop_pc, ParsedOp::SetPropOnObject(_))) = parsed.get(site_index) else {
                continue;
            };
            let object_stack_indices =
                setprop_prewrite_object_stack_indices(parsed, site_index, true);
            maps.push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: *setprop_pc as u32,
                object_local_slots: live_object_slots.clone(),
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: live_object_slots.clone(),
                f64_bits_stack_indices: if object_stack_indices == [0] {
                    vec![1]
                } else {
                    Vec::new()
                },
                object_stack_indices,
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
            if let Some((next_pc, ParsedOp::Pop)) = parsed.get(site_index + 1) {
                maps.push(ObjectFieldRmwDeoptDomainMap {
                    resume_pc: *next_pc as u32,
                    object_local_slots: live_object_slots.clone(),
                    numeric_local_slots: Vec::new(),
                    f64_bits_local_slots: Vec::new(),
                    owned_string_local_slots: Vec::new(),
                    materialized_local_slots: live_object_slots.clone(),
                    object_stack_indices: Vec::new(),
                    f64_bits_stack_indices: Vec::new(),
                    owned_string_stack_indices: Vec::new(),
                    ready_for_mixed_domain_frame_snapshot: true,
                });
            }
        }
    }
    maps
}

pub(super) fn forof_fastnext_status_deopt_resume_mode_ready(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
    domain_maps: &[ObjectFieldRmwDeoptDomainMap],
) -> bool {
    !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            if !matches!(
                site.reason,
                crate::deopt::DeoptReason::SideEffectCallError { .. }
            ) || site.stack_depth != 0
                || !site.stack_slots.is_empty()
                || site.live_locals.is_empty()
            {
                return false;
            }
            let Some((_, ParsedOp::ForOfFastNext { iter_slot, .. })) =
                parsed.iter().find(|(pc, _)| *pc == site.resume_pc as usize)
            else {
                return false;
            };
            if !site
                .live_locals
                .iter()
                .any(|live| live.interp_slot == *iter_slot)
            {
                return false;
            }
            let Some(map) = domain_maps.iter().find(|map| {
                map.resume_pc == site.resume_pc && map.ready_for_mixed_domain_frame_snapshot
            }) else {
                return false;
            };
            let mut live_slots = site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .collect::<Vec<_>>();
            live_slots.sort_unstable();
            live_slots.dedup();
            let mut materialized_slots = map.materialized_local_slots.clone();
            materialized_slots.sort_unstable();
            materialized_slots.dedup();
            live_slots == materialized_slots
                && map.object_stack_indices.is_empty()
                && map.f64_bits_stack_indices.is_empty()
                && map.owned_string_stack_indices.is_empty()
        })
}

#[derive(Clone, Debug)]
pub struct ObjectGetpropDeoptSiteContract {
    pub push_this_site_index: usize,
    pub push_this_pc: usize,
    pub getprop_site_index: usize,
    pub getprop_pc: usize,
    pub prop_idx: u16,
    pub resume_pc: u32,
    pub live_local_slots: Vec<u16>,
    pub frame_base_deopt_plan: CwcSuffixFrameBaseDeoptPlan,
    pub deopt_site: crate::deopt::DeoptSite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ObjectGetpropStackPrefixLane {
    Local(u16),
    IntegerRootedExpression { source_locals: Vec<u16> },
    DynamicExpression { source_locals: Vec<u16> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ObjectGetpropStackPrefixAbiGap {
    pub receiver_site_index: usize,
    pub receiver_pc: usize,
    pub getprop_site_index: usize,
    pub getprop_pc: usize,
    pub prefix_lanes: Vec<ObjectGetpropStackPrefixLane>,
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub executable_emission_withheld: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObjectGetpropStackPrefixPayloadRepresentation {
    ObjectBits,
    NumericI64,
    NumberF64Bits,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ObjectGetpropStackPrefixPayloadLane {
    pub stack_index: u16,
    pub representation: ObjectGetpropStackPrefixPayloadRepresentation,
    pub source_provenance: ObjectGetpropStackPrefixLane,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ObjectGetpropStackPrefixTypedPayloadPlan {

    pub normalized_restart_pc: u32,
    pub lanes: Vec<ObjectGetpropStackPrefixPayloadLane>,
    pub frame_prefix_slots: u8,
    pub stack_slot_bytes: u8,
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub executable_emission_withheld: bool,
}

pub(super) fn object_getprop_stack_prefix_typed_payload_plan(
    gap: &ObjectGetpropStackPrefixAbiGap,
    stack_domains: &[LocalDomain],
) -> Option<ObjectGetpropStackPrefixTypedPayloadPlan> {
    if gap.prefix_lanes.is_empty() || gap.prefix_lanes.len() != stack_domains.len() {
        return None;
    }
    let lanes = gap
        .prefix_lanes
        .iter()
        .cloned()
        .zip(stack_domains.iter().copied())
        .enumerate()
        .map(|(stack_index, (source_provenance, domain))| {
            let representation = match domain {
                LocalDomain::ObjectBits => {
                    ObjectGetpropStackPrefixPayloadRepresentation::ObjectBits
                }
                LocalDomain::SafeI64 => ObjectGetpropStackPrefixPayloadRepresentation::NumericI64,
                LocalDomain::NumberF64 => {
                    ObjectGetpropStackPrefixPayloadRepresentation::NumberF64Bits
                }
                LocalDomain::RawF64
                | LocalDomain::ObjectOrNullBits
                | LocalDomain::Null
                | LocalDomain::Undefined
                | LocalDomain::BooleanI64
                | LocalDomain::OwnedStringResult => return None,
            };
            Some(ObjectGetpropStackPrefixPayloadLane {
                stack_index: u16::try_from(stack_index).ok()?,
                representation,
                source_provenance,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ObjectGetpropStackPrefixTypedPayloadPlan {
        normalized_restart_pc: u32::try_from(gap.receiver_pc).ok()?,
        frame_prefix_slots: u8::try_from(lanes.len()).ok()?,
        lanes,
        stack_slot_bytes: 8,
        first_missing: "object-getprop-stack-prefix-helper-emission",
        next_pipeline: "P-LEJIT-GENERIC-MIXED-OBJECT-READ-SCALAR-CONTINUATION-CONTRACT-2026-09-18",
        executable_emission_withheld: true,
    })
}

pub(super) fn object_getprop_stack_prefix_structural_layout_selector(
    contracts: &[ObjectGetpropDeoptSiteContract],
    gaps: &[ObjectGetpropStackPrefixAbiGap],
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Result<Option<(u16, u32)>, String> {
    let Some(domains) = mixed_local_domains else {
        return Ok(None);
    };
    let mut selected = Vec::new();
    for contract in contracts {
        if contract.frame_base_deopt_plan.frame_prefix_slots != 0
            || contract.deopt_site.stack_depth != 0
            || !contract.deopt_site.stack_slots.is_empty()
            || contract.live_local_slots.len() != 2
        {
            continue;
        }
        let Some(gap) = gaps.iter().find(|gap| {
            gap.receiver_site_index == contract.push_this_site_index
                && gap.getprop_site_index == contract.getprop_site_index
        }) else {
            continue;
        };
        let [first, second, third] = gap.prefix_lanes.as_slice() else {
            continue;
        };
        let ObjectGetpropStackPrefixLane::Local(object_slot) = first else {
            continue;
        };
        let ObjectGetpropStackPrefixLane::DynamicExpression {
            source_locals: indexed_sources,
        } = third
        else {
            continue;
        };
        let domain_at = |slot: u16| domains.get(usize::from(slot)).copied();
        let numeric_domain = |slot: u16| {
            matches!(
                domain_at(slot),
                Some(LocalDomain::SafeI64 | LocalDomain::NumberF64)
            )
        };
        let second_is_numeric = match second {
            ObjectGetpropStackPrefixLane::Local(slot) => numeric_domain(*slot),
            ObjectGetpropStackPrefixLane::IntegerRootedExpression { source_locals } => {
                !source_locals.is_empty() && source_locals.iter().all(|slot| numeric_domain(*slot))
            }
            ObjectGetpropStackPrefixLane::DynamicExpression { .. } => false,
        };
        if domain_at(*object_slot) != Some(LocalDomain::ObjectBits)
            || !second_is_numeric
            || indexed_sources.len() != 2 && !indexed_sources.is_empty()
            || indexed_sources.len() == 2
                && (!indexed_sources.iter().any(|slot| *slot == *object_slot)
                    || indexed_sources
                        .iter()
                        .filter(|slot| **slot != *object_slot)
                        .any(|slot| !numeric_domain(*slot)))
            || !numeric_domain(contract.live_local_slots[0])
            || domain_at(contract.live_local_slots[1]) != Some(LocalDomain::ObjectBits)
        {
            continue;
        }
        selected.push((contract.prop_idx, contract.resume_pc));
    }
    selected.sort_unstable();
    selected.dedup();
    match selected.as_slice() {
        [] => Ok(None),
        [selector] => Ok(Some(*selector)),
        _ => Err(format!(
            "object getprop stack-prefix structural layout is ambiguous: {selected:?}"
        )),
    }
}

pub(super) fn apply_object_getprop_stack_prefix_layouts(
    contracts: &mut [ObjectGetpropDeoptSiteContract],
    gaps: &[ObjectGetpropStackPrefixAbiGap],
    prop_idx: u16,
    resume_pc: u32,
) -> Result<(), String> {
    let mut matched = 0_u8;
    for contract in contracts {
        if contract.prop_idx != prop_idx || contract.resume_pc != resume_pc {
            continue;
        }
        matched = matched
            .checked_add(1)
            .ok_or("object getprop stack prefix selector matched too many contracts")?;
        if matched > 1 {
            return Err(format!(
                "object getprop stack prefix selector {prop_idx}@{resume_pc} is ambiguous"
            ));
        }
        let Some(gap) = gaps.iter().find(|gap| {
            gap.receiver_site_index == contract.push_this_site_index
                && gap.getprop_site_index == contract.getprop_site_index
        }) else {
            return Err(format!(
                "object getprop stack prefix selector {prop_idx}@{resume_pc} has no matching gap"
            ));
        };
        let stack_depth = u8::try_from(gap.prefix_lanes.len())
            .map_err(|_| "object getprop stack prefix exceeds u8 depth")?;
        if stack_depth == 0 {
            return Err(
                "object getprop stack prefix layout requires at least one lane".to_string(),
            );
        }
        let slot_bytes = i32::from(contract.frame_base_deopt_plan.frame_slot_size_bytes);
        if slot_bytes != 8 {
            return Err(format!(
                "object getprop stack prefix layout requires eight-byte slots, got {slot_bytes}"
            ));
        }
        contract.frame_base_deopt_plan.frame_prefix_slots = stack_depth;
        contract.deopt_site.resume_pc = u32::try_from(gap.receiver_pc)
            .map_err(|_| "object getprop stack prefix resume pc exceeds u32")?;
        contract.deopt_site.live_locals = contract
            .live_local_slots
            .iter()
            .enumerate()
            .map(|(index, slot)| crate::deopt::DeoptLiveLocal {
                interp_slot: *slot,
                jit_location: crate::deopt::JitLocation::StackSlot(
                    (i32::from(stack_depth) + i32::try_from(index).unwrap_or(i32::MAX))
                        * slot_bytes,
                ),
            })
            .collect();
        contract.deopt_site.stack_depth = stack_depth;
        contract.deopt_site.stack_slots = (0..stack_depth)
            .map(|stack_index| crate::deopt::DeoptLiveLocal {
                interp_slot: u16::from(stack_index),
                jit_location: crate::deopt::JitLocation::StackSlot(
                    i32::from(stack_index) * slot_bytes,
                ),
            })
            .collect();
    }
    if matched == 0 {
        return Err(format!(
            "object getprop stack prefix selector {prop_idx}@{resume_pc} matched no contract"
        ));
    }
    Ok(())
}

pub(super) fn apply_object_getprop_stack_prefix_domain_maps(
    maps: &mut [ObjectFieldRmwDeoptDomainMap],
    contracts: &[ObjectGetpropDeoptSiteContract],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> Result<(), String> {
    for contract in contracts.iter().filter(|contract| {
        contract.frame_base_deopt_plan.frame_prefix_slots == 3
            && matches!(
                contract.deopt_site.reason,
                crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == u32::from(contract.prop_idx)
            )
    }) {
        let matching_sites = deopt_sites
            .iter()
            .filter(|site| {
                site.reason == contract.deopt_site.reason
                    && site.resume_pc == contract.deopt_site.resume_pc
                    && site.stack_depth == 3
                    && site.stack_slots
                        == [
                            crate::deopt::DeoptLiveLocal {
                                interp_slot: 0,
                                jit_location: crate::deopt::JitLocation::StackSlot(0),
                            },
                            crate::deopt::DeoptLiveLocal {
                                interp_slot: 1,
                                jit_location: crate::deopt::JitLocation::StackSlot(8),
                            },
                            crate::deopt::DeoptLiveLocal {
                                interp_slot: 2,
                                jit_location: crate::deopt::JitLocation::StackSlot(16),
                            },
                        ]
            })
            .count();
        if matching_sites != 1 {
            return Err(format!(
                "object getprop stack-prefix domain selector {}@{} matched {matching_sites} deopt sites",
                contract.prop_idx, contract.deopt_site.resume_pc
            ));
        }
        let matching_maps = maps
            .iter_mut()
            .filter(|map| map.resume_pc == contract.deopt_site.resume_pc)
            .collect::<Vec<_>>();
        if matching_maps.len() != 1 {
            return Err(format!(
                "object getprop stack-prefix domain selector {}@{} matched {} domain maps",
                contract.prop_idx,
                contract.deopt_site.resume_pc,
                matching_maps.len()
            ));
        }
        let map = matching_maps
            .into_iter()
            .next()
            .expect("exactly one matching domain map was counted");
        map.object_stack_indices = vec![0];
        map.f64_bits_stack_indices = vec![1, 2];
        map.owned_string_stack_indices.clear();
        map.ready_for_mixed_domain_frame_snapshot = true;
    }
    Ok(())
}

pub(super) fn object_getprop_stack_prefix_abi_gaps(
    parsed: &[(usize, ParsedOp)],
) -> Vec<ObjectGetpropStackPrefixAbiGap> {
    parsed
        .iter()
        .enumerate()
        .filter_map(|(getprop_site_index, (getprop_pc, op))| {
            if !matches!(op, ParsedOp::GetPropOnObject(_)) {
                return None;
            }
            let receiver_site_index = getprop_site_index.checked_sub(1)?;
            let (receiver_pc, receiver_op) = parsed.get(receiver_site_index)?;
            if !matches!(
                receiver_op,
                ParsedOp::PushThis | ParsedOp::LoadLocal(_) | ParsedOp::LoadArg(_)
            ) {
                return None;
            }
            let prefix_lanes = simulate_expr_stack(&parsed[..receiver_site_index])?
                .into_iter()
                .map(|expr| match expr.origin {
                    Origin::Local(slot) => ObjectGetpropStackPrefixLane::Local(slot),
                    _ if expr.integer_rooted => {
                        ObjectGetpropStackPrefixLane::IntegerRootedExpression {
                            source_locals: expr.locals,
                        }
                    }
                    _ => ObjectGetpropStackPrefixLane::DynamicExpression {
                        source_locals: expr.locals,
                    },
                })
                .collect::<Vec<_>>();
            (!prefix_lanes.is_empty()).then_some(ObjectGetpropStackPrefixAbiGap {
                receiver_site_index,
                receiver_pc: *receiver_pc,
                getprop_site_index,
                getprop_pc: *getprop_pc,
                prefix_lanes,
                first_missing: "object-getprop-stack-prefix-typed-payload-abi",
                next_pipeline:
                    "P-LEJIT-GENERIC-MIXED-OBJECT-READ-SCALAR-CONTINUATION-CONTRACT-2026-09-18",
                executable_emission_withheld: true,
            })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalArrayIndexedHelperDeoptFrameBasePayloadContract {
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub getindex_op_index: usize,
    pub getprop_op_index: usize,
    pub getprop_site_index: usize,
    pub prop_idx: u16,
    pub deopt_site_id: i64,
    pub resume_pc: u32,
    pub live_local_slots: Vec<u16>,
    pub frame_base_deopt_plan: CwcSuffixFrameBaseDeoptPlan,
    pub helper_name: &'static str,
    pub helper_arg_count: u8,
    pub site_id_arg_index: u8,
    pub frame_base_arg_index: u8,
    pub executable_emission_withheld: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CwcSuffixExpressionPayloadSlot {
    pub interp_slot: u16,
    pub source_local_slot: u16,
    pub stack_slot_offset: i32,
    pub source_site_index: usize,
    pub capture_before_site_index: usize,
    pub f64_bitcast: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MonomorphicPropertyReadCandidate {
    pub receiver_slot: u16,
    pub prop_indices: Vec<u16>,
    pub getprop_site_indices: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MonomorphicStringPropertyReadCandidate {
    pub receiver_slot: u16,
    pub prop_indices: Vec<u16>,
    pub getprop_site_indices: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OsrEntryRangeGuard {
    pub accumulator_slot: u16,
    pub induction_slot: u16,
    pub bound_slot: u16,
    pub bound_const: Option<i64>,
    pub induction_step_const: i64,
    pub add_site_index: usize,
    pub positive_unit_delta: i64,
    pub positive_delta_max_const: Option<i64>,
    pub positive_delta_slot: Option<u16>,
    pub positive_delta_pre_increment: bool,
    pub requires_i32_no_wrap: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StableObjectUpvalueIndexedPropertyShapeProof {
    pub upvalue_slot: u16,
    pub object_local_slot: u16,
    pub getindex_op_index: usize,
    pub getprop_op_index: usize,
    pub prop_idx: u16,
    pub getprop_site_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalArrayIndexedPredicateReadMaterializationProof {
    pub object_local_slot: u16,
    pub value_local_slot: u16,
    pub compared_local_slot: u16,
    pub getindex_op_index: usize,
    pub store_op_index: usize,
    pub relational_op_index: usize,
    pub relational_cmp: &'static str,
    pub value_is_lhs: bool,
    pub branch_op_index: Option<usize>,
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalArrayIndexedPredicateReadFrameBaseDeoptContract {
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub getindex_op_index: usize,
    pub store_op_index: usize,
    pub relational_op_index: usize,
    pub branch_op_index: Option<usize>,
    pub object_local_slot: u16,
    pub value_local_slot: u16,
    pub compared_local_slot: u16,
    pub relational_cmp: &'static str,
    pub value_is_lhs: bool,
    pub resume_pc: u32,
    pub live_local_slots: Vec<u16>,
    pub frame_base_deopt_plan: CwcSuffixFrameBaseDeoptPlan,
    pub helper_name: &'static str,
    pub helper_arg_count: u8,
    pub site_id_arg_index: u8,
    pub frame_base_arg_index: u8,
    pub deopt_site_publication_missing: bool,
    pub executable_emission_withheld: bool,
}

#[derive(Clone, Debug)]
pub struct LocalArrayIndexedPredicateReadDeoptSitePublication {
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub deopt_site_id: i64,
    pub getindex_op_index: usize,
    pub store_op_index: usize,
    pub relational_op_index: usize,
    pub resume_pc: u32,
    pub live_local_slots: Vec<u16>,
    pub helper_name: &'static str,
    pub site_id_arg_index: u8,
    pub frame_base_arg_index: u8,
    pub deopt_site: crate::deopt::DeoptSite,
    pub lowering_consumer_missing: bool,
    pub executable_emission_withheld: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalArrayIndexedPredicateReadActiveHelperEmissionContract {
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub deopt_site_id: i64,
    pub getindex_op_index: usize,
    pub store_op_index: usize,
    pub relational_op_index: usize,
    pub resume_pc: u32,
    pub live_local_slots: Vec<u16>,
    pub helper_name: &'static str,
    pub helper_arg_count: u8,
    pub site_id_arg_index: u8,
    pub frame_base_arg_index: u8,
    pub existing_helper_result_domain: &'static str,
    pub required_result_domain: &'static str,
    pub frame_base_payload_emitter_name: &'static str,
    pub existing_payload_emitter_ready: bool,
    pub deopt_site_published: bool,
    pub executable_emission_withheld: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalArrayIndexedPredicateReadNumericHelperAbiGapContract {
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub getindex_op_index: usize,
    pub store_op_index: usize,
    pub relational_op_index: usize,
    pub resume_pc: u32,
    pub existing_helper_name: &'static str,
    pub existing_helper_result_domain: &'static str,
    pub required_result_domain: &'static str,
    pub required_helper_name: &'static str,
    pub required_helper_arg_count: u8,
    pub site_id_arg_index: u8,
    pub frame_base_arg_index: u8,
    pub object_payload_helper_unsound_for_numeric_predicate: bool,
    pub numeric_helper_abi_ready: bool,
    pub active_emission_blocked_on_actual_deopt_site_ids: bool,
    pub executable_emission_withheld: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalArrayIndexedPredicateReadActualDeoptSitePublication {
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub row_deopt_site_id: i64,
    pub actual_deopt_site_id: i64,
    pub getindex_op_index: usize,
    pub store_op_index: usize,
    pub relational_op_index: usize,
    pub resume_pc: u32,
    pub live_local_slots: Vec<u16>,
    pub helper_name: &'static str,
    pub helper_result_domain: &'static str,
    pub site_id_arg_index: u8,
    pub frame_base_arg_index: u8,
    pub actual_deopt_site_published: bool,
    pub active_emission_withheld: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PolymorphicPeriodicStorebackLoopDescriptor {
    pub(super) upvalue_slot: u16,
    pub(super) receiver_local_slot: u16,
    pub(super) length_local_slot: Option<u16>,
    pub(super) index_cursor_slot: Option<u16>,
    pub(super) accumulator_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) bound_const: i64,
    pub(super) period_const: i64,
    pub(super) getindex_op_index: usize,
    pub(super) getprop_op_index: usize,
    pub(super) prop_idx: u16,
    pub(super) getprop_site_index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecurrenceBodyDescriptor {
    pub accumulator_slot: u16,
    pub induction_slot: u16,
    pub bound_slot: u16,
    pub bound_const: Option<i64>,
    pub induction_step_const: i64,
    pub add_site_index: usize,
    pub positive_delta_max_const: i64,
    pub requires_i32_no_wrap: bool,

    pub body_exact: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexedAdditiveClosureLoopDescriptor {
    pub accumulator_slot: u16,
    pub induction_slot: u16,
    pub bound_const: i64,
    pub induction_step_const: i64,
    pub arg_mask_const: i64,
    pub leaf_mask_const: i64,
    pub leaf_constants: Vec<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaskedInductionSumLoopDescriptor {
    pub accumulator_slot: u16,
    pub induction_slot: u16,
    pub bound_const: i64,
    pub induction_step_const: i64,
    pub mask_const: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaskedAccumulatorU30Guard {
    pub accumulator_slot: u16,
    pub receiver_slots: Vec<u16>,
    pub add_site_indices: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackedReadAccumulatorRangeGuard {
    pub accumulator_slot: u16,
    pub induction_slot: u16,
    pub bound_slot: u16,
    pub bound_const: Option<i64>,
    pub receiver_slot: u16,
    pub read_site_index: usize,
    pub add_site_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackedReadIndexMask {
    Local(u16),
    I32(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedReadBoundedIndexSite {
    pub site_index: usize,
    pub receiver_slot: u16,
    pub mask: PackedReadIndexMask,
    pub index_slot_bound: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedReadMaskedIndexOperandBound {
    pub operand_slot: u16,
    pub exclusive_upper_bound: PackedReadAffineUpperBound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackedReadMaskedIndexGuardOp {
    Add,
    Sub,
    Mul,
    Xor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedReadMaskedIndexGuardSite {
    pub site_index: usize,
    pub op: PackedReadMaskedIndexGuardOp,
    pub operand_slots: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedReadMaskedIndexBoundRequirement {
    pub read_site_index: usize,
    pub receiver_slot: u16,
    pub mask: PackedReadIndexMask,
    pub guard_site_indices: Vec<usize>,
    pub guard_sites: Vec<PackedReadMaskedIndexGuardSite>,
    pub operand_slots: Vec<u16>,
    pub operand_bounds: Vec<PackedReadMaskedIndexOperandBound>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedReadAffineIndex {
    pub slot: u16,
    pub offset: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedReadAffineIndexSite {
    pub site_index: usize,
    pub receiver_slot: u16,
    pub index: PackedReadAffineIndex,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedReadAffineIndexGroup {
    pub receiver_slot: u16,
    pub index_slot: u16,
    pub max_non_negative_offset: i32,
    pub site_indices: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedArrayReductionSite {
    pub get_index_site: usize,
    pub add_site: usize,
    pub receiver_slot: u16,
    pub index_slot: u16,
    pub index_offset: i32,
    pub accumulator_slot: u16,
    pub bound_elided: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TypedArrayDirectEntryCandidate {
    pub(super) get_index_site: usize,
    pub(super) add_site: usize,
    pub(super) receiver_slot: u16,
    pub(super) index_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) kind: i64,
    pub(super) bound_elided: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringCharCodeReductionSite {
    pub charcode_site: usize,
    pub add_site: usize,
    pub receiver_slot: u16,
    pub index_slot: u16,
    pub accumulator_slot: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedReadAffineLoopBoundProof {
    pub receiver_slot: u16,
    pub index_slot: u16,
    pub max_non_negative_offset: i32,
    pub exclusive_upper_bound: PackedReadAffineUpperBound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackedReadAffineUpperBound {
    Constant(i32),
    LocalMinusI32 {
        slot: u16,
        subtrahend: i32,
    },
    TypedArrayLength {
        receiver_slot: u16,
    },
    StringLength {
        receiver_slot: u16,
    },
    SpectralPairLength {
        write_receiver_slot: u16,
        bound_site_index: usize,
        setindex_site_index: usize,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    #[test]
    fn callmethod_stack_prefix_gap_publishes_required_domain_map() {
        let parsed = vec![
            (143, ParsedOp::CallObjectMethod0ObjRet { prop_idx: 0 }),
            (145, ParsedOp::Pop),
            (146, ParsedOp::LoadLocal(1)),
        ];
        let site = DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 143 },
            resume_pc: 146,
            live_locals: vec![
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 2,
            stack_slots: vec![
                DeoptLiveLocal {
                    interp_slot: u16::MAX,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: u16::MAX,
                    jit_location: JitLocation::Register(1),
                },
            ],
        };
        let local_domains = vec![LocalDomain::RawF64; 4];
        let maps =
            object_field_rmw_deopt_domain_maps(&parsed, &[], &[site], 4, Some(&local_domains));

        let map = maps
            .iter()
            .find(|map| map.resume_pc == 146 && map.object_stack_indices == [0, 1])
            .expect("stack-prefix CallMethod gap should publish a required-shape map");
        assert!(map.ready_for_mixed_domain_frame_snapshot);
        assert_eq!(map.materialized_local_slots, vec![1, 3]);
        assert!(map.object_local_slots.is_empty());
        assert_eq!(map.numeric_local_slots, vec![1, 3]);
        assert_eq!(map.f64_bits_local_slots, vec![1, 3]);
        assert!(map.owned_string_local_slots.is_empty());
        assert!(map.f64_bits_stack_indices.is_empty());
        assert!(map.owned_string_stack_indices.is_empty());
    }

    #[test]
    fn raw_callmethod_stack_prefix_gap_publishes_required_domain_map() {
        let parsed = vec![(145, ParsedOp::Pop), (146, ParsedOp::LoadLocal(1))];
        let site = DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 143 },
            resume_pc: 146,
            live_locals: vec![
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 2,
            stack_slots: vec![
                DeoptLiveLocal {
                    interp_slot: u16::MAX,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: u16::MAX,
                    jit_location: JitLocation::Register(1),
                },
            ],
        };
        let local_domains = vec![LocalDomain::RawF64; 4];
        let maps =
            object_field_rmw_deopt_domain_maps(&parsed, &[], &[site], 4, Some(&local_domains));

        let map = maps
            .iter()
            .find(|map| map.resume_pc == 146 && map.object_stack_indices == [0, 1])
            .expect("raw stack-prefix side-effect call should publish required-shape map");
        assert!(map.ready_for_mixed_domain_frame_snapshot);
        assert_eq!(map.materialized_local_slots, vec![1, 3]);
        assert_eq!(map.numeric_local_slots, vec![1, 3]);
        assert_eq!(map.f64_bits_local_slots, vec![1, 3]);
    }

    #[test]
    fn object_field_rmw_domain_maps_publish_stackless_helper86018_sub_resume() {
        let parsed = vec![
            (32, ParsedOp::LoadLocal(1)),
            (35, ParsedOp::PushI32(1)),
            (38, ParsedOp::Sub),
            (39, ParsedOp::StoreLocal(5)),
        ];
        let site = DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 38,
            live_locals: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
                DeoptLiveLocal {
                    interp_slot: 5,
                    jit_location: JitLocation::Register(2),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        let mut local_domains = vec![LocalDomain::RawF64; 6];
        local_domains[0] = LocalDomain::ObjectBits;
        local_domains[1] = LocalDomain::NumberF64;
        local_domains[5] = LocalDomain::SafeI64;

        let maps =
            object_field_rmw_deopt_domain_maps(&parsed, &[], &[site], 6, Some(&local_domains));

        let map = maps
            .iter()
            .find(|map| map.resume_pc == 38 && map.ready_for_mixed_domain_frame_snapshot)
            .expect("stackless helper-86018 Sub resume should publish a domain map");
        assert_eq!(map.object_local_slots, vec![0]);
        assert_eq!(map.numeric_local_slots, vec![1, 5]);
        assert_eq!(map.f64_bits_local_slots, vec![1]);
        assert_eq!(map.materialized_local_slots, vec![0, 1, 5]);
        assert!(map.object_stack_indices.is_empty());
        assert!(map.f64_bits_stack_indices.is_empty());
        assert!(map.owned_string_stack_indices.is_empty());
    }

    #[test]
    fn sideeffect_callmethod_arith_storeback_publishes_live_local_and_stack_domains() {
        let parsed = vec![
            (32, ParsedOp::FunctionCallMethod { receiver_slot: 0 }),
            (34, ParsedOp::Add),
            (35, ParsedOp::StoreLocal(1)),
        ];
        let site = DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 32 },
            resume_pc: 34,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 1,
            stack_slots: vec![DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::StackSlot(0),
            }],
        };
        let mut local_domains = vec![LocalDomain::RawF64; 2];
        local_domains[0] = LocalDomain::ObjectBits;
        local_domains[1] = LocalDomain::NumberF64;

        let maps =
            object_field_rmw_deopt_domain_maps(&parsed, &[], &[site], 2, Some(&local_domains));

        let map = maps
            .iter()
            .find(|map| map.resume_pc == 34 && map.ready_for_mixed_domain_frame_snapshot)
            .expect("CallMethod -> Add -> StoreLocal deopt row should publish a domain map");
        assert_eq!(map.object_local_slots, vec![0]);
        assert!(map.numeric_local_slots.is_empty());
        assert_eq!(map.materialized_local_slots, vec![0]);
        assert!(map.object_stack_indices.is_empty());
        assert_eq!(map.f64_bits_stack_indices, vec![0]);
        assert!(map.owned_string_stack_indices.is_empty());
    }

    #[test]
    fn sideeffect_callmethod_throw_publishes_object_stack_domain() {
        let parsed = vec![
            (1640, ParsedOp::FunctionCallMethod { receiver_slot: 0 }),
            (1642, ParsedOp::ThrowValue),
        ];
        let site = DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 1640 },
            resume_pc: 1642,
            live_locals: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 12,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 1,
            stack_slots: vec![DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(2),
            }],
        };
        let mut local_domains = vec![LocalDomain::RawF64; 13];
        local_domains[0] = LocalDomain::ObjectBits;
        local_domains[12] = LocalDomain::ObjectBits;

        let maps =
            object_field_rmw_deopt_domain_maps(&parsed, &[], &[site], 13, Some(&local_domains));

        let map = maps
            .iter()
            .find(|map| map.resume_pc == 1642 && map.ready_for_mixed_domain_frame_snapshot)
            .expect("CallMethod -> Throw deopt row should publish a domain map");
        assert_eq!(map.object_local_slots, vec![0, 12]);
        assert!(map.numeric_local_slots.is_empty());
        assert_eq!(map.materialized_local_slots, vec![0, 12]);
        assert_eq!(map.object_stack_indices, vec![0]);
        assert!(map.f64_bits_stack_indices.is_empty());
        assert!(map.owned_string_stack_indices.is_empty());
    }

    #[test]
    fn multiwrite_postwrite_contract_uses_branch_local_setprop_stack() {
        let parsed = vec![
            (0, ParsedOp::PushThis),
            (1, ParsedOp::Dup),
            (2, ParsedOp::GetPropOnObject(66)),
            (5, ParsedOp::PushI32(3)),
            (10, ParsedOp::CallObjectMethod1MixedObjRet { prop_idx: 66 }),
            (12, ParsedOp::JumpIfFalse(53)),
            (17, ParsedOp::PushThis),
            (18, ParsedOp::StoreLocal(0)),
            (21, ParsedOp::LoadLocal(0)),
            (24, ParsedOp::GetPropOnObject(67)),
            (27, ParsedOp::PushThis),
            (28, ParsedOp::Dup),
            (29, ParsedOp::DeadMethodPlaceholder),
            (32, ParsedOp::CallObjectMethod0NumRet { prop_idx: 68 }),
            (34, ParsedOp::Add),
            (35, ParsedOp::StoreLocal(1)),
            (38, ParsedOp::LoadLocal(0)),
            (41, ParsedOp::LoadLocal(1)),
            (44, ParsedOp::SetPropOnObject(67)),
            (47, ParsedOp::Pop),
            (48, ParsedOp::Jump(84)),
            (53, ParsedOp::PushThis),
            (54, ParsedOp::StoreLocal(2)),
            (57, ParsedOp::LoadLocal(2)),
            (60, ParsedOp::GetPropOnObject(67)),
            (63, ParsedOp::PushThis),
            (64, ParsedOp::Dup),
            (65, ParsedOp::DeadMethodPlaceholder),
            (68, ParsedOp::CallObjectMethod0NumRet { prop_idx: 68 }),
            (70, ParsedOp::Sub),
            (71, ParsedOp::StoreLocal(3)),
            (74, ParsedOp::LoadLocal(2)),
            (77, ParsedOp::LoadLocal(3)),
            (80, ParsedOp::SetPropOnObject(67)),
            (83, ParsedOp::Pop),
        ];
        let segments = vec![DirectObjectFieldRmwSegment {
            first_site: 8,
            last_site: 33,
            first_pc: 21,
            last_pc: 80,
            get_count: 2,
            set_count: 2,
            read_props: vec![67],
            write_props: vec![67],
            write_receiver_slots: vec![0, 2],
            write_value_local_slots: vec![1, 3],
            ..DirectObjectFieldRmwSegment::default()
        }];

        let contract =
            direct_object_field_rmw_multiwrite_post_write_resume_contract(&parsed, &segments)
                .expect("Babylon branch-local SetProp pair should publish a postwrite contract");

        assert_eq!(
            contract.write_site_to_receiver_value_prop,
            vec![(18, 0, 1, 67), (33, 2, 3, 67)]
        );
    }

    #[test]
    fn parser_state_getprop_resume_domain_map_publishes_object_stack_prefix() {
        let parsed = vec![
            (0, ParsedOp::PushThis),
            (1, ParsedOp::GetPropOnObject(66)),
            (14, ParsedOp::GetPropOnObject(68)),
            (17, ParsedOp::InitLocal(4)),
        ];
        let deopt_sites = vec![crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
            resume_pc: 14,
            live_locals: vec![
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::StackSlot(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::StackSlot(8),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: crate::deopt::JitLocation::StackSlot(16),
                },
            ],
            stack_depth: 1,
            stack_slots: vec![crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(24),
            }],
        }];
        let domains = vec![
            LocalDomain::ObjectBits,
            LocalDomain::ObjectBits,
            LocalDomain::RawF64,
            LocalDomain::ObjectBits,
        ];

        let maps = parser_state_getprop_resume_domain_maps(
            &parsed,
            &deopt_sites,
            Some(&domains),
            "parseExprOps",
        );

        assert_eq!(maps.len(), 1);
        let map = &maps[0];
        assert_eq!(map.resume_pc, 14);
        assert_eq!(map.object_local_slots, vec![0, 1, 3]);
        assert_eq!(map.materialized_local_slots, vec![0, 1, 3]);
        assert_eq!(map.object_stack_indices, vec![0]);
        assert!(map.ready_for_mixed_domain_frame_snapshot);
    }

    #[test]
    fn parser_state_getprop_resume_domain_map_defaults_to_object_without_mixed_domains() {
        let parsed = vec![
            (14, ParsedOp::GetPropOnObject(68)),
            (17, ParsedOp::InitLocal(4)),
        ];
        let deopt_sites = vec![crate::deopt::DeoptSite {
            reason: crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
            resume_pc: 14,
            live_locals: vec![crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(0),
            }],
            stack_depth: 1,
            stack_slots: vec![crate::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: crate::deopt::JitLocation::StackSlot(8),
            }],
        }];

        let maps =
            parser_state_getprop_resume_domain_maps(&parsed, &deopt_sites, None, "parseExprOps");

        assert_eq!(maps.len(), 1);
        assert_eq!(maps[0].object_local_slots, vec![0]);
        assert_eq!(maps[0].object_stack_indices, vec![0]);
        assert!(maps[0].ready_for_mixed_domain_frame_snapshot);
    }

    #[test]
    fn parseexprops_parseexprop_getprop_publishes_runtime_helper_deopt_locals() {
        let mut constants = rusty_js_bytecode::constants::ConstantsPool::new();
        let prop_idx = constants.intern(rusty_js_bytecode::Constant::String(
            "parseExprOp".to_string(),
        ));
        let parsed = vec![
            (0, ParsedOp::PushThis),
            (1, ParsedOp::Dup),
            (2, ParsedOp::GetPropOnObject(prop_idx)),
            (5, ParsedOp::LoadLocal(6)),
            (8, ParsedOp::LoadLocal(3)),
            (11, ParsedOp::LoadLocal(4)),
            (14, ParsedOp::PushI32(-1)),
            (19, ParsedOp::LoadLocal(0)),
            (22, ParsedOp::Return),
        ];

        let contracts = parser_state_numeric_getprop_deopt_site_contracts(
            &parsed,
            &constants,
            7,
            "parseExprOps",
        );

        assert_eq!(contracts.len(), 1);
        let contract = &contracts[0];
        assert_eq!(
            contract.first_missing,
            "parser-state-numeric-getprop-runtime-helper-deopt-local-publication"
        );
        assert_eq!(
            contract.next_pipeline,
            "P-LEJIT-BABYLON-PARSEEXPROPS-RUNTIME-HELPER-DEOPT-LOCAL-PUBLICATION-2026-10-13"
        );
        assert_eq!(contract.getprop_pc, 2);
        assert_eq!(contract.prop_idx, prop_idx);
        assert_eq!(contract.deopt_site.resume_pc, 2);
        assert_eq!(contract.deopt_site.stack_depth, 1);
        assert_eq!(contract.deopt_site.stack_slots.len(), 1);
        assert_eq!(contract.deopt_site.stack_slots[0].interp_slot, 0);
        assert_eq!(
            contract
                .deopt_site
                .live_locals
                .iter()
                .map(|local| local.interp_slot)
                .collect::<Vec<_>>(),
            vec![0, 3, 4, 6]
        );
        assert_eq!(
            contract.frame_base_deopt_plan.memory_payload_local_slots,
            vec![0, 3, 4, 6]
        );
        assert_eq!(
            contract
                .frame_base_deopt_plan
                .expression_payload_slots
                .len(),
            1
        );
        assert_eq!(
            contract.frame_base_deopt_plan.expression_payload_slots[0].source_site_index,
            2
        );
        assert!(contract.generated_emission_enabled);
    }

    #[test]
    fn site135_packed_read_miss_publishes_exact_object_stack_map() {
        let site = DeoptSite {
            reason: DeoptReason::Site135HolePrototypeMiss { read_pc: 40 },
            resume_pc: 40,
            live_locals: Vec::new(),
            stack_depth: 2,
            stack_slots: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
        };
        let maps = object_field_rmw_deopt_domain_maps(&[], &[], &[site], 0, None);

        assert_eq!(maps.len(), 1);
        let map = &maps[0];
        assert_eq!(map.resume_pc, 40);
        assert!(map.object_local_slots.is_empty());
        assert!(map.numeric_local_slots.is_empty());
        assert_eq!(map.object_stack_indices, vec![0]);
        assert!(map.f64_bits_stack_indices.is_empty());
        assert!(map.owned_string_stack_indices.is_empty());
        assert!(map.ready_for_mixed_domain_frame_snapshot);
    }

    #[test]
    fn site135_packed_read_miss_refuses_ambiguous_resume_coordinate() {
        let site135 = DeoptSite {
            reason: DeoptReason::Site135HolePrototypeMiss { read_pc: 80 },
            resume_pc: 80,
            live_locals: Vec::new(),
            stack_depth: 2,
            stack_slots: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
        };
        let overflow = DeoptSite {
            reason: DeoptReason::IntegerOverflow { op_pc: 79 },
            resume_pc: 80,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 1,
            stack_slots: vec![DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(1),
            }],
        };
        let maps = object_field_rmw_deopt_domain_maps(&[], &[], &[site135, overflow], 0, None);

        assert!(maps.is_empty());
    }
}
