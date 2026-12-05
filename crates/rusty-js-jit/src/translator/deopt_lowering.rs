
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F64, I64};
use cranelift_codegen::ir::{
    FuncRef, InstBuilder, MemFlags, StackSlotData, StackSlotKind, Value as ClValue,
};
use cranelift_frontend::{FunctionBuilder, Variable};
use rusty_js_bytecode::op::instruction_len_at;

use super::admission_rewrite::{
    call_direct_pop_resume_pc, first_read_local_slots, parsed_op_window,
    status_deopt_resume_live_slots,
};
use super::admission_types::{CallDirectPopSideEffectSite, ParsedOp};
use super::domain::LocalDomain;
use super::domain_lowering::domain_value_to_i64;
use super::object_rmw_contracts::{
    call_direct0_value_store_dead_deopt_site_from_candidate,
    call_direct0_value_store_dead_frame_base_deopt_plan, cwc_suffix_deopt_site_candidate,
    direct_object_field_rmw_post_write_frame_base_deopt_site,
    direct_object_field_rmw_pre_write_frame_base_deopt_site,
    direct_object_field_rmw_segment_deopt_site_from_contract,
    local_array_indexed_helper_frame_base_live_local_table,
    CommittedWriteContinuationSuffixContract, CommittedWriteContinuationSuffixDeoptSiteCandidate,
    CwcSuffixFrameBaseDeoptPlan, DirectObjectFieldRmwExpressionValueFrameBaseDeoptPublication,
    DirectObjectFieldRmwGetpropNumberPreWriteLoweringConsumerContract,
    DirectObjectFieldRmwPostWriteExecutableDeoptTable,
    DirectObjectFieldRmwPostWriteFullResumeStateContract,
    DirectObjectFieldRmwPreWriteLiveLocalFrameBaseContract,
    DirectObjectFieldRmwSegmentValueReplayContract, IndexedPostWriteDeoptSiteCandidate,
    LocalArrayIndexedHelperDeoptFrameBasePayloadContract,
    LocalArrayIndexedPredicateReadDeoptSitePublication, ObjectGetpropDeoptSiteContract,
    ObjectGetpropStackPrefixPayloadRepresentation, ObjectGetpropStackPrefixTypedPayloadPlan,
};
use super::osr_metadata::NormalizedOsrOwnedStringPushStackShape;
use super::policy::env_flag_truthy;
use super::{direct_call_pop_side_effect_sites, push_unique_sorted};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CallmethodStackPrefixFrameBaseHandoffContract {
    pub(super) stack_depth: usize,
    pub(super) stack_slot_count: usize,
    pub(super) frame_base_arg_index: usize,
    pub(super) fixed_register_payload_arg_count: usize,
    pub(super) stack_slot_stride_bytes: usize,
    pub(super) stack_payload_bytes: usize,
    pub(super) domains: Vec<LocalDomain>,
    pub(super) frame_base_handoff_ready: bool,
    pub(super) first_missing: &'static str,
}

pub(super) fn callmethod_stack_prefix_frame_base_handoff_contract(
    stack_domains: &[LocalDomain],
) -> CallmethodStackPrefixFrameBaseHandoffContract {
    let stack_depth = stack_domains.len();
    let stack_slot_stride_bytes = 8;
    let stack_payload_bytes = stack_depth * stack_slot_stride_bytes;
    let frame_base_arg_index = 9;
    let fixed_register_payload_arg_count = 8;
    let frame_base_handoff_ready = stack_depth > 0 && stack_depth <= u8::MAX as usize;
    let first_missing = if stack_depth == 0 {
        "callmethod-stack-prefix-payload"
    } else if stack_depth > u8::MAX as usize {
        "callmethod-stack-prefix-depth-cap"
    } else {
        "none"
    };
    CallmethodStackPrefixFrameBaseHandoffContract {
        stack_depth,
        stack_slot_count: stack_depth,
        frame_base_arg_index,
        fixed_register_payload_arg_count,
        stack_slot_stride_bytes,
        stack_payload_bytes,
        domains: stack_domains.to_vec(),
        frame_base_handoff_ready,
        first_missing,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CallmethodStackPrefixFixedRegisterTransportContract {
    pub(super) live_local_count: usize,
    pub(super) stack_depth: usize,
    pub(super) total_payload_count: usize,
    pub(super) fixed_register_arg_capacity: usize,
    pub(super) fixed_register_transport_ready: bool,
    pub(super) first_missing: &'static str,
}

pub(super) fn callmethod_stack_prefix_fixed_register_transport_contract(
    live_local_count: usize,
    stack_depth: usize,
) -> CallmethodStackPrefixFixedRegisterTransportContract {
    let fixed_register_arg_capacity = crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY;
    let total_payload_count = live_local_count + stack_depth;
    let fixed_register_transport_ready =
        stack_depth > 0 && total_payload_count <= fixed_register_arg_capacity;
    let first_missing = if stack_depth == 0 {
        "callmethod-stack-prefix-payload"
    } else if total_payload_count > fixed_register_arg_capacity {
        "callmethod-stack-prefix-frame-base-transport"
    } else {
        "none"
    };
    CallmethodStackPrefixFixedRegisterTransportContract {
        live_local_count,
        stack_depth,
        total_payload_count,
        fixed_register_arg_capacity,
        fixed_register_transport_ready,
        first_missing,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OwnedStringPushPrecommitDeoptPlan {
    pub(super) call_pc: usize,
    pub(super) resume_pc: u32,
    pub(super) committed_pop_pc: usize,
    pub(super) stack_domains: [LocalDomain; 3],
}

pub(super) fn owned_string_push_precommit_deopt_plan(
    shape: &NormalizedOsrOwnedStringPushStackShape,
) -> Option<OwnedStringPushPrecommitDeoptPlan> {
    if shape.stack_depth != 3 || shape.pop_pc <= shape.call_pc {
        return None;
    }
    Some(OwnedStringPushPrecommitDeoptPlan {
        call_pc: shape.call_pc,
        resume_pc: u32::try_from(shape.call_pc).ok()?,
        committed_pop_pc: shape.pop_pc,
        stack_domains: [
            LocalDomain::ObjectBits,
            LocalDomain::RawF64,
            LocalDomain::OwnedStringResult,
        ],
    })
}

fn canonical_raw_bytecode_resume_pc(bytecode: &[u8], resume_pc: u32) -> u32 {
    let resume_pc_usize = resume_pc as usize;
    let mut pc = 0usize;
    while pc < bytecode.len() {
        if pc == resume_pc_usize {
            return resume_pc;
        }
        if pc > resume_pc_usize {
            return pc as u32;
        }
        let Some(len) = instruction_len_at(bytecode, pc) else {
            return resume_pc;
        };
        pc = pc.saturating_add(len.max(1));
    }
    resume_pc
}

pub(super) fn canonicalize_deopt_site_resume_pcs_to_bytecode(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    bytecode: &[u8],
) {
    for site in deopt_sites {
        site.resume_pc = canonical_raw_bytecode_resume_pc(bytecode, site.resume_pc);
    }
}

pub(super) fn buildstring_resume_mode_deopt_table_ready(
    deopt_sites: &[crate::deopt::DeoptSite],
) -> bool {
    !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            buildstring_runtime_helper_deopt_site_ready(site)
                || buildstring_integer_overflow_result_stack_site_ready(site)
        })
}

pub(super) fn publish_buildstring_branch_side_exit_deopt_site(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    enabled: bool,
) -> Option<i64> {
    if enabled {
        let site_id = deopt_sites.len() as i64;
        deopt_sites.push(crate::deopt::buildstring_branch_side_exit_deopt_site());
        Some(site_id)
    } else {
        None
    }
}

pub(super) fn publish_direct_object_field_rmw_segment_deopt_sites(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    enabled: bool,
    contracts: &[DirectObjectFieldRmwSegmentValueReplayContract],
) -> Vec<i64> {
    if enabled {
        contracts
            .iter()
            .map(|contract| {
                let site_id = deopt_sites.len() as i64;
                deopt_sites.push(direct_object_field_rmw_segment_deopt_site_from_contract(
                    contract,
                ));
                site_id
            })
            .collect()
    } else {
        Vec::new()
    }
}

pub(super) fn publish_direct_object_field_rmw_pre_write_frame_base_deopt_sites(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    contract: Option<&DirectObjectFieldRmwPreWriteLiveLocalFrameBaseContract>,
    publication: Option<&DirectObjectFieldRmwExpressionValueFrameBaseDeoptPublication>,
) -> Vec<i64> {
    if let Some(contract) = contract {
        contract
            .branch_site_to_resume_pc
            .iter()
            .map(|(site_index, resume_pc)| {
                let site_id = deopt_sites.len() as i64;
                let live_local_slots = contract
                    .branch_site_to_live_local_slots
                    .iter()
                    .find_map(|(live_site_index, slots)| {
                        (*live_site_index == *site_index).then_some(slots.as_slice())
                    })
                    .unwrap_or(&[]);
                let memory_payload_count = contract
                    .branch_site_to_memory_payload_slots
                    .iter()
                    .find_map(|(memory_site_index, slots)| {
                        (*memory_site_index == *site_index).then_some(slots.len())
                    })
                    .unwrap_or(0);
                deopt_sites.push(direct_object_field_rmw_pre_write_frame_base_deopt_site(
                    *resume_pc,
                    live_local_slots,
                    memory_payload_count,
                ));
                site_id
            })
            .collect()
    } else if let Some(publication) = publication {
        publication
            .branch_site_to_prewrite_resume_pc
            .iter()
            .map(|(site_index, resume_pc)| {
                let site_id = deopt_sites.len() as i64;
                let live_local_slots = publication
                    .branch_site_to_prewrite_live_local_slots
                    .iter()
                    .find_map(|(live_site_index, slots)| {
                        (*live_site_index == *site_index).then_some(slots.as_slice())
                    })
                    .unwrap_or(&[]);
                let memory_payload_count = publication
                    .branch_site_to_prewrite_memory_payload_slots
                    .iter()
                    .find_map(|(memory_site_index, slots)| {
                        (*memory_site_index == *site_index).then_some(slots.len())
                    })
                    .unwrap_or(0);
                deopt_sites.push(direct_object_field_rmw_pre_write_frame_base_deopt_site(
                    *resume_pc,
                    live_local_slots,
                    memory_payload_count,
                ));
                site_id
            })
            .collect()
    } else {
        Vec::new()
    }
}

pub(super) fn publish_direct_object_field_rmw_post_write_deopt_sites(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    contract: Option<&DirectObjectFieldRmwPostWriteFullResumeStateContract>,
    publication: Option<&DirectObjectFieldRmwExpressionValueFrameBaseDeoptPublication>,
    executable_table: Option<DirectObjectFieldRmwPostWriteExecutableDeoptTable>,
) -> Vec<i64> {
    if let Some(contract) = contract {
        contract
            .branch_site_to_resume_pc
            .iter()
            .map(|(site_index, resume_pc)| {
                let site_id = deopt_sites.len() as i64;
                let live_local_slots = contract
                    .branch_site_to_required_live_local_slots
                    .iter()
                    .find_map(|(live_site_index, slots)| {
                        (*live_site_index == *site_index).then_some(slots.as_slice())
                    })
                    .unwrap_or(&[]);
                deopt_sites.push(direct_object_field_rmw_post_write_frame_base_deopt_site(
                    *resume_pc,
                    live_local_slots,
                ));
                site_id
            })
            .collect()
    } else if let Some(publication) = publication {
        publication
            .branch_site_to_postwrite_resume_pc
            .iter()
            .map(|(site_index, resume_pc)| {
                let site_id = deopt_sites.len() as i64;
                let live_local_slots = publication
                    .branch_site_to_postwrite_live_local_slots
                    .iter()
                    .find_map(|(live_site_index, slots)| {
                        (*live_site_index == *site_index).then_some(slots.as_slice())
                    })
                    .unwrap_or(&[]);
                deopt_sites.push(direct_object_field_rmw_post_write_frame_base_deopt_site(
                    *resume_pc,
                    live_local_slots,
                ));
                site_id
            })
            .collect()
    } else if let Some(table) = executable_table {
        table
            .live_local_tables
            .iter()
            .zip(table.resume_pcs.iter())
            .map(|(live_locals, resume_pc)| {
                let site_id = deopt_sites.len() as i64;
                deopt_sites.push(crate::deopt::DeoptSite {
                    reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
                        helper_id:
                            crate::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                    },
                    resume_pc: *resume_pc,
                    live_locals: live_locals.clone(),
                    stack_depth: 0,
                    stack_slots: Vec::new(),
                });
                site_id
            })
            .collect()
    } else {
        Vec::new()
    }
}

pub(super) fn apply_local_array_indexed_helper_deopt_frame_base_payload_contracts(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    contracts: &[LocalArrayIndexedHelperDeoptFrameBasePayloadContract],
) {
    for contract in contracts {
        if let Some(site) = deopt_sites.get_mut(contract.deopt_site_id as usize) {
            site.live_locals = local_array_indexed_helper_frame_base_live_local_table(
                &contract.live_local_slots,
                &contract.frame_base_deopt_plan,
                contract.frame_base_deopt_plan.frame_prefix_slots,
            );
        }
    }
}

pub(super) fn publish_cwc_suffix_frame_base_deopt_site(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    contract: Option<&CommittedWriteContinuationSuffixContract>,
) -> Option<i64> {
    contract
        .filter(|contract| contract.frame_base_deopt_plan.is_some())
        .map(|contract| {
            let site_id = deopt_sites.len() as i64;
            deopt_sites.push(cwc_suffix_deopt_site_from_candidate(
                &contract.deopt_site_candidate,
            ));
            site_id
        })
}

pub(super) fn publish_indexed_post_write_deopt_site(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    enabled: bool,
    candidate: Option<&IndexedPostWriteDeoptSiteCandidate>,
    expression_plan: Option<&CwcSuffixFrameBaseDeoptPlan>,
) -> Option<i64> {
    if enabled {
        candidate.map(|candidate| {
            let site_id = deopt_sites.len() as i64;
            let base_site = indexed_post_write_deopt_site_from_candidate(candidate);
            let site = if let Some(expression_plan) = expression_plan {
                typed_array_multi_receiver_expression_snapshot_deopt_site(
                    &base_site,
                    expression_plan,
                )
                .unwrap_or(base_site)
            } else {
                base_site
            };
            deopt_sites.push(site);
            site_id
        })
    } else {
        None
    }
}

pub(super) fn publish_object_getprop_deopt_sites(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    contracts: &[ObjectGetpropDeoptSiteContract],
) -> Vec<i64> {
    contracts
        .iter()
        .map(|contract| {
            let site_id = deopt_sites.len() as i64;
            deopt_sites.push(contract.deopt_site.clone());
            site_id
        })
        .collect()
}

pub(super) fn publish_getprop_number_pre_write_deopt_sites(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    contracts: &[DirectObjectFieldRmwGetpropNumberPreWriteLoweringConsumerContract],
) -> Vec<i64> {
    contracts
        .iter()
        .map(|contract| {
            let site_id = deopt_sites.len() as i64;
            deopt_sites.push(contract.deopt_site.clone());
            site_id
        })
        .collect()
}

pub(super) fn publish_local_array_indexed_predicate_read_deopt_sites(
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    publications: &[LocalArrayIndexedPredicateReadDeoptSitePublication],
) -> Vec<i64> {
    publications
        .iter()
        .map(|publication| {
            let site_id = deopt_sites.len() as i64;
            deopt_sites.push(publication.deopt_site.clone());
            site_id
        })
        .collect()
}

pub(super) fn indexed_post_write_deopt_site_from_candidate(
    candidate: &IndexedPostWriteDeoptSiteCandidate,
) -> crate::deopt::DeoptSite {
    crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE,
        },
        resume_pc: candidate.resume_pc,
        live_locals: candidate.deopt_live_local_table.clone(),
        stack_depth: candidate.stack_depth,
        stack_slots: Vec::new(),
    }
}

pub(super) fn cwc_suffix_deopt_site_from_candidate(
    candidate: &CommittedWriteContinuationSuffixDeoptSiteCandidate,
) -> crate::deopt::DeoptSite {
    crate::deopt::DeoptSite {
        reason: crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_CWC_SUFFIX_FRAME_STATE,
        },
        resume_pc: candidate.resume_pc,
        live_locals: candidate.deopt_live_local_table.clone(),
        stack_depth: candidate.stack_depth,
        stack_slots: vec![],
    }
}

pub(super) fn typed_array_multi_receiver_expression_snapshot_deopt_site(
    base_site: &crate::deopt::DeoptSite,
    expression_plan: &CwcSuffixFrameBaseDeoptPlan,
) -> Option<crate::deopt::DeoptSite> {
    if expression_plan.expression_payload_slots.is_empty() {
        return None;
    }
    let mut site = base_site.clone();
    for payload in &expression_plan.expression_payload_slots {
        let live = site
            .live_locals
            .iter_mut()
            .find(|live| live.interp_slot == payload.interp_slot)?;
        live.jit_location = crate::deopt::JitLocation::StackSlot(payload.stack_slot_offset);
    }
    Some(site)
}

pub(super) fn direct_object_field_rmw_segment_frame_base_deopt_plan(
    contract: &DirectObjectFieldRmwSegmentValueReplayContract,
) -> CwcSuffixFrameBaseDeoptPlan {
    let mut register_local_slots = contract
        .live_local_slots
        .iter()
        .take(crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY)
        .copied()
        .collect::<Vec<_>>();
    while register_local_slots.len() < crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        register_local_slots.push(u16::MAX);
    }
    CwcSuffixFrameBaseDeoptPlan {
        helper_name: "deopt_trip_with_frame_base",
        helper_arg_count: 10,
        register_local_slots,
        memory_payload_local_slots: contract.memory_payload_local_slots.clone(),
        expression_payload_slots: Vec::new(),
        f64_bitcast_local_slots: Vec::new(),
        frame_prefix_slots: 0,
        frame_base_arg_index: 9,
        frame_slot_size_bytes: 8,
    }
}

fn buildstring_runtime_helper_deopt_site_ready(site: &crate::deopt::DeoptSite) -> bool {
    site.resume_pc != 0
        && site.stack_depth == 0
        && site.stack_slots.is_empty()
        && matches!(
            site.reason,
            crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id
                    == crate::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT
                    || helper_id
                        == crate::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_FALSE_CONTINUATION
        )
}

fn buildstring_integer_overflow_result_stack_site_ready(site: &crate::deopt::DeoptSite) -> bool {
    let crate::deopt::DeoptReason::IntegerOverflow { op_pc } = site.reason else {
        return false;
    };
    site.resume_pc == op_pc.saturating_add(1)
        && site.live_locals.is_empty()
        && site.stack_depth == 1
        && site.stack_slots.len() == 1
        && site.stack_slots.iter().enumerate().all(|(index, slot)| {
            usize::from(slot.interp_slot) == index
                && matches!(
                    slot.jit_location,
                    crate::deopt::JitLocation::Register(reg) if reg as usize == index
                )
        })
}

pub(super) use super::post_write_transport::{deopt_payload_f64_bits, deopt_payload_i64};

pub(super) fn emit_deopt_if_with_reason(
    builder: &mut FunctionBuilder,
    bad_cond: ClValue,
    good: ClValue,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    reason: crate::deopt::DeoptReason,
) -> ClValue {
    use crate::deopt::DeoptSite;
    let value = good;
    let unsafe_i8 = bad_cond;
    let local0 = if !local_vars.is_empty() {
        let local = builder.use_var(local_vars[0]);
        deopt_payload_i64(builder, local)
    } else {
        builder.ins().iconst(I64, 0)
    };
    let local1 = if local_vars.len() > 1 {
        let local = builder.use_var(local_vars[1]);
        deopt_payload_i64(builder, local)
    } else {
        builder.ins().iconst(I64, 0)
    };
    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    let deopt_val = builder.append_block_param(deopt_block, I64);
    let deopt_local0 = builder.append_block_param(deopt_block, I64);
    let deopt_local1 = builder.append_block_param(deopt_block, I64);
    let cont_val = builder.append_block_param(cont_block, I64);
    builder.ins().brif(
        unsafe_i8,
        deopt_block,
        &[value, local0, local1],
        cont_block,
        &[value],
    );

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let call_inst = builder.ins().call(
        trip_ref,
        &[site_id_v, deopt_val, deopt_val, deopt_local0, deopt_local1],
    );
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);
    let resume_pc = match reason {
        crate::deopt::DeoptReason::RuntimeHelperBailout { .. } => pc as u32,
        crate::deopt::DeoptReason::IntegerOverflow { op_pc } => op_pc,
        _ => 0,
    };

    deopt_sites.push(DeoptSite {
        reason,
        resume_pc,
        live_locals: vec![],
        stack_depth: 0,
        stack_slots: vec![],
    });

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    cont_val
}

pub(super) fn emit_deopt_if_with_reason_and_stack_payload(
    builder: &mut FunctionBuilder,
    bad_cond: ClValue,
    good: ClValue,
    trip_ref: FuncRef,
    pc: usize,
    _local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    reason: crate::deopt::DeoptReason,
    stack_payload: &[(usize, ClValue, LocalDomain)],
) -> ClValue {
    use crate::deopt::{DeoptLiveLocal, DeoptSite, JitLocation};

    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    let cont_val = builder.append_block_param(cont_block, I64);
    builder
        .ins()
        .brif(bad_cond, deopt_block, &[], cont_block, &[good]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let mut regs = [builder.ins().iconst(I64, 0); 4];
    for (idx, (_, value, domain)) in stack_payload.iter().take(4).enumerate() {
        regs[idx] = domain_value_to_i64(builder, *value, *domain);
    }
    let call_inst = builder
        .ins()
        .call(trip_ref, &[site_id_v, regs[0], regs[1], regs[2], regs[3]]);
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    let resume_pc = match reason {
        crate::deopt::DeoptReason::RuntimeHelperBailout { .. } => pc as u32,
        crate::deopt::DeoptReason::IntegerOverflow { op_pc } => op_pc,
        _ => 0,
    };
    let stack_slots = stack_payload
        .iter()
        .enumerate()
        .map(|(idx, (slot, _, _))| DeoptLiveLocal {
            interp_slot: *slot as u16,
            jit_location: JitLocation::Register(idx as u8),
        })
        .collect::<Vec<_>>();
    deopt_sites.push(DeoptSite {
        reason,
        resume_pc,
        live_locals: Vec::new(),
        stack_depth: stack_payload.len() as u8,
        stack_slots,
    });

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    cont_val
}

pub(super) fn emit_deopt_if_with_reason_stack_payload_and_resume_pc(
    builder: &mut FunctionBuilder,
    bad_cond: ClValue,
    good: ClValue,
    trip_ref: FuncRef,
    resume_pc: usize,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    reason: crate::deopt::DeoptReason,
    stack_payload: &[(usize, ClValue, LocalDomain)],
) -> ClValue {
    use crate::deopt::{DeoptLiveLocal, DeoptSite, JitLocation};

    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    let cont_val = builder.append_block_param(cont_block, I64);
    builder
        .ins()
        .brif(bad_cond, deopt_block, &[], cont_block, &[good]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let mut regs = [builder.ins().iconst(I64, 0); 4];
    for (idx, (_, value, domain)) in stack_payload.iter().take(4).enumerate() {
        regs[idx] = domain_value_to_i64(builder, *value, *domain);
    }
    let call_inst = builder
        .ins()
        .call(trip_ref, &[site_id_v, regs[0], regs[1], regs[2], regs[3]]);
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    let stack_slots = stack_payload
        .iter()
        .enumerate()
        .map(|(idx, (slot, _, _))| DeoptLiveLocal {
            interp_slot: *slot as u16,
            jit_location: JitLocation::Register(idx as u8),
        })
        .collect::<Vec<_>>();
    deopt_sites.push(DeoptSite {
        reason,
        resume_pc: resume_pc as u32,
        live_locals: Vec::new(),
        stack_depth: stack_payload.len() as u8,
        stack_slots,
    });

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    cont_val
}

pub(super) fn emit_deopt_trip_with_reason_stack_payload_and_resume_pc(
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    resume_pc: usize,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    reason: crate::deopt::DeoptReason,
    stack_payload: &[(usize, ClValue, LocalDomain)],
) {
    use crate::deopt::{DeoptLiveLocal, DeoptSite, JitLocation};

    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let mut regs = [builder.ins().iconst(I64, 0); 4];
    for (idx, (_, value, domain)) in stack_payload.iter().take(4).enumerate() {
        regs[idx] = domain_value_to_i64(builder, *value, *domain);
    }
    let call_inst = builder
        .ins()
        .call(trip_ref, &[site_id_v, regs[0], regs[1], regs[2], regs[3]]);
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    let stack_slots = stack_payload
        .iter()
        .enumerate()
        .map(|(idx, (slot, _, _))| DeoptLiveLocal {
            interp_slot: *slot as u16,
            jit_location: JitLocation::Register(idx as u8),
        })
        .collect::<Vec<_>>();
    deopt_sites.push(DeoptSite {
        reason,
        resume_pc: resume_pc as u32,
        live_locals: Vec::new(),
        stack_depth: stack_payload.len() as u8,
        stack_slots,
    });
}

pub(super) fn emit_deopt_if_with_reason_live_locals_and_stack_payload_and_resume_pc(
    builder: &mut FunctionBuilder,
    bad_cond: ClValue,
    good: ClValue,
    trip_ref: FuncRef,
    trip_with_frame_base_ref: Option<FuncRef>,
    resume_pc: usize,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    reason: crate::deopt::DeoptReason,
    live_local_payload: &[(usize, ClValue, LocalDomain)],
    stack_payload: &[(usize, ClValue, LocalDomain)],
) -> ClValue {
    use crate::deopt::{
        DeoptLiveLocal, DeoptSite, JitLocation, DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY,
    };

    let payload_count = live_local_payload.len() + stack_payload.len();
    debug_assert!(payload_count <= crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY);
    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    let cont_val = builder.append_block_param(cont_block, I64);
    builder
        .ins()
        .brif(bad_cond, deopt_block, &[], cont_block, &[good]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let mut regs = [builder.ins().iconst(I64, 0); crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY];
    for (idx, (_, value, domain)) in live_local_payload.iter().enumerate() {
        regs[idx] = match domain {
            LocalDomain::NumberF64 | LocalDomain::RawF64 => {
                builder.ins().bitcast(I64, MemFlags::new(), *value)
            }
            _ => domain_value_to_i64(builder, *value, *domain),
        };
    }
    for (idx, (_, value, domain)) in stack_payload.iter().enumerate() {
        regs[live_local_payload.len() + idx] = domain_value_to_i64(builder, *value, *domain);
    }
    let call_inst = if payload_count <= DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
        builder
            .ins()
            .call(trip_ref, &[site_id_v, regs[0], regs[1], regs[2], regs[3]])
    } else {
        let trip_with_frame_base_ref = trip_with_frame_base_ref
            .expect("wide guarded deopt payload requires frame-base transport");
        let frame_base = builder.ins().iconst(I64, 0);
        builder.ins().call(
            trip_with_frame_base_ref,
            &[
                site_id_v, regs[0], regs[1], regs[2], regs[3], regs[4], regs[5], regs[6], regs[7],
                frame_base,
            ],
        )
    };
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    let live_locals = live_local_payload
        .iter()
        .enumerate()
        .map(|(idx, (slot, _, _))| DeoptLiveLocal {
            interp_slot: *slot as u16,
            jit_location: JitLocation::Register(idx as u8),
        })
        .collect::<Vec<_>>();
    let stack_slots = stack_payload
        .iter()
        .enumerate()
        .map(|(idx, (slot, _, _))| DeoptLiveLocal {
            interp_slot: *slot as u16,
            jit_location: JitLocation::Register((live_local_payload.len() + idx) as u8),
        })
        .collect::<Vec<_>>();
    deopt_sites.push(DeoptSite {
        reason,
        resume_pc: resume_pc as u32,
        live_locals,
        stack_depth: stack_payload.len() as u8,
        stack_slots,
    });

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    cont_val
}

pub(super) fn emit_guarded_captured_direct_leaf_call_deopt(
    builder: &mut FunctionBuilder,
    guard_ok: ClValue,
    trip_ref: FuncRef,
    trip_with_frame_base_ref: Option<FuncRef>,
    call_pc: usize,
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    local_vars: &[Variable],
    local_domains: &[LocalDomain],
    callee: ClValue,
    callee_domain: LocalDomain,
    arg0: ClValue,
    arg0_domain: LocalDomain,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<super::ObjectFieldRmwDeoptDomainMap, String> {
    let live_slots = status_deopt_resume_live_slots(parsed, parsed_idx);
    if live_slots.len() + 2 > crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        return Err(format!(
            "guarded captured direct leaf at pc={call_pc} exceeds call-frame deopt packet capacity live={} stack=2",
            live_slots.len()
        ));
    }
    if !matches!(callee_domain, LocalDomain::ObjectBits)
        || !matches!(
            arg0_domain,
            LocalDomain::SafeI64 | LocalDomain::NumberF64 | LocalDomain::RawF64
        )
    {
        return Err(format!(
            "guarded captured direct leaf at pc={call_pc} has unsupported packet domains callee={callee_domain:?} arg0={arg0_domain:?}"
        ));
    }
    let mut live_payload = Vec::with_capacity(live_slots.len());
    for slot in live_slots {
        let Some(var) = local_vars.get(usize::from(slot)).copied() else {
            return Err(format!(
                "guarded captured direct leaf at pc={call_pc} has missing live local {slot}"
            ));
        };
        let Some(domain) = local_domains.get(usize::from(slot)).copied() else {
            return Err(format!(
                "guarded captured direct leaf at pc={call_pc} has missing live local domain {slot}"
            ));
        };
        if !matches!(
            domain,
            LocalDomain::ObjectBits
                | LocalDomain::SafeI64
                | LocalDomain::NumberF64
                | LocalDomain::RawF64
        ) {
            return Err(format!(
                "guarded captured direct leaf at pc={call_pc} has unsupported live local {slot} domain {domain:?}"
            ));
        }
        live_payload.push((usize::from(slot), builder.use_var(var), domain));
    }
    let guard_ty = builder.func.dfg.value_type(guard_ok);
    let zero = builder.ins().iconst(guard_ty, 0);
    let guard_miss = builder.ins().icmp(IntCC::Equal, guard_ok, zero);
    let one = builder.ins().iconst(I64, 1);
    let _ = emit_deopt_if_with_reason_live_locals_and_stack_payload_and_resume_pc(
        builder,
        guard_miss,
        one,
        trip_ref,
        trip_with_frame_base_ref,
        call_pc,
        deopt_sites,
        crate::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL,
        },
        &live_payload,
        &[(0, callee, callee_domain), (1, arg0, arg0_domain)],
    );
    let payload_domain = |domain: &LocalDomain| match domain {
        LocalDomain::ObjectBits => super::direct_call_exit_domains::PayloadDomain::ObjectBits,
        LocalDomain::SafeI64 => super::direct_call_exit_domains::PayloadDomain::SafeI64,
        LocalDomain::NumberF64 | LocalDomain::RawF64 => {
            super::direct_call_exit_domains::PayloadDomain::F64Bits
        }
        _ => super::direct_call_exit_domains::PayloadDomain::Unsupported,
    };
    super::direct_call_exit_domains::describe(
        deopt_sites
            .last()
            .ok_or("guarded captured direct leaf deopt site missing")?,
        &local_domains.iter().map(payload_domain).collect::<Vec<_>>(),
        &[payload_domain(&callee_domain), payload_domain(&arg0_domain)],
    )
    .ok_or("guarded captured direct leaf deopt domains unsupported".to_string())
}

pub(super) fn emit_deopt_if(
    builder: &mut FunctionBuilder,
    bad_cond: ClValue,
    good: ClValue,
    trip_ref: FuncRef,
    pc: usize,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> ClValue {
    emit_deopt_if_with_reason(
        builder,
        bad_cond,
        good,
        trip_ref,
        pc,
        local_vars,
        deopt_sites,
        crate::deopt::DeoptReason::IntegerOverflow { op_pc: pc as u32 },
    )
}

pub(super) fn emit_side_effect_call_error_fixed_register_deopt_trip(
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    site_id: i64,
    call_pc: usize,
    resume_pc: u32,
    post_call_live_slots: &[u16],
    stack_depth: u8,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> ClValue {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let site_id_v = builder.ins().iconst(I64, site_id);
    let mut regs = Vec::with_capacity(crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY);
    let mut live_locals = Vec::with_capacity(post_call_live_slots.len());
    for (idx, slot) in post_call_live_slots.iter().copied().enumerate() {
        let payload = if let Some(var) = local_vars.get(usize::from(slot)) {
            let local = builder.use_var(*var);
            deopt_payload_i64(builder, local)
        } else {
            builder.ins().iconst(I64, 0)
        };
        regs.push(payload);
        live_locals.push(DeoptLiveLocal {
            interp_slot: slot,
            jit_location: JitLocation::Register(idx as u8),
        });
    }
    while regs.len() < crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
        regs.push(builder.ins().iconst(I64, 0));
    }
    if stack_depth > 0 && env_flag_truthy("CRUFT_LEJIT_CALLMETHOD_FIXED_REGISTER_STACK_GAP_PROBE") {
        eprintln!(
            "[lejit-callmethod-fixed-register-stack-gap] call_pc={call_pc} resume_pc={resume_pc} post_call_live_slots={post_call_live_slots:?} stack_depth={stack_depth} fixed_register_payload_slots={} stack_slots=0 helper=emit_side_effect_call_error_fixed_register_deopt_trip execute=false first_missing=fixed-register-stack-prefix-payload-transport next=P-LEJIT-KNUCLEOTIDE-RUNTIME-PAYLOAD-CALLMETHOD-FIXED-REGISTER-STACK-PREFIX-TRANSPORT-2026-10-01",
            post_call_live_slots.len()
        );
    }
    deopt_sites.push(DeoptSite {
        reason: DeoptReason::SideEffectCallError {
            call_pc: call_pc as u32,
        },
        resume_pc,
        live_locals,
        stack_depth,
        stack_slots: vec![],
    });
    let call_inst = builder
        .ins()
        .call(trip_ref, &[site_id_v, regs[0], regs[1], regs[2], regs[3]]);
    builder.inst_results(call_inst)[0]
}

pub(super) fn emit_side_effect_call_error_fixed_register_stack_payload_deopt_trip(
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    site_id: i64,
    call_pc: usize,
    resume_pc: u32,
    post_call_live_slots: &[u16],
    stack_payloads: &[ClValue],
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<ClValue, String> {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let total_payloads = post_call_live_slots.len() + stack_payloads.len();
    if total_payloads > crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
        return Err(format!(
            "fixed-register stack-payload deopt capacity exceeded live={} stack={} cap={}",
            post_call_live_slots.len(),
            stack_payloads.len(),
            crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        ));
    }

    let site_id_v = builder.ins().iconst(I64, site_id);
    let mut regs = Vec::with_capacity(crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY);
    let mut live_locals = Vec::with_capacity(post_call_live_slots.len());
    for (idx, slot) in post_call_live_slots.iter().copied().enumerate() {
        let payload = if let Some(var) = local_vars.get(usize::from(slot)) {
            let local = builder.use_var(*var);
            deopt_payload_i64(builder, local)
        } else {
            builder.ins().iconst(I64, 0)
        };
        regs.push(payload);
        live_locals.push(DeoptLiveLocal {
            interp_slot: slot,
            jit_location: JitLocation::Register(idx as u8),
        });
    }
    let stack_base = regs.len();
    for payload in stack_payloads.iter().copied() {
        regs.push(payload);
    }
    let stack_slots = (0..stack_payloads.len())
        .map(|idx| DeoptLiveLocal {
            interp_slot: idx as u16,
            jit_location: JitLocation::Register((stack_base + idx) as u8),
        })
        .collect::<Vec<_>>();
    if env_flag_truthy("CRUFT_LEJIT_HOSTNATIVE_METHOD2_STACK_PAYLOAD_TRANSPORT_PROBE") {
        let stack_registers = stack_slots
            .iter()
            .map(|slot| match slot.jit_location {
                JitLocation::Register(reg) => reg.to_string(),
                JitLocation::StackSlot(offset) => format!("stack:{offset}"),
                JitLocation::RegisterAdd { lhs, rhs } => format!("add:{lhs}+{rhs}"),
                JitLocation::Constant(value) => format!("const:{value}"),
            })
            .collect::<Vec<_>>()
            .join(",");
        eprintln!(
            "[lejit-hostnative-method2-stack-payload-transport] call_pc={call_pc} resume_pc={resume_pc} live_slots={post_call_live_slots:?} live_register_count={} stack_payload_count={} stack_register_base={stack_base} stack_registers=[{stack_registers}] fixed_register_arg_count={} transport_ready=true execute=false first_missing=runtime-callmethod-stack-continuation-consumer-admission next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-SIDEEFFECT-CONTINUATION-EXECUTION-POLICY-2026-10-01",
            post_call_live_slots.len(),
            stack_payloads.len(),
            crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        );
    }
    while regs.len() < crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
        regs.push(builder.ins().iconst(I64, 0));
    }
    deopt_sites.push(DeoptSite {
        reason: DeoptReason::SideEffectCallError {
            call_pc: call_pc as u32,
        },
        resume_pc,
        live_locals,
        stack_depth: stack_payloads.len() as u8,
        stack_slots,
    });
    let call_inst = builder
        .ins()
        .call(trip_ref, &[site_id_v, regs[0], regs[1], regs[2], regs[3]]);
    Ok(builder.inst_results(call_inst)[0])
}

fn emit_side_effect_call_error_fixed_register_typed_stack_payload_deopt_trip(
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    site_id: i64,
    call_pc: usize,
    resume_pc: u32,
    post_call_live_slots: &[u16],
    stack_payloads: &[ClValue],
    stack_domains: &[LocalDomain],
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<ClValue, String> {
    if stack_payloads.len() != stack_domains.len() {
        return Err("fixed-register typed stack payload values/domains missing".to_string());
    }
    let payloads = stack_payloads
        .iter()
        .copied()
        .zip(stack_domains.iter().copied())
        .map(|(value, domain)| match domain {
            LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::OwnedStringResult => {
                deopt_payload_f64_bits(builder, value)
            }
            LocalDomain::SafeI64
            | LocalDomain::BooleanI64
            | LocalDomain::ObjectBits
            | LocalDomain::ObjectOrNullBits
            | LocalDomain::Null
            | LocalDomain::Undefined => deopt_payload_i64(builder, value),
        })
        .collect::<Vec<_>>();
    emit_side_effect_call_error_fixed_register_stack_payload_deopt_trip(
        builder,
        trip_ref,
        site_id,
        call_pc,
        resume_pc,
        post_call_live_slots,
        &payloads,
        local_vars,
        deopt_sites,
    )
}

pub(super) fn emit_side_effect_call_error_frame_base_deopt_trip(
    builder: &mut FunctionBuilder,
    trip_with_frame_base_ref: FuncRef,
    site_id: i64,
    call_pc: usize,
    resume_pc: u32,
    post_call_live_slots: &[u16],
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<ClValue, String> {
    let candidate = cwc_suffix_deopt_site_candidate(resume_pc as usize, post_call_live_slots);
    let plan = call_direct0_value_store_dead_frame_base_deopt_plan(&candidate);
    deopt_sites.push(call_direct0_value_store_dead_deopt_site_from_candidate(
        call_pc, &candidate,
    ));
    emit_cwc_suffix_frame_base_deopt_trip(
        builder,
        &plan,
        trip_with_frame_base_ref,
        site_id,
        local_vars,
    )
}

pub(super) fn emit_callmethod_stack_prefix_frame_base_deopt_trip(
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    site_id: i64,
    stack_values: &[ClValue],
    stack_domains: &[LocalDomain],
) -> Result<ClValue, String> {
    if stack_values.len() != stack_domains.len() {
        return Err(format!(
            "CallMethod stack-prefix payload mismatch values={} domains={}",
            stack_values.len(),
            stack_domains.len()
        ));
    }
    if stack_values.is_empty() {
        return Err("CallMethod stack-prefix payload requires at least one value".to_string());
    }
    let handoff_contract = callmethod_stack_prefix_frame_base_handoff_contract(stack_domains);
    let spill_size = (stack_values.len() * 8) as u32;
    let spill_slot = builder.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        spill_size,
        3,
    ));
    for (idx, (value, domain)) in stack_values
        .iter()
        .copied()
        .zip(stack_domains.iter().copied())
        .enumerate()
    {
        let payload = match domain {
            LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::OwnedStringResult => {
                deopt_payload_f64_bits(builder, value)
            }
            LocalDomain::SafeI64
            | LocalDomain::BooleanI64
            | LocalDomain::ObjectBits
            | LocalDomain::ObjectOrNullBits
            | LocalDomain::Null
            | LocalDomain::Undefined => deopt_payload_i64(builder, value),
        };
        builder
            .ins()
            .stack_store(payload, spill_slot, (idx * 8) as i32);
    }

    let mut args = Vec::with_capacity(10);
    args.push(builder.ins().iconst(I64, site_id));
    for _ in 0..8 {
        args.push(builder.ins().iconst(I64, 0));
    }
    args.push(builder.ins().stack_addr(I64, spill_slot, 0));

    let call = builder.ins().call(trip_ref, &args);
    if env_flag_truthy("CRUFT_LEJIT_CALLMETHOD_STACK_FRAME_BASE_HANDOFF_PROBE") {
        eprintln!(
            "[lejit-callmethod-stack-frame-base-handoff] site_id={site_id} stack_depth={} stack_slot_count={} stack_payload_bytes={} stack_slot_stride_bytes={} frame_base_arg_index={} fixed_register_payload_arg_count={} domains={:?} frame_base_handoff_ready={} execute=false first_missing={} next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-SIDEEFFECT-CONTINUATION-EXECUTION-POLICY-2026-10-01",
            handoff_contract.stack_depth,
            handoff_contract.stack_slot_count,
            handoff_contract.stack_payload_bytes,
            handoff_contract.stack_slot_stride_bytes,
            handoff_contract.frame_base_arg_index,
            handoff_contract.fixed_register_payload_arg_count,
            handoff_contract.domains,
            handoff_contract.frame_base_handoff_ready,
            handoff_contract.first_missing,
        );
    }
    Ok(builder.inst_results(call)[0])
}

pub(super) fn emit_side_effect_call_error_call_frame_stack_payload_deopt_trip(
    builder: &mut FunctionBuilder,
    trip_ref: FuncRef,
    site_id: i64,
    call_pc: usize,
    resume_pc: u32,
    post_call_live_slots: &[u16],
    stack_values: &[ClValue],
    stack_domains: &[LocalDomain],
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<ClValue, String> {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    if stack_values.len() != stack_domains.len() {
        return Err(format!(
            "CallMethod local+stack deopt mismatch values={} domains={}",
            stack_values.len(),
            stack_domains.len()
        ));
    }
    if stack_values.is_empty() {
        return Err("CallMethod local+stack deopt requires stack payload".to_string());
    }
    let total_payloads = post_call_live_slots.len() + stack_values.len();
    if total_payloads > crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        return Err(format!(
            "CallMethod local+stack deopt payload exceeds call-frame capacity live={} stack={} cap={}",
            post_call_live_slots.len(),
            stack_values.len(),
            crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY
        ));
    }

    let mut args = Vec::with_capacity(10);
    args.push(builder.ins().iconst(I64, site_id));
    let mut live_locals = Vec::with_capacity(post_call_live_slots.len());
    for (idx, slot) in post_call_live_slots.iter().copied().enumerate() {
        let payload = if let Some(var) = local_vars.get(usize::from(slot)) {
            let raw = builder.use_var(*var);
            deopt_payload_i64(builder, raw)
        } else {
            builder.ins().iconst(I64, 0)
        };
        args.push(payload);
        live_locals.push(DeoptLiveLocal {
            interp_slot: slot,
            jit_location: JitLocation::Register(idx as u8),
        });
    }
    let stack_register_base = args.len() - 1;
    let mut stack_slots = Vec::with_capacity(stack_values.len());
    for (idx, (value, domain)) in stack_values
        .iter()
        .copied()
        .zip(stack_domains.iter().copied())
        .enumerate()
    {
        args.push(domain_value_to_i64(builder, value, domain));
        stack_slots.push(DeoptLiveLocal {
            interp_slot: idx as u16,
            jit_location: JitLocation::Register((stack_register_base + idx) as u8),
        });
    }
    while args.len() < 1 + crate::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY {
        args.push(builder.ins().iconst(I64, 0));
    }
    args.push(builder.ins().iconst(I64, 0));

    if env_flag_truthy("CRUFT_LEJIT_CALLMETHOD_LOCAL_STACK_FRAMEBASE_PAYLOAD_PROBE") {
        eprintln!(
            "[lejit-callmethod-local-stack-framebase-payload] call_pc={call_pc} resume_pc={resume_pc} live_slots={post_call_live_slots:?} stack_payload_count={} total_payloads={total_payloads} helper=deopt_trip_with_frame_base transport_ready=true execute=false first_missing=runtime-callmethod-storelocal-result-continuation-proof next=P-LEJIT-KNUCLEOTIDE-CALLMETHOD-STORELOCAL-RESULT-CONTINUATION-2026-10-02",
            stack_values.len()
        );
    }

    deopt_sites.push(DeoptSite {
        reason: DeoptReason::SideEffectCallError {
            call_pc: call_pc as u32,
        },
        resume_pc,
        live_locals,
        stack_depth: stack_values.len() as u8,
        stack_slots,
    });

    let call = builder.ins().call(trip_ref, &args);
    Ok(builder.inst_results(call)[0])
}

pub(super) fn emit_call_direct2_obj_num_void_negative_status_deopt(
    builder: &mut FunctionBuilder,
    status: ClValue,
    trip_ref: FuncRef,
    trip_with_frame_base_ref: Option<FuncRef>,
    site: &CallDirectPopSideEffectSite,
    parsed: &[(usize, ParsedOp)],
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<(), String> {
    let (resume_pc, pop_index) = call_direct_pop_resume_pc(parsed, site).ok_or_else(|| {
        format!(
            "CallDirect2ObjNumVoid status branch missing resume pc at {}",
            site.pc
        )
    })?;
    let post_call_live_slots = first_read_local_slots(&parsed[pop_index + 1..]);
    let neg_one = builder.ins().iconst(I64, -1);
    let failed = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, status, neg_one);
    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    builder
        .ins()
        .brif(failed, deopt_block, &[], cont_block, &[]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let sentinel = if post_call_live_slots.len()
        <= crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
    {
        emit_side_effect_call_error_fixed_register_deopt_trip(
            builder,
            trip_ref,
            site_id,
            site.pc,
            resume_pc,
            &post_call_live_slots,
            0,
            local_vars,
            deopt_sites,
        )
    } else {
        let trip_with_frame_base_ref = trip_with_frame_base_ref
            .ok_or("CallDirect2ObjNumVoid status branch requires deopt_trip_with_frame_base ref")?;
        emit_side_effect_call_error_frame_base_deopt_trip(
            builder,
            trip_with_frame_base_ref,
            site_id,
            site.pc,
            resume_pc,
            &post_call_live_slots,
            local_vars,
            deopt_sites,
        )?
    };
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    Ok(())
}

pub(super) fn emit_call_direct0_value_store_dead_negative_status_deopt(
    builder: &mut FunctionBuilder,
    status: ClValue,
    trip_ref: FuncRef,
    trip_with_frame_base_ref: Option<FuncRef>,
    call_pc: usize,
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    resume_pc: u32,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<(), String> {
    emit_call_direct0_value_store_dead_negative_status_deopt_with_stack_prefix_and_fixed_depth(
        builder,
        status,
        trip_ref,
        trip_with_frame_base_ref,
        call_pc,
        parsed,
        parsed_idx,
        resume_pc,
        local_vars,
        deopt_sites,
        None,
        2,
    )
}

pub(super) fn emit_call_direct0_value_store_dead_negative_status_deopt_stackless(
    builder: &mut FunctionBuilder,
    status: ClValue,
    trip_ref: FuncRef,
    trip_with_frame_base_ref: Option<FuncRef>,
    call_pc: usize,
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    resume_pc: u32,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<(), String> {
    emit_call_direct0_value_store_dead_negative_status_deopt_with_stack_prefix_and_fixed_depth(
        builder,
        status,
        trip_ref,
        trip_with_frame_base_ref,
        call_pc,
        parsed,
        parsed_idx,
        resume_pc,
        local_vars,
        deopt_sites,
        None,
        0,
    )
}

pub(super) fn emit_call_direct0_value_store_dead_negative_status_deopt_with_stack_prefix(
    builder: &mut FunctionBuilder,
    status: ClValue,
    trip_ref: FuncRef,
    trip_with_frame_base_ref: Option<FuncRef>,
    call_pc: usize,
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    resume_pc: u32,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    deopt_stack_prefix: Option<(&[ClValue], &[LocalDomain])>,
) -> Result<(), String> {
    emit_call_direct0_value_store_dead_negative_status_deopt_with_stack_prefix_and_fixed_depth(
        builder,
        status,
        trip_ref,
        trip_with_frame_base_ref,
        call_pc,
        parsed,
        parsed_idx,
        resume_pc,
        local_vars,
        deopt_sites,
        deopt_stack_prefix,
        2,
    )
}

fn emit_call_direct0_value_store_dead_negative_status_deopt_with_stack_prefix_and_fixed_depth(
    builder: &mut FunctionBuilder,
    status: ClValue,
    trip_ref: FuncRef,
    trip_with_frame_base_ref: Option<FuncRef>,
    call_pc: usize,
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    resume_pc: u32,
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    deopt_stack_prefix: Option<(&[ClValue], &[LocalDomain])>,
    fixed_register_stack_depth: u8,
) -> Result<(), String> {
    use crate::deopt::{DeoptLiveLocal, JitLocation};

    let post_call_live_slots = status_deopt_resume_live_slots(parsed, parsed_idx);
    let stack_prefix_slots = deopt_stack_prefix
        .filter(|(values, domains)| {
            !values.is_empty() && values.len() == domains.len() && values.len() <= u8::MAX as usize
        })
        .map(|(values, _)| {
            (0..values.len())
                .map(|idx| DeoptLiveLocal {
                    interp_slot: idx as u16,
                    jit_location: JitLocation::StackSlot((idx * 8) as i32),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let resume_op = parsed
        .iter()
        .find(|(pc, _)| *pc == resume_pc as usize)
        .map(|(_, op)| *op);
    if env_flag_truthy("CRUFT_LEJIT_FOROF_FASTNEXT_PUBLICATION_TRACE") {
        if let Some(ParsedOp::ForOfFastNext {
            iter_slot,
            bind_slot,
            done_target,
            next_iter_target,
        }) = parsed.get(parsed_idx).map(|(_, op)| *op)
        {
            let bind_published = post_call_live_slots.contains(&bind_slot);
            let iter_published = post_call_live_slots.contains(&iter_slot);
            let required_publication = if bind_published {
                "bind-live"
            } else {
                "bind-missing"
            };
            eprintln!(
                "[lejit-forof-fastnext-publication] call_pc={call_pc} iter_slot={iter_slot} bind_slot={bind_slot} done_target={done_target} next_iter_target={next_iter_target} resume_pc={resume_pc} resume_op={resume_op:?} live_slots={post_call_live_slots:?} iter_published={iter_published} bind_published={bind_published} required_publication={required_publication} helper_abi=object-payload-or-status execute=false next=P-LEJIT-FOROF-FASTNEXT-COLLECTION-OBJECT-LOCAL-PUBLICATION-2026-10-02"
            );
        }
    }
    if env_flag_truthy("CRUFT_LEJIT_STATUS_DEOPT_STACK_PUBLICATION_PROBE")
        && matches!(
            resume_op,
            Some(ParsedOp::InitLocal(_) | ParsedOp::StoreLocal(_))
        )
    {
        eprintln!(
            "[lejit-status-deopt-stack-publication] call_pc={call_pc} resume_pc={resume_pc} resume_op={resume_op:?} post_call_live_slots={post_call_live_slots:?} generated_stack_depth=0 generated_stack_slots=0 action=classify-stackless-publication execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-PRELOAD-CALLMETHOD-INITLOCAL-DEOPT-STACK-PUBLICATION-2026-09-09"
        );
    }
    if env_flag_truthy("CRUFT_LEJIT_STATUS_DEOPT_BRANCH_SOURCE_TRACE") {
        let helper_label = match parsed.get(parsed_idx).map(|(_, op)| op) {
            Some(ParsedOp::CallDirect0ValueStoreDead { .. }) => {
                "jit_call_direct0_value_store_dead_upvalue"
            }
            Some(ParsedOp::CapturedUpvalueCall0ValueStoreDead { .. }) => {
                "jit_captured_upvalue_call0_value_store_dead"
            }
            Some(ParsedOp::CapturedUpvalueCall0ObjRet { .. }) => {
                "jit_captured_upvalue_call0_objret"
            }
            Some(ParsedOp::CapturedUpvalueCall0PopTokenReturn { .. }) => {
                "jit_captured_upvalue_call0_pop_token_return"
            }
            Some(ParsedOp::CallDirect1ValueStoreDead { .. }) => {
                "jit_call_direct1_value_store_dead_lanes_upvalue"
            }
            Some(ParsedOp::CallDirect2ValueStoreDead { .. }) => {
                "jit_call_direct2_value_store_dead_lanes_upvalue"
            }
            Some(ParsedOp::CallDirect3ValueStoreDead { .. }) => {
                "jit_call_direct3_value_store_dead_lanes_upvalue"
            }
            Some(ParsedOp::CallDirect4ValueStoreDead { .. }) => {
                "jit_call_direct4_value_store_dead_lanes_upvalue"
            }
            Some(ParsedOp::CapturedUpvaluePostIncStoreDead { .. }) => {
                "jit_captured_upvalue_post_inc_store_dead"
            }
            Some(ParsedOp::HostNativeMethod2Void { .. }) => "host_native_method2_void",
            Some(ParsedOp::HostNativeMapStringKeyIncrement { .. }) => {
                "host_native_map_string_key_increment"
            }
            Some(ParsedOp::CallObjectMethod0ObjRet { .. }) => "jit_call_object_method0_objret",
            Some(ParsedOp::CallObjectMethod0Void { .. }) => "jit_call_object_method0_void",
            Some(ParsedOp::SetPropOnObject(_)) => "jit_setprop_status",
            _ => "unknown",
        };
        eprintln!(
            "[lejit-status-branch-source] helper={helper_label} call_pc={call_pc} parsed_idx={parsed_idx} resume_pc={resume_pc} resume_op={resume_op:?} predicate=status<=-1 status_carrier=i64 helper_status branch=SideEffectCallError live_slots={post_call_live_slots:?} window=[{}] next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-PRELOAD-CALLMETHOD-INITLOCAL-DEOPT-BRANCH-SOURCE-PROVENANCE-2026-09-09",
            parsed_op_window(parsed, parsed_idx, 4)
        );
    }
    let neg_one = builder.ins().iconst(I64, -1);
    let failed = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, status, neg_one);
    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    builder
        .ins()
        .brif(failed, deopt_block, &[], cont_block, &[]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let sentinel = if !stack_prefix_slots.is_empty() {
        let (stack_values, stack_domains) = deopt_stack_prefix
            .filter(|(values, domains)| values.len() == domains.len())
            .ok_or("CallObjectMethod0ObjRet stack-prefix deopt values/domains missing")?;
        let fixed_register_contract = callmethod_stack_prefix_fixed_register_transport_contract(
            post_call_live_slots.len(),
            stack_values.len(),
        );
        if fixed_register_contract.fixed_register_transport_ready {
            emit_side_effect_call_error_fixed_register_typed_stack_payload_deopt_trip(
                builder,
                trip_ref,
                site_id,
                call_pc,
                resume_pc,
                &post_call_live_slots,
                stack_values,
                stack_domains,
                local_vars,
                deopt_sites,
            )?
        } else {
            let trip_with_frame_base_ref = trip_with_frame_base_ref.ok_or(
                "CallObjectMethod0ObjRet stack-prefix deopt requires deopt_trip_with_frame_base ref",
            )?;
            emit_side_effect_call_error_call_frame_stack_payload_deopt_trip(
                builder,
                trip_with_frame_base_ref,
                site_id,
                call_pc,
                resume_pc,
                &post_call_live_slots,
                stack_values,
                stack_domains,
                local_vars,
                deopt_sites,
            )?
        }
    } else if post_call_live_slots.len() <= crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
        emit_side_effect_call_error_fixed_register_deopt_trip(
            builder,
            trip_ref,
            site_id,
            call_pc,
            resume_pc,
            &post_call_live_slots,
            fixed_register_stack_depth,
            local_vars,
            deopt_sites,
        )
    } else {
        let trip_with_frame_base_ref = trip_with_frame_base_ref.ok_or_else(|| {
            let current_op = parsed
                .get(parsed_idx)
                .map(|(_, op)| format!("{op:?}"))
                .unwrap_or_else(|| "<missing>".to_string());
            format!(
                "CallDirect0ValueStoreDead status branch requires deopt_trip_with_frame_base ref current_op={current_op}"
            )
        })?;
        emit_side_effect_call_error_frame_base_deopt_trip(
            builder,
            trip_with_frame_base_ref,
            site_id,
            call_pc,
            resume_pc,
            &post_call_live_slots,
            local_vars,
            deopt_sites,
        )?
    };
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    Ok(())
}

pub(super) fn emit_setprop_status_stack_deopt(
    builder: &mut FunctionBuilder,
    status: ClValue,
    trip_ref: FuncRef,
    call_pc: usize,
    resume_pc: usize,
    receiver: ClValue,
    value_f64: ClValue,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let neg_one = builder.ins().iconst(I64, -1);
    let failed = builder
        .ins()
        .icmp(IntCC::SignedLessThanOrEqual, status, neg_one);
    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    builder
        .ins()
        .brif(failed, deopt_block, &[], cont_block, &[]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let receiver_payload = deopt_payload_i64(builder, receiver);
    let value_payload = deopt_payload_f64_bits(builder, value_f64);
    deopt_sites.push(DeoptSite {
        reason: DeoptReason::SideEffectCallError {
            call_pc: call_pc as u32,
        },
        resume_pc: resume_pc as u32,
        live_locals: vec![],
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
    });
    let zero0 = builder.ins().iconst(I64, 0);
    let zero1 = builder.ins().iconst(I64, 0);
    let call_inst = builder.ins().call(
        trip_ref,
        &[site_id_v, receiver_payload, value_payload, zero0, zero1],
    );
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
}

pub(super) fn emit_call_direct_numret_nan_deopt(
    builder: &mut FunctionBuilder,
    result: ClValue,
    trip_ref: FuncRef,
    trip_with_frame_base_ref: Option<FuncRef>,
    call_pc: usize,
    parsed: &[(usize, ParsedOp)],
    parsed_idx: usize,
    resume_pc: u32,
    extra_live_slots: &[u16],
    local_vars: &[Variable],
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
    deopt_stack_prefix: Option<(&[ClValue], &[LocalDomain])>,
) -> Result<(), String> {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite, JitLocation};

    let stack_prefix_slots = deopt_stack_prefix
        .filter(|(values, domains)| {
            !values.is_empty() && values.len() == domains.len() && values.len() <= u8::MAX as usize
        })
        .map(|(values, _)| {
            (0..values.len())
                .map(|idx| DeoptLiveLocal {
                    interp_slot: idx as u16,
                    jit_location: JitLocation::StackSlot((idx * 8) as i32),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let stack_prefix_depth = stack_prefix_slots.len() as u8;
    if env_flag_truthy("CRUFT_LEJIT_NUMRET_NAN_ELISION_CONTRACT_TRACE") {
        let previous_op = parsed
            .get(parsed_idx.saturating_sub(1))
            .map(|(_, op)| format!("{op:?}"))
            .unwrap_or_else(|| "<missing>".to_string());
        let current_op = parsed
            .get(parsed_idx)
            .map(|(_, op)| format!("{op:?}"))
            .unwrap_or_else(|| "<missing>".to_string());
        let resume_op = parsed
            .iter()
            .find(|(pc, _)| *pc == resume_pc as usize)
            .map(|(_, op)| format!("{op:?}"))
            .unwrap_or_else(|| "<missing>".to_string());
        let method0_property_numret_shape = matches!(
            (
                parsed.get(parsed_idx.saturating_sub(1)).map(|(_, op)| op),
                parsed.get(parsed_idx).map(|(_, op)| op),
                parsed
                    .iter()
                    .find(|(pc, _)| *pc == resume_pc as usize)
                    .map(|(_, op)| op),
            ),
            (
                Some(ParsedOp::GetPropOnObject(_)),
                Some(ParsedOp::CallObjectMethod0NumRet { .. }),
                Some(ParsedOp::InitLocal(_) | ParsedOp::StoreLocal(_))
            )
        );
        eprintln!(
            "[lejit-numret-nan-elision-contract] call_pc={call_pc} parsed_idx={parsed_idx} previous_op={previous_op} current_op={current_op} resume_pc={resume_pc} resume_op={resume_op} method0_property_numret_shape={method0_property_numret_shape} current_guard=result-is-nan deopt_reason=SideEffectCallError elision_admitted=false first_missing=method0-finite-number-result-proof proof_required=callee-identity-stability+return-domain-number+failure-deopt-equivalence next=P-LEJIT-DYNAMIC-CALL-METHOD0-NUMRET-FINITE-RESULT-PROOF-2026-09-09"
        );
        let failure_equivalence_admitted = false;
        let helper_failure_channel = "nan-sentinel+side-effect-payload";
        let nonnumber_payload_available = true;
        let exception_payload_available = true;
        let method0_initlocal_value_payload_consumer_available = method0_property_numret_shape;
        let default_resume_materialization = method0_property_numret_shape;
        eprintln!(
            "[lejit-numret-failure-deopt-equivalence-contract] call_pc={call_pc} parsed_idx={parsed_idx} current_op={current_op} resume_pc={resume_pc} resume_op={resume_op} helper_failure_channel={helper_failure_channel} default_resume_materialization={default_resume_materialization} nonnumber_payload_available={nonnumber_payload_available} exception_payload_available={exception_payload_available} method0_initlocal_value_payload_consumer_available={method0_initlocal_value_payload_consumer_available} failure_equivalence_admitted={failure_equivalence_admitted} first_missing=method0-fail-closed-guard-or-branch-admission proof_required=callee-return-impossibility-or-generated-deopt-policy next=P-LEJIT-DYNAMIC-CALL-METHOD0-NUMRET-FAIL-CLOSED-OR-BRANCH-ADMISSION-2026-09-09"
        );
    }
    if env_flag_truthy("CRUFT_LEJIT_NUMRET_NAN_BRANCH_SOURCE_TRACE") {
        let helper_label = match parsed.get(parsed_idx).map(|(_, op)| op) {
            Some(ParsedOp::CallObjectMethod0NumRet { .. }) => "call_object_method0_numret",
            Some(ParsedOp::HostNativeMethod0NumRet { .. }) => "host_native_method0_numret",
            Some(ParsedOp::HostNativeMethod1NumRet { .. }) => "host_native_method1_numret",
            Some(ParsedOp::HostNativeMethod1ObjNumRet { .. }) => "host_native_method1_obj_numret",
            Some(ParsedOp::CallDirect { .. }) => "call_direct_numret",
            Some(ParsedOp::CallObjectMethod0ObjRet { .. }) => "call_object_method0_objret",
            other => {
                let _ = other;
                "unknown"
            }
        };
        let resume_op = parsed
            .iter()
            .find(|(pc, _)| *pc == resume_pc as usize)
            .map(|(_, op)| *op);
        eprintln!(
            "[lejit-numret-nan-branch-source] helper={helper_label} call_pc={call_pc} parsed_idx={parsed_idx} resume_pc={resume_pc} resume_op={resume_op:?} predicate=result-is-nan result_carrier=f64 branch=SideEffectCallError extra_live_slots={extra_live_slots:?} window=[{}] next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-PRELOAD-CALLMETHOD-INITLOCAL-ENTRY-CALLMETHOD-STATUS-BRANCH-SOURCE-2026-09-09",
            parsed_op_window(parsed, parsed_idx, 4)
        );
    }
    if env_flag_truthy("CRUFT_LEJIT_CALLMETHOD_VALUE_STACK_PREFIX_PUBLICATION_PROBE") {
        let resume_op = parsed
            .iter()
            .find(|(pc, _)| *pc == resume_pc as usize)
            .map(|(_, op)| *op);
        let continuation_requires_stack_prefix = matches!(
            resume_op,
            Some(
                ParsedOp::FunctionCallMethod { .. }
                    | ParsedOp::CallObjectMethod0Void { .. }
                    | ParsedOp::CallObjectMethod0ObjRet { .. }
                    | ParsedOp::CallObjectMethod0NumRet { .. }
                    | ParsedOp::CallObjectMethod1ObjBool { .. }
                    | ParsedOp::CallObjectMethod1ObjVoid { .. }
                    | ParsedOp::CallObjectMethod1MixedBool { .. }
                    | ParsedOp::CallObjectMethod1MixedNumRet { .. }
                    | ParsedOp::CallObjectMethod1MixedObjRet { .. }
                    | ParsedOp::CallObjectMethod1MixedString { .. }
                    | ParsedOp::CallObjectMethod1MixedVoid { .. }
                    | ParsedOp::CallObjectMethod2MixedBool { .. }
                    | ParsedOp::CallObjectMethod2MixedObjRet { .. }
                    | ParsedOp::CallObjectMethod2MixedVoid { .. }
                    | ParsedOp::CallObjectMethod3MixedBool { .. }
                    | ParsedOp::CallObjectMethod3MixedObjRet { .. }
                    | ParsedOp::CallObjectMethod4MixedBool { .. }
                    | ParsedOp::CallObjectMethod4MixedVoid { .. }
                    | ParsedOp::CallObjectMethod6MixedVoid { .. }
            )
        );
        let (prefix_depth, prefix_domains) = deopt_stack_prefix
            .map(|(values, domains)| {
                (
                    values.len(),
                    if domains.is_empty() {
                        "[]".to_string()
                    } else {
                        format!(
                            "[{}]",
                            domains
                                .iter()
                                .map(|domain| format!("{domain:?}"))
                                .collect::<Vec<_>>()
                                .join(",")
                        )
                    },
                )
            })
            .unwrap_or_else(|| (0, "[]".to_string()));
        let current_deopt_stack_depth = stack_prefix_depth;
        let current_deopt_stack_slots = stack_prefix_slots.len();
        eprintln!(
            "[lejit-callmethod-value-stack-prefix-publication] call_pc={call_pc} parsed_idx={parsed_idx} resume_pc={resume_pc} resume_op={resume_op:?} continuation_requires_stack_prefix={continuation_requires_stack_prefix} generated_stack_prefix_depth={prefix_depth} generated_stack_prefix_domains={prefix_domains} current_deopt_stack_depth={current_deopt_stack_depth} current_deopt_stack_slots={current_deopt_stack_slots} action=classify-publication execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-CALLMETHOD-VALUE-STACK-PREFIX-PUBLICATION-2026-09-12"
        );
    }
    let failed = builder.ins().fcmp(FloatCC::NotEqual, result, result);
    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    builder
        .ins()
        .brif(failed, deopt_block, &[], cont_block, &[]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let mut post_call_live_slots = first_read_local_slots(&parsed[parsed_idx + 1..]);
    for slot in extra_live_slots {
        push_unique_sorted(&mut post_call_live_slots, *slot);
    }
    let site_id = deopt_sites.len() as i64;
    let sentinel = if !stack_prefix_slots.is_empty() {
        let trip_with_frame_base_ref = trip_with_frame_base_ref
            .ok_or("CallMethod stack-prefix deopt requires deopt_trip_with_frame_base ref")?;
        let (stack_values, stack_domains) = deopt_stack_prefix
            .filter(|(values, domains)| values.len() == domains.len())
            .ok_or("CallMethod stack-prefix deopt values/domains missing")?;
        emit_side_effect_call_error_call_frame_stack_payload_deopt_trip(
            builder,
            trip_with_frame_base_ref,
            site_id,
            call_pc,
            resume_pc,
            &post_call_live_slots,
            stack_values,
            stack_domains,
            local_vars,
            deopt_sites,
        )?
    } else if post_call_live_slots.len() <= crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
        let site_id_v = builder.ins().iconst(I64, site_id);
        let mut regs = Vec::with_capacity(crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY);
        let mut live_locals = Vec::with_capacity(post_call_live_slots.len());
        for (idx, slot) in post_call_live_slots.iter().copied().enumerate() {
            let payload = if let Some(var) = local_vars.get(usize::from(slot)) {
                let local = builder.use_var(*var);
                if extra_live_slots.contains(&slot) {
                    deopt_payload_f64_bits(builder, local)
                } else {
                    deopt_payload_i64(builder, local)
                }
            } else {
                builder.ins().iconst(I64, 0)
            };
            regs.push(payload);
            live_locals.push(DeoptLiveLocal {
                interp_slot: slot,
                jit_location: JitLocation::Register(idx as u8),
            });
        }
        while regs.len() < crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
            regs.push(builder.ins().iconst(I64, 0));
        }
        deopt_sites.push(DeoptSite {
            reason: DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc,
            live_locals,
            stack_depth: stack_prefix_depth,
            stack_slots: stack_prefix_slots.clone(),
        });
        let call_inst = builder
            .ins()
            .call(trip_ref, &[site_id_v, regs[0], regs[1], regs[2], regs[3]]);
        builder.inst_results(call_inst)[0]
    } else {
        let trip_with_frame_base_ref = trip_with_frame_base_ref.ok_or(
            "CallDirect numeric-return status branch requires deopt_trip_with_frame_base ref",
        )?;
        let candidate = cwc_suffix_deopt_site_candidate(resume_pc as usize, &post_call_live_slots);
        let plan = call_direct0_value_store_dead_frame_base_deopt_plan(&candidate);
        deopt_sites.push(call_direct0_value_store_dead_deopt_site_from_candidate(
            call_pc, &candidate,
        ));
        emit_cwc_suffix_frame_base_deopt_trip(
            builder,
            &plan,
            trip_with_frame_base_ref,
            site_id,
            local_vars,
        )?
    };
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    Ok(())
}

pub(super) fn call_direct0_value_store_dead_needs_frame_base_deopt(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    parsed.iter().enumerate().any(|(idx, (_, op))| {
        matches!(
            op,
            ParsedOp::CallDirect0ValueStoreDead { .. }
                | ParsedOp::CapturedUpvalueCall0ObjRet { .. }
                | ParsedOp::CapturedUpvalueCall0ValueStoreDead { .. }
                | ParsedOp::CapturedUpvalueCall0PopTokenReturn { .. }
                | ParsedOp::CapturedUpvaluePostIncStoreDead { .. }
                | ParsedOp::ValueStoreKeep { .. }
                | ParsedOp::HostNativeMethod2Void { .. }
                | ParsedOp::ForOfFastNext { .. }
        ) && status_deopt_resume_live_slots(parsed, idx).len()
            > crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
    })
}

pub(super) fn call_direct2_obj_num_void_needs_frame_base_deopt(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    direct_call_pop_side_effect_sites(parsed)
        .into_iter()
        .filter(|site| site.arity == 2)
        .any(|site| {
            call_direct_pop_resume_pc(parsed, &site)
                .map(|(_, pop_index)| {
                    first_read_local_slots(&parsed[pop_index + 1..]).len()
                        > crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
                })
                .unwrap_or(false)
        })
}

pub(super) fn call_direct_numret_status_needs_frame_base_deopt(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    parsed.iter().enumerate().any(|(idx, (_, op))| {
        matches!(
            op,
            ParsedOp::CallDirect { .. }
                | ParsedOp::CallObjectMethod0NumRet { .. }
                | ParsedOp::HostNativeMethod0NumRet { .. }
                | ParsedOp::HostNativeMethod1NumRet { .. }
                | ParsedOp::HostNativeMethod1ObjNumRet { .. }
                | ParsedOp::ScannerCharCodeIsDigitPair { .. }
        ) && first_read_local_slots(&parsed[idx + 1..]).len()
            > crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
    })
}

pub(super) use super::post_write_transport::emit_cwc_suffix_frame_base_deopt_trip;

pub(super) fn emit_indexed_post_write_deopt_trip(
    builder: &mut FunctionBuilder,
    candidate: &IndexedPostWriteDeoptSiteCandidate,
    trip_ref: FuncRef,
    site_id: i64,
    local_vars: &[Variable],
) -> Result<ClValue, String> {
    let mut args = Vec::with_capacity(1 + crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY);
    args.push(builder.ins().iconst(I64, site_id));
    for local_slot in &candidate.argument_register_slots {
        let local = local_vars
            .get(*local_slot as usize)
            .ok_or_else(|| format!("indexed post-write local {local_slot} out of range"))?;
        let raw = builder.use_var(*local);
        if candidate.f64_bitcast_local_slots.contains(local_slot) {
            args.push(deopt_payload_f64_bits(builder, raw));
        } else {
            args.push(deopt_payload_i64(builder, raw));
        }
    }
    while args.len() < 1 + crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
        args.push(builder.ins().iconst(I64, 0));
    }
    if args.len() != 1 + crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
        return Err(format!(
            "indexed post-write deopt_trip arity must be {}, got {}",
            1 + crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY,
            args.len()
        ));
    }
    let call = builder.ins().call(trip_ref, &args);
    Ok(builder.inst_results(call)[0])
}

pub(super) fn emit_object_getprop_frame_base_payload(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    local_vars: &[Variable],
    stack_values: &[ClValue],
    stack_payload_plan: Option<&ObjectGetpropStackPrefixTypedPayloadPlan>,
) -> Result<ClValue, String> {
    if plan.helper_name != "jit_getprop_object_on_object_with_deopt_site" {
        return Err(format!(
            "object getprop frame-base helper mismatch: {}",
            plan.helper_name
        ));
    }
    if plan.helper_arg_count != 4 {
        return Err(format!(
            "object getprop frame-base helper arity must be 4, got {}",
            plan.helper_arg_count
        ));
    }
    if plan.frame_base_arg_index != 3 {
        return Err(format!(
            "object getprop frame-base arg index must be 3, got {}",
            plan.frame_base_arg_index
        ));
    }
    if !plan.register_local_slots.is_empty() {
        return Err("object getprop frame-base helper cannot carry register locals".to_string());
    }
    if !plan.expression_payload_slots.is_empty() {
        return Err(
            "object getprop frame-base helper cannot carry expression payloads".to_string(),
        );
    }
    if plan.frame_slot_size_bytes != 8 {
        return Err(format!(
            "object getprop frame slot size must be 8, got {}",
            plan.frame_slot_size_bytes
        ));
    }

    let spill_size = ((usize::from(plan.frame_prefix_slots)
        + plan.memory_payload_local_slots.len())
        * usize::from(plan.frame_slot_size_bytes)) as u32;
    let Some(spill_slot) = (spill_size > 0).then(|| {
        builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            spill_size,
            3,
        ))
    }) else {
        return Ok(builder.ins().iconst(I64, 0));
    };

    match (plan.frame_prefix_slots, stack_payload_plan) {
        (0, None) => {}
        (0, Some(_)) => {
            return Err(
                "object getprop stack payload plan present without frame prefix".to_string(),
            )
        }
        (_, None) => {
            return Err(
                "object getprop frame prefix requires a typed stack payload plan".to_string(),
            )
        }
        (prefix_slots, Some(payload_plan)) => {
            if payload_plan.frame_prefix_slots != prefix_slots
                || payload_plan.stack_slot_bytes != plan.frame_slot_size_bytes
                || payload_plan.lanes.len() != usize::from(prefix_slots)
            {
                return Err(
                    "object getprop stack payload plan disagrees with frame layout".to_string(),
                );
            }
            for lane in &payload_plan.lanes {
                let stack_index = usize::from(lane.stack_index);
                let raw = *stack_values.get(stack_index).ok_or_else(|| {
                    format!("object getprop stack payload lane {stack_index} missing")
                })?;
                let value = match lane.representation {
                    ObjectGetpropStackPrefixPayloadRepresentation::ObjectBits
                    | ObjectGetpropStackPrefixPayloadRepresentation::NumericI64 => {
                        if builder.func.dfg.value_type(raw) != I64 {
                            return Err(format!(
                                "object getprop stack payload lane {stack_index} requires i64"
                            ));
                        }
                        raw
                    }
                    ObjectGetpropStackPrefixPayloadRepresentation::NumberF64Bits => {
                        if builder.func.dfg.value_type(raw) != F64 {
                            return Err(format!(
                                "object getprop stack payload lane {stack_index} requires f64"
                            ));
                        }
                        deopt_payload_f64_bits(builder, raw)
                    }
                };
                let offset = i32::from(lane.stack_index) * i32::from(plan.frame_slot_size_bytes);
                builder.ins().stack_store(value, spill_slot, offset);
            }
        }
    }

    for (i, local_slot) in plan.memory_payload_local_slots.iter().copied().enumerate() {
        let local = local_vars.get(local_slot as usize).ok_or_else(|| {
            format!("object getprop frame-base payload local {local_slot} out of range")
        })?;
        let raw = builder.use_var(*local);
        let value = if plan.f64_bitcast_local_slots.contains(&local_slot) {
            deopt_payload_f64_bits(builder, raw)
        } else {
            deopt_payload_i64(builder, raw)
        };
        let offset = ((usize::from(plan.frame_prefix_slots) + i)
            * usize::from(plan.frame_slot_size_bytes)) as i32;
        builder.ins().stack_store(value, spill_slot, offset);
    }

    Ok(builder.ins().stack_addr(I64, spill_slot, 0))
}

pub(super) fn emit_local_array_indexed_helper_frame_base_payload(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    local_vars: &[Variable],
) -> Result<ClValue, String> {
    if plan.helper_name != "jit_getindex_obj_on_object_with_deopt_site" {
        return Err(format!(
            "local-array getindex frame-base helper mismatch: {}",
            plan.helper_name
        ));
    }
    if plan.helper_arg_count != 4 {
        return Err(format!(
            "local-array getindex frame-base helper arity must be 4, got {}",
            plan.helper_arg_count
        ));
    }
    if plan.frame_base_arg_index != 3 {
        return Err(format!(
            "local-array getindex frame-base arg index must be 3, got {}",
            plan.frame_base_arg_index
        ));
    }
    if !plan.register_local_slots.is_empty() {
        return Err(
            "local-array getindex frame-base helper cannot carry register locals".to_string(),
        );
    }
    if !plan.expression_payload_slots.is_empty() {
        return Err(
            "local-array getindex frame-base helper cannot carry expression payloads".to_string(),
        );
    }
    if plan.frame_slot_size_bytes != 8 {
        return Err(format!(
            "local-array getindex frame slot size must be 8, got {}",
            plan.frame_slot_size_bytes
        ));
    }

    let spill_size = ((usize::from(plan.frame_prefix_slots)
        + plan.memory_payload_local_slots.len())
        * usize::from(plan.frame_slot_size_bytes)) as u32;
    let Some(spill_slot) = (spill_size > 0).then(|| {
        builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            spill_size,
            3,
        ))
    }) else {
        return Ok(builder.ins().iconst(I64, 0));
    };

    for (i, local_slot) in plan.memory_payload_local_slots.iter().copied().enumerate() {
        let local = local_vars.get(local_slot as usize).ok_or_else(|| {
            format!("local-array getindex frame-base payload local {local_slot} out of range")
        })?;
        let raw = builder.use_var(*local);
        let value = if plan.f64_bitcast_local_slots.contains(&local_slot) {
            deopt_payload_f64_bits(builder, raw)
        } else {
            deopt_payload_i64(builder, raw)
        };
        let offset = ((usize::from(plan.frame_prefix_slots) + i)
            * usize::from(plan.frame_slot_size_bytes)) as i32;
        builder.ins().stack_store(value, spill_slot, offset);
    }

    Ok(builder.ins().stack_addr(I64, spill_slot, 0))
}

pub(super) fn emit_numeric_getprop_frame_base_payload(
    builder: &mut FunctionBuilder,
    plan: &CwcSuffixFrameBaseDeoptPlan,
    local_vars: &[Variable],
    expression_payload_values: &[(u16, ClValue)],
) -> Result<ClValue, String> {
    if plan.helper_name != "jit_getprop_number_f64_on_object_with_deopt_site" {
        return Err(format!(
            "numeric getprop frame-base helper mismatch: {}",
            plan.helper_name
        ));
    }
    if plan.helper_arg_count != 4 {
        return Err(format!(
            "numeric getprop frame-base helper arity must be 4, got {}",
            plan.helper_arg_count
        ));
    }
    if plan.frame_base_arg_index != 3 {
        return Err(format!(
            "numeric getprop frame-base arg index must be 3, got {}",
            plan.frame_base_arg_index
        ));
    }
    if plan.frame_slot_size_bytes != 8 {
        return Err(format!(
            "numeric getprop frame slot size must be 8, got {}",
            plan.frame_slot_size_bytes
        ));
    }

    let local_payload_bytes =
        plan.memory_payload_local_slots.len() * usize::from(plan.frame_slot_size_bytes);
    let expression_payload_bytes = plan
        .expression_payload_slots
        .iter()
        .map(|payload| {
            usize::try_from(payload.stack_slot_offset.max(0)).unwrap_or(0)
                + usize::from(plan.frame_slot_size_bytes)
        })
        .max()
        .unwrap_or(0);
    let spill_size = local_payload_bytes.max(expression_payload_bytes) as u32;
    if spill_size == 0 {
        return Ok(builder.ins().iconst(I64, 0));
    }
    let spill_slot = builder.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        spill_size,
        3,
    ));

    for (i, local_slot) in plan.memory_payload_local_slots.iter().copied().enumerate() {
        let local = local_vars.get(local_slot as usize).ok_or_else(|| {
            format!("numeric getprop frame-base payload local {local_slot} out of range")
        })?;
        let raw = builder.use_var(*local);
        let value = if plan.f64_bitcast_local_slots.contains(&local_slot) {
            deopt_payload_f64_bits(builder, raw)
        } else {
            deopt_payload_i64(builder, raw)
        };
        let offset = (i * usize::from(plan.frame_slot_size_bytes)) as i32;
        builder.ins().stack_store(value, spill_slot, offset);
    }

    for payload in &plan.expression_payload_slots {
        let (_, raw) = expression_payload_values
            .iter()
            .find(|(interp_slot, _)| *interp_slot == payload.interp_slot)
            .copied()
            .ok_or_else(|| {
                format!(
                    "numeric getprop expression payload for local {} missing",
                    payload.interp_slot
                )
            })?;
        let value = if payload.f64_bitcast {
            deopt_payload_f64_bits(builder, raw)
        } else {
            deopt_payload_i64(builder, raw)
        };
        builder
            .ins()
            .stack_store(value, spill_slot, payload.stack_slot_offset);
    }

    Ok(builder.ins().stack_addr(I64, spill_slot, 0))
}

pub(super) use super::post_write_transport::emit_cwc_suffix_frame_base_expression_deopt_trip;

#[cfg(test)]
mod tests {
    use super::{owned_string_push_precommit_deopt_plan, LocalDomain};
    use crate::translator::osr_metadata::NormalizedOsrOwnedStringPushStackShape;

    #[test]
    fn owned_string_push_plan_replays_the_call_and_only_then_consumes_pop() {
        let plan =
            owned_string_push_precommit_deopt_plan(&NormalizedOsrOwnedStringPushStackShape {
                call_pc: 46,
                pop_pc: 48,
                receiver_slot: 17,
                stack_depth: 3,
            })
            .expect("exact three-lane owned-string push shape should plan");
        assert_eq!(plan.call_pc, 46);
        assert_eq!(plan.resume_pc, 46);
        assert_eq!(plan.committed_pop_pc, 48);
        assert_eq!(
            plan.stack_domains,
            [
                LocalDomain::ObjectBits,
                LocalDomain::RawF64,
                LocalDomain::OwnedStringResult,
            ]
        );
    }

    #[test]
    fn owned_string_push_plan_refuses_nonthree_lane_or_nonforward_pop() {
        assert!(
            owned_string_push_precommit_deopt_plan(&NormalizedOsrOwnedStringPushStackShape {
                call_pc: 46,
                pop_pc: 48,
                receiver_slot: 17,
                stack_depth: 2,
            })
            .is_none()
        );
        assert!(
            owned_string_push_precommit_deopt_plan(&NormalizedOsrOwnedStringPushStackShape {
                call_pc: 46,
                pop_pc: 46,
                receiver_slot: 17,
                stack_depth: 3,
            })
            .is_none()
        );
    }
}
