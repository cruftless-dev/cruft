use rusty_js_bytecode::compiler::FunctionProto;

use super::admission_parse::parse_bytecode_with_stable_callee_preloads;
use super::admission_rewrite::{
    entry_this_constructor_field_store_mixed_value_admission_allowed,
    interop_require_default_value_return_object_slots, object_entry_return_candidate,
    rewrite_getprop_truthy_branch_domain, rewrite_interop_require_default_keep_chain,
    rewrite_local_origin_true_keep_materialization,
    rewrite_scanner_extended_unicode_identifier_keep_chain,
    rewrite_scanner_peek_unicode_identifier_keep_chain, rewrite_value_jump_to_return,
};
use super::admission_sim::{simulate_block_stack, simulate_current_block_stack_suffix};
use super::admission_types::{Origin, ParsedOp};
use super::domain::mixed_domain_slots;
use super::object_rmw_contracts::{
    direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry_summary,
    direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry_summary,
    direct_object_field_rmw_expression_value_executable_deopt_table_reentry_summary,
    direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry_summary,
    direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry_summary,
    direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry_summary,
    direct_object_field_rmw_expression_value_generated_branch_consumption_reentry_summary,
    direct_object_field_rmw_expression_value_generated_setprop_execution_admission_summary,
    direct_object_field_rmw_expression_value_lowering_consumer_contract_summary,
    direct_object_field_rmw_expression_value_materialization_plan_summary,
    direct_object_field_rmw_expression_value_named_writeback_deopt_contract,
    direct_object_field_rmw_expression_value_named_writeback_deopt_contract_summary_from_contract,
    direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry_summary,
    direct_object_field_rmw_expression_value_postwrite_local_bridge_contract_summary,
    direct_object_field_rmw_expression_value_status_branch_consumption_reentry_summary,
    direct_object_field_rmw_expression_value_status_helper_commit_order_reentry_summary,
    direct_object_field_rmw_expression_value_status_lattice_reentry_summary,
    direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry_summary,
    direct_object_field_rmw_multiwrite_post_write_resume_contract_summary,
    direct_object_field_rmw_post_write_full_resume_state_contract,
    direct_object_field_rmw_post_write_full_resume_state_contract_summary,
    direct_object_field_rmw_post_write_status_branch_consumption_summary,
    direct_object_field_rmw_segments, direct_object_field_rmw_segments_summary_from_segments,
};
use super::policy::{entry_this_object_payload_policy_enabled, env_flag_truthy};
use super::push_unique_sorted;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryPackedReadEntryRequest {
    pub object_param_slot: u16,
    pub indexed_read_count: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrdinaryPackedLoopDomainRequest {
    pub packed_read: OrdinaryPackedReadEntryRequest,
    pub safe_i64_local_slots: Vec<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryPackedPositiveStepRangeRequest {
    pub packed_read: OrdinaryPackedReadEntryRequest,
    pub induction_slot: u16,
    pub bound_receiver_slot: u16,
    pub bound_read_pc: usize,
    pub step: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryArrayObjectFieldTransactionRequest {
    pub object_param_slot: u16,
    pub numeric_param_slot: u16,
    pub iteration_count: u16,
    pub field_read_count: u16,
    pub field_write_count: u16,
    pub field_count: u8,
    pub field_prop_idxs: [u16; 8],
}

pub fn ordinary_array_object_field_transaction_request(
    proto: &FunctionProto,
) -> Option<OrdinaryArrayObjectFieldTransactionRequest> {
    if proto.params != 2
        || !proto.has_simple_parameters
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .ok()?;
    ordinary_array_object_field_transaction_request_from_parsed(&parsed, true)
}

pub fn ordinary_array_object_field_transaction_request_diagnostic(proto: &FunctionProto) -> String {
    if proto.params != 2
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
    {
        return format!(
            "prototype params={} rest={} arguments={} class={} async={} generator={}",
            proto.params,
            proto.rest_param_slot.is_some(),
            proto.arguments_slot.is_some(),
            proto.is_class_constructor,
            proto.is_async,
            proto.is_generator,
        );
    }
    let parsed = match parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    ) {
        Ok(parsed) => parsed,
        Err(_) => return "parse=refused".to_string(),
    };
    let mut reads_arg0 = false;
    let mut reads_arg1 = false;
    let mut reads_parameter_local0 = false;
    let mut reads_parameter_local1 = false;
    let mut iteration_count = 0u16;
    let mut field_read_count = 0u16;
    let mut field_write_count = 0u16;
    let mut indexed_mutation_count = 0u16;
    let mut backward_jump_count = 0u16;
    for (pc, op) in &parsed {
        match op {
            ParsedOp::LoadArg(0) => reads_arg0 = true,
            ParsedOp::LoadArg(1) => reads_arg1 = true,
            ParsedOp::LoadLocal(0) => reads_parameter_local0 = true,
            ParsedOp::LoadLocal(1) => reads_parameter_local1 = true,
            ParsedOp::ForOfFastNext { .. } => iteration_count += 1,
            ParsedOp::GetPropOnObject(_) => field_read_count += 1,
            ParsedOp::SetPropOnObject(_) => field_write_count += 1,
            ParsedOp::SetIndexOnObject | ParsedOp::BranchJoinedSetIndexOnObject(_) => {
                indexed_mutation_count += 1
            }
            ParsedOp::Jump(target)
            | ParsedOp::JumpIfTrue(target)
            | ParsedOp::JumpIfFalse(target)
                if *target < *pc =>
            {
                backward_jump_count += 1
            }
            _ => {}
        }
    }
    format!(
        "parsed={} arg0={} arg1={} local0={} local1={} simple_params={} for_of={} field_reads={} field_writes={} indexed_mutations={} backward_jumps={}",
        parsed.len(),
        reads_arg0,
        reads_arg1,
        reads_parameter_local0,
        reads_parameter_local1,
        proto.has_simple_parameters,
        iteration_count,
        field_read_count,
        field_write_count,
        indexed_mutation_count,
        backward_jump_count,
    )
}

fn ordinary_array_object_field_transaction_request_from_parsed(
    parsed: &[(usize, ParsedOp)],
    parameter_locals_are_arguments: bool,
) -> Option<OrdinaryArrayObjectFieldTransactionRequest> {
    let mut reads_arg0 = false;
    let mut reads_arg1 = false;
    let mut iteration_count = 0u16;
    let mut field_read_count = 0u16;
    let mut field_write_count = 0u16;
    let mut field_count = 0u8;
    let mut field_prop_idxs = [0u16; 8];
    let mut has_backward_jump = false;

    for (pc, op) in parsed {
        match op {
            ParsedOp::LoadArg(0) | ParsedOp::LoadLocal(0) if parameter_locals_are_arguments => {
                reads_arg0 = true
            }
            ParsedOp::LoadArg(1) | ParsedOp::LoadLocal(1) if parameter_locals_are_arguments => {
                reads_arg1 = true
            }
            ParsedOp::ForOfFastNext { .. } => {
                iteration_count = iteration_count.checked_add(1)?;
            }
            ParsedOp::GetPropOnObject(_) => {
                field_read_count = field_read_count.checked_add(1)?;
            }
            ParsedOp::SetPropOnObject(prop_idx) => {
                field_write_count = field_write_count.checked_add(1)?;
                let present = field_prop_idxs[..usize::from(field_count)].contains(prop_idx);
                if !present {
                    let slot = usize::from(field_count);
                    *field_prop_idxs.get_mut(slot)? = *prop_idx;
                    field_count = field_count.checked_add(1)?;
                }
            }
            ParsedOp::SetIndexOnObject | ParsedOp::BranchJoinedSetIndexOnObject(_) => {
                return None;
            }
            ParsedOp::Jump(target)
            | ParsedOp::JumpIfTrue(target)
            | ParsedOp::JumpIfFalse(target)
                if *target < *pc =>
            {
                has_backward_jump = true
            }
            _ => {}
        }
    }

    (reads_arg0
        && reads_arg1
        && iteration_count > 0
        && field_read_count > 0
        && field_write_count > 0
        && field_count > 0
        && has_backward_jump)
        .then_some(OrdinaryArrayObjectFieldTransactionRequest {
            object_param_slot: 0,
            numeric_param_slot: 1,
            iteration_count,
            field_read_count,
            field_write_count,
            field_count,
            field_prop_idxs,
        })
}

pub const ORDINARY_PACKED_READ_OBJECT_PARAM_SLOT: u16 = 1;

pub fn ordinary_packed_read_entry_request(
    proto: &FunctionProto,
) -> Option<OrdinaryPackedReadEntryRequest> {
    if proto.params != 2 || proto.rest_param_slot.is_some() || proto.arguments_slot.is_some() {
        return None;
    }
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    );
    let parsed = match parsed {
        Ok(parsed) => parsed,
        Err(error) => {
            if env_flag_truthy("CRUFT_LEJIT_ORDINARY_PACKED_READ_REQUEST_TRACE")
                && std::env::var("CRUFT_LEJIT_ORDINARY_PACKED_READ_REQUEST_TRACE_NAME")
                    .map(|name| name == proto.display_name)
                    .unwrap_or(true)
            {
                eprintln!(
                    "[lejit-ordinary-packed-read-request] name={} result=refused params={} reason=parse-error:{error}",
                    proto.display_name, proto.params
                );
            }
            return None;
        }
    };
    let request = ordinary_packed_read_entry_request_diagnosed(&parsed);
    if let Err(reason) = &request {
        if env_flag_truthy("CRUFT_LEJIT_ORDINARY_PACKED_READ_REQUEST_TRACE")
            && std::env::var("CRUFT_LEJIT_ORDINARY_PACKED_READ_REQUEST_TRACE_NAME")
                .map(|name| name == proto.display_name)
                .unwrap_or(true)
        {
            let ops = parsed
                .iter()
                .map(|(pc, op)| format!("{pc}:{op:?}"))
                .collect::<Vec<_>>()
                .join(" | ");
            eprintln!(
                "[lejit-ordinary-packed-read-request] name={} result=refused params={} reason={} ops=[{}]",
                proto.display_name, proto.params, reason, ops
            );
        }
    }
    request.ok()
}

pub fn ordinary_packed_loop_domain_request(
    proto: &FunctionProto,
) -> Option<OrdinaryPackedLoopDomainRequest> {
    if proto.params != 2 || proto.rest_param_slot.is_some() || proto.arguments_slot.is_some() {
        return None;
    }
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .ok()?;
    ordinary_packed_loop_domain_request_from_parsed(&parsed)
}

pub fn ordinary_packed_positive_step_range_request(
    proto: &FunctionProto,
) -> Option<OrdinaryPackedPositiveStepRangeRequest> {
    if proto.params != 2 || proto.rest_param_slot.is_some() || proto.arguments_slot.is_some() {
        return None;
    }
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .ok()?;
    ordinary_packed_positive_step_range_request_from_parsed(&parsed)
}

pub fn ordinary_packed_positive_step_range_safe_i64_add_sites(
    proto: &FunctionProto,
    packed_len_safe_i64: i64,
) -> Option<Vec<usize>> {
    let parsed = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .ok()?;
    let request = ordinary_packed_positive_step_range_request_from_parsed(&parsed)?;
    let mut sites =
        super::bounded_induction::ordinary_packed_positive_step_range_safe_i64_add_sites(
            &parsed,
            request,
            packed_len_safe_i64,
        )?
        .into_iter()
        .collect::<Vec<_>>();
    sites.sort_unstable();
    Some(sites)
}

fn ordinary_packed_read_entry_request_from_parsed(
    parsed: &[(usize, ParsedOp)],
) -> Option<OrdinaryPackedReadEntryRequest> {
    ordinary_packed_read_entry_request_diagnosed(parsed).ok()
}

fn ordinary_packed_loop_domain_request_from_parsed(
    parsed: &[(usize, ParsedOp)],
) -> Option<OrdinaryPackedLoopDomainRequest> {
    let packed_read = ordinary_packed_read_entry_request_from_parsed(parsed)?;
    let has_backedge = parsed.iter().any(|(pc, op)| {
        matches!(
            op,
            ParsedOp::Jump(target) | ParsedOp::JumpIfTrue(target) | ParsedOp::JumpIfFalse(target)
                if target < pc
        )
    });
    if !has_backedge {
        return None;
    }

    let domains = mixed_domain_slots(parsed, &[]);
    let safe_i64_local_slots = domains
        .i64_slots
        .into_iter()
        .filter(|slot| {
            parsed.iter().any(|(_, op)| {
                matches!(op, ParsedOp::StoreLocal(stored) | ParsedOp::InitLocal(stored) if stored == slot)
            })
        })
        .collect::<Vec<_>>();
    (!safe_i64_local_slots.is_empty()).then_some(OrdinaryPackedLoopDomainRequest {
        packed_read,
        safe_i64_local_slots,
    })
}

fn ordinary_packed_positive_step_range_request_from_parsed(
    parsed: &[(usize, ParsedOp)],
) -> Option<OrdinaryPackedPositiveStepRangeRequest> {
    let packed_read = ordinary_packed_read_entry_request_from_parsed(parsed)?;
    let (header_index, induction_slot, bound_receiver_slot, bound_read_pc) =
        parsed.iter().enumerate().find_map(|(index, _)| {
            let (
                Some((_, ParsedOp::LoadLocal(induction_slot))),
                Some((_, ParsedOp::LoadLocal(bound_receiver_slot))),
                Some((bound_read_pc, ParsedOp::IcPropertyGet(_))),
                Some((_, ParsedOp::Lt)),
                Some((_, ParsedOp::JumpIfFalse(_))),
            ) = (
                parsed.get(index),
                parsed.get(index + 1),
                parsed.get(index + 2),
                parsed.get(index + 3),
                parsed.get(index + 4),
            )
            else {
                return None;
            };
            (*bound_receiver_slot == packed_read.object_param_slot).then_some((
                index,
                *induction_slot,
                *bound_receiver_slot,
                *bound_read_pc,
            ))
        })?;
    let mut update = None;
    for index in 0..parsed.len().saturating_sub(4) {
        let step = match parsed.get(index + 1).map(|(_, op)| op) {
            Some(ParsedOp::PushI32(step)) if *step > 0 => *step,
            _ => continue,
        };
        if matches!(parsed[index].1, ParsedOp::LoadLocal(slot) if slot == induction_slot)
            && matches!(parsed[index + 2].1, ParsedOp::Add | ParsedOp::AddI64)
            && matches!(parsed[index + 3].1, ParsedOp::Dup)
            && matches!(parsed[index + 4].1, ParsedOp::StoreLocal(slot) if slot == induction_slot)
        {
            if update.replace((index, step)).is_some() {
                return None;
            }
        }
    }
    let (update_index, step) = update?;
    let induction_writes = parsed
        .iter()
        .enumerate()
        .filter(|(_, (_, op))| {
            matches!(op, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if *slot == induction_slot)
        })
        .collect::<Vec<_>>();
    let (init_index, (_, init_op)) = induction_writes.first().copied()?;
    let zero_initialized = matches!(init_op, ParsedOp::InitLocal(_))
        && init_index > 0
        && matches!(parsed[init_index - 1].1, ParsedOp::PushI32(0));
    if induction_writes.len() != 2
        || !zero_initialized
        || init_index >= header_index
        || induction_writes[1].0 != update_index + 4
        || !parsed.iter().any(|(pc, op)| {
            matches!(op, ParsedOp::Jump(target) if *target == parsed[header_index].0 && *pc > parsed[update_index].0)
        })
    {
        return None;
    }
    Some(OrdinaryPackedPositiveStepRangeRequest {
        packed_read,
        induction_slot,
        bound_receiver_slot,
        bound_read_pc,
        step,
    })
}

fn ordinary_packed_read_entry_request_diagnosed(
    parsed: &[(usize, ParsedOp)],
) -> Result<OrdinaryPackedReadEntryRequest, String> {
    let mut indexed_read_count = 0u16;
    for (index, (pc, op)) in parsed.iter().enumerate() {
        let allowed = matches!(
            op,
            ParsedOp::LoadArg(_)
                | ParsedOp::LoadLocal(_)
                | ParsedOp::StoreLocal(_)
                | ParsedOp::InitLocal(_)
                | ParsedOp::Dup
                | ParsedOp::Pop
                | ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::Add
                | ParsedOp::Sub
                | ParsedOp::Mul
                | ParsedOp::Div
                | ParsedOp::Inc
                | ParsedOp::Dec
                | ParsedOp::Lt
                | ParsedOp::Le
                | ParsedOp::Gt
                | ParsedOp::Ge
                | ParsedOp::Eq
                | ParsedOp::Ne
                | ParsedOp::StrictEq
                | ParsedOp::StrictNe
                | ParsedOp::Jump(_)
                | ParsedOp::JumpIfTrue(_)
                | ParsedOp::JumpIfFalse(_)
                | ParsedOp::Return
                | ParsedOp::ReturnUndef
                | ParsedOp::ToNumeric
                | ParsedOp::IcPropertyGet(_)
                | ParsedOp::GetIndexOnObject
        );
        if !allowed {
            return Err(format!("pc={pc} op={op:?} is outside the request alphabet"));
        }
        if let ParsedOp::IcPropertyGet(ic_slot) = op {
            let stack = simulate_block_stack(&parsed[..index])
                .ok_or_else(|| format!("pc={pc} length receiver stack simulation refused"))?;
            if stack.last() != Some(&Origin::Local(1))
                || !crate::ic_table::IC_TABLE
                    .get(*ic_slot as usize)
                    .is_some_and(|entry| {
                        entry.key == "length"
                            && matches!(entry.kind, crate::ic_table::IcEntryKind::PropertyGet)
                    })
            {
                return Err(format!(
                    "pc={pc} IcPropertyGet({ic_slot}) is not local-1 length (stack={stack:?})"
                ));
            }
        }
        if !matches!(op, ParsedOp::GetIndexOnObject) {
            continue;
        }
        let stack = simulate_block_stack(&parsed[..index])
            .ok_or_else(|| format!("pc={pc} indexed-read stack simulation refused"))?;
        let receiver = stack
            .get(stack.len().checked_sub(2).ok_or_else(|| {
                format!("pc={pc} indexed-read lacks receiver/index stack pair (stack={stack:?})")
            })?)
            .ok_or_else(|| format!("pc={pc} indexed-read receiver missing (stack={stack:?})"))?;
        if *receiver != Origin::Local(1) {
            return Err(format!(
                "pc={pc} indexed-read receiver is {receiver:?}, not Local(1) (stack={stack:?})"
            ));
        }
        indexed_read_count = indexed_read_count
            .checked_add(1)
            .ok_or_else(|| "indexed-read count overflow".to_string())?;
    }
    (indexed_read_count > 0)
        .then_some(OrdinaryPackedReadEntryRequest {
            object_param_slot: ORDINARY_PACKED_READ_OBJECT_PARAM_SLOT,
            indexed_read_count,
        })
        .ok_or_else(|| "body has no indexed read".to_string())
}

pub(super) fn function_tier_has_named_property_write(proto: &FunctionProto) -> bool {
    parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
    .map(|parsed| {
        parsed
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::SetPropOnObject(_)))
    })
    .unwrap_or(false)
}

pub(super) fn function_tier_simple_value_setprop_status_contract(
    parsed: &[(usize, ParsedOp)],
) -> bool {
    let mut setprop_count = 0usize;
    for (site_index, (_, op)) in parsed.iter().enumerate() {
        if !matches!(op, ParsedOp::SetPropOnObject(_)) {
            continue;
        }
        setprop_count += 1;
        let Some(stack) = simulate_current_block_stack_suffix(&parsed[..site_index])
            .or_else(|| simulate_block_stack(&parsed[..site_index]))
        else {
            return false;
        };
        if stack.len() < 2 {
            return false;
        }
        let receiver = stack[stack.len() - 2];
        let value = stack[stack.len() - 1];
        let receiver_supported = matches!(receiver, Origin::Local(_) | Origin::ThisObject);
        let value_supported = matches!(
            value,
            Origin::Local(_) | Origin::Null | Origin::BooleanLiteral
        );
        if !receiver_supported || !value_supported {
            return false;
        }
    }
    setprop_count > 0
}

pub(super) fn refuse_function_tier_named_property_write(
    proto: &FunctionProto,
    osr_mode: bool,
) -> Result<(), String> {
    if osr_mode || !function_tier_has_named_property_write(proto) {
        return Ok(());
    }
    if let Ok(parsed) = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    ) {
        if entry_this_constructor_field_store_mixed_value_admission_allowed(&parsed, proto) {
            return Ok(());
        }
        let segments = direct_object_field_rmw_segments(&parsed);
        let expression_named_writeback_deopt_contract =
            direct_object_field_rmw_expression_value_named_writeback_deopt_contract(
                &parsed,
                &segments,
                proto.locals.len(),
            );
        if expression_named_writeback_deopt_contract
            .as_ref()
            .is_some_and(|contract| contract.contract_publishable)
        {
            return Ok(());
        }
        if function_tier_simple_value_setprop_status_contract(&parsed) {
            return Ok(());
        }
        if entry_this_object_payload_policy_enabled() {
            if direct_object_field_rmw_post_write_full_resume_state_contract(
                &parsed,
                &segments,
                proto.locals.len(),
            )
            .is_some_and(|contract| contract.all_post_write_sites_have_full_resume_state)
            {
                return Ok(());
            }
        }
        if env_flag_truthy("CRUFT_LEJIT_FUNCTION_TIER_SETPROP_REFUSAL_TRACE") {
            eprintln!(
                "[function-tier-setprop-refusal] proto={} params={} locals={} segments={} multiwrite={} expression_plan={} expression_consumer={} expression_postwrite_bridge={} expression_postwrite_deopt={} expression_branch_consumer={} expression_deopt_table={} expression_trip_helper={} expression_status_commit={} expression_status_lattice={} expression_status_branch={} expression_dual_status_emission={} expression_dual_status_priority={} expression_framebase_deopt={} expression_framebase_consumer={} expression_executable_dual_status={} expression_execution_admission={} expression_named_writeback_deopt={} postwrite={} full_resume={} next=P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-SETPROPONOBJECT-EXPRESSION-VALUE-FUNCTION-TIER-REFUSAL-RELAXATION-2026-09-20",
                proto.display_name,
                proto.params,
                proto.locals.len(),
                direct_object_field_rmw_segments_summary_from_segments(&segments),
                direct_object_field_rmw_multiwrite_post_write_resume_contract_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_materialization_plan_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_lowering_consumer_contract_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_postwrite_local_bridge_contract_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_postwrite_deopt_publication_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_generated_branch_consumption_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_executable_deopt_table_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_trip_helper_lane_consumption_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_status_helper_commit_order_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_status_lattice_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_status_branch_consumption_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_dual_status_branch_emission_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_dual_status_branch_lowering_priority_reentry_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_expression_value_framebase_deopt_publication_reentry_summary(
                    &parsed,
                    &segments,
                    proto.locals.len(),
                ),
                direct_object_field_rmw_expression_value_framebase_deopt_lowering_consumer_reentry_summary(
                    &parsed,
                    &segments,
                    proto.locals.len(),
                ),
                direct_object_field_rmw_expression_value_executable_dual_status_branch_emission_reentry_summary(
                    &parsed,
                    &segments,
                    proto.locals.len(),
                ),
                direct_object_field_rmw_expression_value_generated_setprop_execution_admission_summary(
                    &parsed,
                    &segments,
                    proto.locals.len(),
                ),
                expression_named_writeback_deopt_contract
                    .as_ref()
                    .map(|contract| {
                        direct_object_field_rmw_expression_value_named_writeback_deopt_contract_summary_from_contract(
                            contract,
                        )
                    })
                    .unwrap_or_else(|| {
                        "direct_object_field_rmw_expression_value_named_writeback_deopt_contract=None"
                            .to_string()
                    }),
                direct_object_field_rmw_post_write_status_branch_consumption_summary(
                    &parsed,
                    &segments
                ),
                direct_object_field_rmw_post_write_full_resume_state_contract_summary(
                    &parsed,
                    &segments,
                    proto.locals.len(),
                ),
            );
        }
    }
    Err(
        "function-tier SetPropOnObject disabled until named property writeback/deopt contract closes"
            .to_string(),
    )
}

pub(super) fn plain_entry_interop_require_default_object_return_candidate(
    proto: &FunctionProto,
) -> bool {
    let Ok(mut parsed) = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    ) else {
        return false;
    };
    rewrite_value_jump_to_return(&mut parsed);
    rewrite_interop_require_default_keep_chain(&mut parsed);
    rewrite_getprop_truthy_branch_domain(&mut parsed);
    rewrite_scanner_extended_unicode_identifier_keep_chain(&mut parsed);
    rewrite_scanner_peek_unicode_identifier_keep_chain(&mut parsed);
    rewrite_local_origin_true_keep_materialization(&mut parsed);
    let mut slots = mixed_domain_slots(&parsed, &[]);
    for slot in interop_require_default_value_return_object_slots(&parsed) {
        push_unique_sorted(&mut slots.object_slots, slot);
        slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
    }
    !slots.object_slots.is_empty() && object_entry_return_candidate(&parsed, &slots)
}

#[cfg(test)]
mod ordinary_packed_read_entry_request_tests {
    use super::*;

    #[test]
    fn publishes_generic_object_first_iteration_field_transaction_shape() {
        let parsed = vec![
            (0, ParsedOp::LoadArg(0)),
            (3, ParsedOp::LoadArg(1)),
            (
                6,
                ParsedOp::ForOfFastNext {
                    iter_slot: 2,
                    bind_slot: 3,
                    done_target: 48,
                    next_iter_target: 6,
                },
            ),
            (12, ParsedOp::GetPropOnObject(7)),
            (15, ParsedOp::SetPropOnObject(7)),
            (18, ParsedOp::Jump(6)),
        ];

        assert_eq!(
            ordinary_array_object_field_transaction_request_from_parsed(&parsed, true),
            Some(OrdinaryArrayObjectFieldTransactionRequest {
                object_param_slot: 0,
                numeric_param_slot: 1,
                iteration_count: 1,
                field_read_count: 1,
                field_write_count: 1,
                field_count: 1,
                field_prop_idxs: [7, 0, 0, 0, 0, 0, 0, 0],
            })
        );
    }

    #[test]
    fn parameter_local_reads_require_simple_parameter_provenance() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(0)),
            (3, ParsedOp::LoadLocal(1)),
            (
                6,
                ParsedOp::ForOfFastNext {
                    iter_slot: 2,
                    bind_slot: 3,
                    done_target: 48,
                    next_iter_target: 6,
                },
            ),
            (12, ParsedOp::GetPropOnObject(7)),
            (15, ParsedOp::SetPropOnObject(7)),
            (18, ParsedOp::Jump(6)),
        ];

        assert!(
            ordinary_array_object_field_transaction_request_from_parsed(&parsed, true).is_some()
        );
        assert!(
            ordinary_array_object_field_transaction_request_from_parsed(&parsed, false).is_none()
        );
    }

    #[test]
    fn refuses_indexed_mutation_in_object_field_transaction_shape() {
        let parsed = vec![
            (0, ParsedOp::LoadArg(0)),
            (3, ParsedOp::LoadArg(1)),
            (
                6,
                ParsedOp::ForOfFastNext {
                    iter_slot: 2,
                    bind_slot: 3,
                    done_target: 48,
                    next_iter_target: 6,
                },
            ),
            (12, ParsedOp::GetPropOnObject(7)),
            (15, ParsedOp::SetPropOnObject(7)),
            (18, ParsedOp::SetIndexOnObject),
            (19, ParsedOp::Jump(6)),
        ];

        assert_eq!(
            ordinary_array_object_field_transaction_request_from_parsed(&parsed, true),
            None
        );
    }

    #[test]
    fn admits_read_only_local_object_index_shape() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(1)),
            (3, ParsedOp::LoadLocal(0)),
            (6, ParsedOp::GetIndexOnObject),
            (7, ParsedOp::Return),
        ];
        assert_eq!(
            ordinary_packed_read_entry_request_from_parsed(&parsed),
            Some(OrdinaryPackedReadEntryRequest {
                object_param_slot: 1,
                indexed_read_count: 1,
            })
        );
    }

    #[test]
    fn refuses_indexed_write_shape() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(1)),
            (3, ParsedOp::LoadLocal(0)),
            (6, ParsedOp::PushI32(1)),
            (11, ParsedOp::SetIndexOnObject),
            (12, ParsedOp::ReturnUndef),
        ];
        assert_eq!(
            ordinary_packed_read_entry_request_from_parsed(&parsed),
            None
        );
    }

    #[test]
    fn refuses_reset_even_when_indexed_read_would_otherwise_be_admitted() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(1)),
            (3, ParsedOp::LoadLocal(0)),
            (6, ParsedOp::GetIndexOnObject),
            (7, ParsedOp::ResetLocalCellNop),
            (10, ParsedOp::Return),
        ];
        let reason = ordinary_packed_read_entry_request_diagnosed(&parsed).unwrap_err();
        assert!(reason.contains("pc=7 op=ResetLocalCellNop"));
    }

    #[test]
    fn admits_read_store_discard_stack_normalization() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(1)),
            (3, ParsedOp::LoadLocal(0)),
            (6, ParsedOp::GetIndexOnObject),
            (7, ParsedOp::Dup),
            (8, ParsedOp::StoreLocal(2)),
            (11, ParsedOp::Pop),
            (12, ParsedOp::LoadLocal(2)),
            (15, ParsedOp::Return),
        ];
        assert_eq!(
            ordinary_packed_read_entry_request_from_parsed(&parsed),
            Some(OrdinaryPackedReadEntryRequest {
                object_param_slot: 1,
                indexed_read_count: 1,
            })
        );
    }

    #[test]
    fn publishes_safe_i64_loop_local_for_packed_read_backedge() {
        let parsed = vec![
            (0, ParsedOp::PushI32(0)),
            (3, ParsedOp::StoreLocal(2)),
            (6, ParsedOp::LoadLocal(2)),
            (9, ParsedOp::LoadLocal(1)),
            (12, ParsedOp::IcPropertyGet(0)),
            (15, ParsedOp::Lt),
            (16, ParsedOp::JumpIfFalse(38)),
            (19, ParsedOp::LoadLocal(1)),
            (22, ParsedOp::LoadLocal(2)),
            (25, ParsedOp::GetIndexOnObject),
            (26, ParsedOp::Pop),
            (27, ParsedOp::LoadLocal(2)),
            (30, ParsedOp::PushI32(2)),
            (33, ParsedOp::Add),
            (34, ParsedOp::StoreLocal(2)),
            (37, ParsedOp::Jump(6)),
            (38, ParsedOp::ReturnUndef),
        ];

        assert_eq!(
            ordinary_packed_loop_domain_request_from_parsed(&parsed),
            Some(OrdinaryPackedLoopDomainRequest {
                packed_read: OrdinaryPackedReadEntryRequest {
                    object_param_slot: 1,
                    indexed_read_count: 1,
                },
                safe_i64_local_slots: vec![2],
            })
        );
    }

    #[test]
    fn publishes_positive_step_range_candidate_for_packed_length_shape() {
        let parsed = vec![
            (0, ParsedOp::PushI32(0)),
            (3, ParsedOp::InitLocal(2)),
            (6, ParsedOp::LoadLocal(2)),
            (9, ParsedOp::LoadLocal(1)),
            (12, ParsedOp::IcPropertyGet(0)),
            (15, ParsedOp::Lt),
            (16, ParsedOp::JumpIfFalse(38)),
            (19, ParsedOp::LoadLocal(1)),
            (22, ParsedOp::LoadLocal(2)),
            (25, ParsedOp::GetIndexOnObject),
            (26, ParsedOp::Pop),
            (27, ParsedOp::LoadLocal(2)),
            (30, ParsedOp::PushI32(2)),
            (33, ParsedOp::Add),
            (34, ParsedOp::Dup),
            (35, ParsedOp::StoreLocal(2)),
            (37, ParsedOp::Jump(6)),
            (38, ParsedOp::ReturnUndef),
        ];

        assert_eq!(
            ordinary_packed_positive_step_range_request_from_parsed(&parsed),
            Some(OrdinaryPackedPositiveStepRangeRequest {
                packed_read: OrdinaryPackedReadEntryRequest {
                    object_param_slot: 1,
                    indexed_read_count: 1,
                },
                induction_slot: 2,
                bound_receiver_slot: 1,
                bound_read_pc: 12,
                step: 2,
            })
        );
    }

    #[test]
    fn refuses_positive_step_range_candidate_with_second_induction_write() {
        let parsed = vec![
            (0, ParsedOp::PushI32(0)),
            (3, ParsedOp::InitLocal(2)),
            (6, ParsedOp::LoadLocal(2)),
            (9, ParsedOp::LoadLocal(1)),
            (12, ParsedOp::IcPropertyGet(0)),
            (15, ParsedOp::Lt),
            (16, ParsedOp::JumpIfFalse(43)),
            (19, ParsedOp::PushI32(1)),
            (22, ParsedOp::StoreLocal(2)),
            (25, ParsedOp::LoadLocal(1)),
            (28, ParsedOp::LoadLocal(2)),
            (31, ParsedOp::GetIndexOnObject),
            (32, ParsedOp::Pop),
            (33, ParsedOp::LoadLocal(2)),
            (36, ParsedOp::PushI32(2)),
            (39, ParsedOp::Add),
            (40, ParsedOp::Dup),
            (41, ParsedOp::StoreLocal(2)),
            (42, ParsedOp::Jump(6)),
            (43, ParsedOp::ReturnUndef),
        ];

        assert_eq!(
            ordinary_packed_positive_step_range_request_from_parsed(&parsed),
            None
        );
    }

    #[test]
    fn refuses_positive_step_range_candidate_without_zero_initializer() {
        let parsed = vec![
            (0, ParsedOp::PushI32(1)),
            (3, ParsedOp::InitLocal(2)),
            (6, ParsedOp::LoadLocal(2)),
            (9, ParsedOp::LoadLocal(1)),
            (12, ParsedOp::IcPropertyGet(0)),
            (15, ParsedOp::Lt),
            (16, ParsedOp::JumpIfFalse(38)),
            (19, ParsedOp::LoadLocal(1)),
            (22, ParsedOp::LoadLocal(2)),
            (25, ParsedOp::GetIndexOnObject),
            (26, ParsedOp::Pop),
            (27, ParsedOp::LoadLocal(2)),
            (30, ParsedOp::PushI32(2)),
            (33, ParsedOp::Add),
            (34, ParsedOp::Dup),
            (35, ParsedOp::StoreLocal(2)),
            (37, ParsedOp::Jump(6)),
            (38, ParsedOp::ReturnUndef),
        ];

        assert_eq!(
            ordinary_packed_positive_step_range_request_from_parsed(&parsed),
            None
        );
    }

    #[test]
    fn refuses_packed_read_without_integer_loop_local() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(1)),
            (3, ParsedOp::LoadLocal(0)),
            (6, ParsedOp::GetIndexOnObject),
            (7, ParsedOp::Return),
        ];

        assert_eq!(
            ordinary_packed_loop_domain_request_from_parsed(&parsed),
            None
        );
    }
}
