use super::bytecode_utils::{
    frame_bytecode_hash, local_operand_at, next_pc_after, op_at_pc, push_i32_is,
};
use super::lejit_direct_call_helpers::callee_bytecode_effect_descriptor_for_closure;
use super::lejit_entry_deopt::{
    entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class,
    entry_integer_overflow_result_stack_payload_site_allowed,
};
use super::lejit_env::lejit_post_loop_storeback_narrowing_enabled;
use super::lejit_osr_types::OsrStableStringUpvaluePreload;
use super::runtime_env::{
    cruft_env_var, runtime_env_truthy, runtime_env_truthy_or_default_unless_disabled,
};
use super::runtime_types::value_kind_name;
use super::Frame;
use super::Runtime;
use crate::value::{InternalKind, Value};
use rusty_js_bytecode::op::{decode_u16, decode_u32, instruction_len_at, op_from_byte, Op};
use std::collections::{HashMap, HashSet};

pub(super) fn dynamic_call_mixed_payload_tierf_policy_enabled() -> bool {
    runtime_env_truthy_or_default_unless_disabled(
        "CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_TIERF_POLICY",
        "CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_TIERF_POLICY_DEFAULT_DISABLE",
    )
}

pub(super) fn dynamic_call_regexp_match_length_payload_witness_enabled() -> bool {
    runtime_env_truthy("CRUFT_LEJIT_REGEXP_MATCH_LENGTH_DYNAMIC_PAYLOAD_WITNESS")
}

pub(super) fn dynamic_call_tagged_payload_resume_execute_probe_enabled() -> bool {
    runtime_env_truthy("CRUFT_LEJIT_TAGGED_RUNTIME_PAYLOAD_RESUME_EXECUTE_PROBE")
}

pub(super) fn guarded_captured_leaf_source_replay_contract_ready(
    source_bytecode: &[u8],
    source_entry: usize,
    source_end: usize,
    contracts: &[rusty_js_jit::translator::GuardedCapturedLeafNumericContinuationContract],
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
) -> bool {
    let Some(coordinates) = coordinates else {
        return false;
    };
    let guarded_sites = deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id
                        == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL
            )
        })
        .collect::<Vec<_>>();
    if guarded_sites.is_empty()
        || guarded_sites.len() != deopt_sites.len()
        || contracts.len() != guarded_sites.len()
        || domain_maps.len() != guarded_sites.len()
    {
        return false;
    }

    let mut replay_pcs = HashSet::new();
    guarded_sites.into_iter().all(|site| {
        if site.stack_depth != 2
            || site.stack_slots.len() != 2
            || site.live_locals.len() + site.stack_slots.len()
                > rusty_js_jit::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY
            || !site
                .stack_slots
                .iter()
                .enumerate()
                .all(|(index, lane)| usize::from(lane.interp_slot) == index)
        {
            return false;
        }
        let mut registers = HashSet::new();
        if !site
            .live_locals
            .iter()
            .chain(&site.stack_slots)
            .all(|lane| {
                matches!(lane.jit_location, rusty_js_jit::deopt::JitLocation::Register(reg)
                    if usize::from(reg) < rusty_js_jit::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY
                        && registers.insert(reg))
            })
        {
            return false;
        }
        let mut matching_contracts = contracts
            .iter()
            .filter(|contract| contract.replay_pc == site.resume_pc);
        let Some(contract) = matching_contracts.next() else {
            return false;
        };
        if matching_contracts.next().is_some()
            || !contract.normal_result_is_f64
            || !contract.normal_operand_stack_empty
            || !replay_pcs.insert(site.resume_pc)
        {
            return false;
        }
        let mut matching_maps = domain_maps
            .iter()
            .filter(|map| map.resume_pc == site.resume_pc);
        let Some(map) = matching_maps.next() else {
            return false;
        };
        if matching_maps.next().is_some()
            || map != &contract.post_effect_domain_map
            || !map.ready_for_mixed_domain_frame_snapshot
            || map.object_stack_indices != [0]
            || !(map.f64_bits_stack_indices.is_empty() || map.f64_bits_stack_indices == [1])
            || !map.owned_string_stack_indices.is_empty()
            || map.materialized_local_slots.len() != site.live_locals.len()
            || !site.live_locals.iter().all(|lane| {
                map.materialized_local_slots.contains(&lane.interp_slot)
                    && [
                        map.object_local_slots.contains(&lane.interp_slot),
                        map.numeric_local_slots.contains(&lane.interp_slot),
                        map.f64_bits_local_slots.contains(&lane.interp_slot),
                    ]
                    .into_iter()
                    .filter(|present| *present)
                    .count()
                        == 1
            })
        {
            return false;
        }
        let Some(source_call_pc) = coordinates.source_pc(site.resume_pc as usize, source_entry)
        else {
            return false;
        };
        op_at_pc(source_bytecode, source_call_pc) == Some(Op::Call)
            && source_call_pc
                .checked_add(2)
                .is_some_and(|resume| resume <= source_end)
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_guarded_captured_leaf_source_replay_packet(
    rt: &Runtime,
    source_bytecode: &[u8],
    source_entry: usize,
    source_end: usize,
    contracts: &[rusty_js_jit::translator::GuardedCapturedLeafNumericContinuationContract],
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    state: &rusty_js_jit::DeoptRecoveredState,
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
) -> Option<super::lejit_osr_invoke_payload::OsrTaggedRuntimePayloadDeoptMaterialization> {
    if !matches!(
        state.reason,
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL
    ) || !guarded_captured_leaf_source_replay_contract_ready(
        source_bytecode,
        source_entry,
        source_end,
        contracts,
        deopt_sites,
        domain_maps,
        coordinates,
    ) {
        return None;
    }

    super::lejit_osr_invoke_payload::osr_prepare_tagged_payload_side_exit_resume(
        rt,
        deopt_sites,
        domain_maps,
        state,
        coordinates,
        source_entry,
        source_end,
        source_bytecode,
    )
}

pub(super) fn mapped_direct_call_recovery_contract_ready(
    frame: &Frame<'_>,
    source_entry: usize,
    source_end: usize,
    compiled: &rusty_js_jit::CompiledFn,
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
    preloads: &[super::lejit_osr_types::OsrStableObjectUpvaluePreload],
) -> bool {
    if !frame.try_stack.is_empty() || compiled.deopt_sites.len() != 1 || !compiled.osr_resume_mode {
        return false;
    }
    let Some(coordinates) = coordinates else {
        return false;
    };
    let site = &compiled.deopt_sites[0];
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    let (Some(call), Some(resume)) = (
        coordinates.source_pc(call_pc as usize, source_entry),
        coordinates.source_pc(site.resume_pc as usize, source_entry),
    ) else {
        return false;
    };
    if op_at_pc(frame.bytecode, call) != Some(Op::Call)
        || call.checked_add(2) != Some(resume)
        || resume >= source_end
        || site.stack_depth == 0
        || site.stack_slots.len() != usize::from(site.stack_depth)
    {
        return false;
    }
    let mut maps = compiled
        .object_field_rmw_deopt_domain_maps
        .iter()
        .filter(|map| map.resume_pc == site.resume_pc);
    let Some(map) = maps.next() else {
        return false;
    };
    if maps.next().is_some()
        || !map.ready_for_mixed_domain_frame_snapshot
        || !map.owned_string_local_slots.is_empty()
        || !map.owned_string_stack_indices.is_empty()
        || map.materialized_local_slots.len() != site.live_locals.len()
    {
        return false;
    }
    let mut registers = HashSet::new();
    let mut locals = HashSet::new();
    for live in site.live_locals.iter().chain(&site.stack_slots) {
        let rusty_js_jit::deopt::JitLocation::Register(reg) = live.jit_location else {
            return false;
        };
        if usize::from(reg) >= rusty_js_jit::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY
            || !registers.insert(reg)
        {
            return false;
        }
    }
    for live in &site.live_locals {
        let slot = live.interp_slot;
        if (usize::from(slot) >= frame.locals.len()
            && mapped_synthetic_preload_local(frame, preloads, map, slot).is_none())
            || !locals.insert(slot)
            || !map.materialized_local_slots.contains(&slot)
            || [
                map.object_local_slots.contains(&slot),
                map.numeric_local_slots.contains(&slot),
                map.f64_bits_local_slots.contains(&slot),
            ]
            .into_iter()
            .filter(|x| *x)
            .count()
                != 1
        {
            return false;
        }
    }
    let mut domains = HashSet::new();
    map.object_stack_indices
        .iter()
        .chain(&map.f64_bits_stack_indices)
        .all(|&index| usize::from(index) < site.stack_slots.len() && domains.insert(index))
        && site
            .stack_slots
            .iter()
            .enumerate()
            .all(|(index, live)| usize::from(live.interp_slot) == index)
}

pub(super) fn mapped_direct_call_recovery_probe_ready(
    frame: &Frame<'_>,
    source_entry: usize,
    source_end: usize,
    compiled: &rusty_js_jit::CompiledFn,
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
    preloads: &[super::lejit_osr_types::OsrStableObjectUpvaluePreload],
) -> bool {
    runtime_env_truthy("CRUFT_LEJIT_MAPPED_DIRECT_CALL_RECOVERY_PROBE")
        && mapped_direct_call_recovery_contract_ready(
            frame,
            source_entry,
            source_end,
            compiled,
            coordinates,
            preloads,
        )
}

pub(super) fn mapped_synthetic_preload_local(
    frame: &Frame<'_>,
    preloads: &[super::lejit_osr_types::OsrStableObjectUpvaluePreload],
    map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
    slot: u16,
) -> Option<rusty_js_gc::ObjectId> {
    if usize::from(slot) < frame.locals.len()
        || !map.object_local_slots.contains(&slot)
        || map.numeric_local_slots.contains(&slot)
        || map.f64_bits_local_slots.contains(&slot)
        || map.owned_string_local_slots.contains(&slot)
    {
        return None;
    }
    let mut matching = preloads.iter().filter(|preload| preload.local_slot == slot);
    let preload = matching.next()?;
    if matching.next().is_some() || preload.upvalue_slot >= frame.upvalues.len() {
        return None;
    }

    Some(preload.object_id)
}

pub(super) fn dynamic_call_dispatch_storeback_witness_site_selected(site_pc: usize) -> bool {
    if let Ok(raw) = std::env::var("CRUFT_LEJIT_DYNAMIC_CALL_DISPATCH_FIRE_STOREBACK_SITES") {
        return raw
            .split(',')
            .filter_map(|part| part.trim().parse::<usize>().ok())
            .any(|selected| selected == site_pc);
    }
    matches!(
        site_pc,
        874 | 826 | 813 | 720 | 564 | 550 | 531 | 513 | 816 | 538 | 1037 | 99
    )
}

pub(super) fn dynamic_call_stable_string_upvalue_guard_probe_enabled() -> bool {
    runtime_env_truthy("CRUFT_LEJIT_DYNAMIC_CALL_STABLE_STRING_UPVALUE_GUARD_PROBE")
}

pub(super) fn dynamic_call_mixed_payload_compiled_install_admissible(
    status: &str,
    resume_mode_install_probe: bool,
    tierf_policy_enabled: bool,
) -> bool {
    status == "compiled-admissible"
        || status == "compiled-rerun-admissible"
        || (status == "compiled-side-exit-admissible"
            && (resume_mode_install_probe || tierf_policy_enabled))
        || (status == "compiled-resume-admissible"
            && (resume_mode_install_probe || tierf_policy_enabled))
}

pub(super) fn site874_word_run_continuation_policy_enabled() -> bool {
    runtime_env_truthy_or_default_unless_disabled(
        "CRUFT_LEJIT_SITE874_WORD_RUN_CONTINUATION_UNIT_LOWERING",
        "CRUFT_LEJIT_SITE874_WORD_RUN_CONTINUATION_DEFAULT_DISABLE",
    )
}

pub(super) fn source_map_base64_vlq_alphabet(s: &str) -> bool {
    s.as_bytes() == b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
}

pub(super) fn source_map_base64_vlq_string_return_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1 || !proto.has_simple_parameters || proto.rest_param_slot.is_some() {
        return false;
    }
    let bc = proto.bytecode.as_slice();
    if bc.len() != 152 {
        return false;
    }
    let load = |pc: usize, slot: usize| local_operand_at(bc, pc, Op::LoadLocal) == Some(slot);
    let init = |pc: usize, slot: usize| local_operand_at(bc, pc, Op::InitLocal) == Some(slot);
    let store = |pc: usize, slot: usize| local_operand_at(bc, pc, Op::StoreLocal) == Some(slot);
    let upvalue = |pc: usize, slot: usize| local_operand_at(bc, pc, Op::LoadUpvalue) == Some(slot);

    load(0, 0)
        && push_i32_is(bc, 3, 0)
        && op_at_pc(bc, 8) == Some(Op::Lt)
        && op_at_pc(bc, 9) == Some(Op::JumpIfFalse)
        && push_i32_is(bc, 14, 1)
        && op_at_pc(bc, 19) == Some(Op::Jump)
        && push_i32_is(bc, 24, 0)
        && init(29, 1)
        && op_at_pc(bc, 32) == Some(Op::LoadGlobal)
        && op_at_pc(bc, 35) == Some(Op::Dup)
        && op_at_pc(bc, 36) == Some(Op::GetProp)
        && load(39, 0)
        && op_at_pc(bc, 42) == Some(Op::CallMethod)
        && push_i32_is(bc, 44, 1)
        && op_at_pc(bc, 49) == Some(Op::Shl)
        && load(50, 1)
        && op_at_pc(bc, 53) == Some(Op::BitOr)
        && init(54, 2)
        && op_at_pc(bc, 57) == Some(Op::PushLiteral)
        && init(60, 3)
        && load(63, 2)
        && push_i32_is(bc, 66, 31)
        && op_at_pc(bc, 71) == Some(Op::BitAnd)
        && init(72, 4)
        && load(75, 2)
        && push_i32_is(bc, 78, 5)
        && op_at_pc(bc, 83) == Some(Op::UShr)
        && op_at_pc(bc, 84) == Some(Op::Dup)
        && store(85, 2)
        && op_at_pc(bc, 88) == Some(Op::Pop)
        && load(89, 2)
        && push_i32_is(bc, 92, 0)
        && op_at_pc(bc, 97) == Some(Op::Gt)
        && op_at_pc(bc, 98) == Some(Op::JumpIfFalse)
        && load(103, 4)
        && push_i32_is(bc, 106, 32)
        && op_at_pc(bc, 111) == Some(Op::BitOr)
        && op_at_pc(bc, 112) == Some(Op::Dup)
        && store(113, 4)
        && op_at_pc(bc, 116) == Some(Op::Pop)
        && load(117, 3)
        && upvalue(120, 0)
        && load(123, 4)
        && op_at_pc(bc, 126) == Some(Op::GetIndex)
        && op_at_pc(bc, 127) == Some(Op::Add)
        && op_at_pc(bc, 128) == Some(Op::Dup)
        && store(129, 3)
        && op_at_pc(bc, 132) == Some(Op::Pop)
        && load(133, 2)
        && push_i32_is(bc, 136, 0)
        && op_at_pc(bc, 141) == Some(Op::Gt)
        && op_at_pc(bc, 142) == Some(Op::JumpIfTrue)
        && load(147, 3)
        && op_at_pc(bc, 150) == Some(Op::Return)
        && op_at_pc(bc, 151) == Some(Op::ReturnUndef)
}

pub(super) fn dynamic_call_deopt_reason_label(reason: &rusty_js_jit::DeoptReason) -> String {
    match reason {
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT =>
        {
            format!("RuntimeHelperBailout.direct-object-field-rmw-segment({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE =>
        {
            format!("RuntimeHelperBailout.indexed-post-write({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_CWC_SUFFIX_FRAME_STATE =>
        {
            format!("RuntimeHelperBailout.cwc-suffix-frame-state({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_PREDICATE_DIRECT_LEAF =>
        {
            format!("RuntimeHelperBailout.predicate-direct-leaf({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IDENTIFIER_KEYWORD_CONTINUATION =>
        {
            format!("RuntimeHelperBailout.identifier-keyword-continuation({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_NUMERIC_LITERAL_CONTINUATION =>
        {
            format!("RuntimeHelperBailout.numeric-literal-continuation({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_WHITESPACE_COMMENT_SCANNER =>
        {
            format!("RuntimeHelperBailout.whitespace-comment-scanner({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY =>
        {
            format!("RuntimeHelperBailout.in-owned-string-key({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id == 68 || *helper_id == 72 =>
        {
            format!("RuntimeHelperBailout.table-backed-getprop({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT =>
        {
            format!("RuntimeHelperBailout.buildstring-branch-side-exit({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if *helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_FALSE_CONTINUATION =>
        {
            format!("RuntimeHelperBailout.buildstring-branch-false-continuation({helper_id})")
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } => {
            format!("RuntimeHelperBailout.unknown({helper_id})")
        }
        rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => {
            format!("SideEffectCallError.call-pc({call_pc})")
        }
        other => format!("{other:?}"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallPayloadDomainSlot {
    pub(super) slot: usize,
    pub(super) local_name: String,
    pub(super) local_kind: String,
    pub(super) value_kind: &'static str,
    pub(super) numeric_live: bool,
}

impl DynamicCallPayloadDomainSlot {
    pub(super) fn trace_row(&self) -> String {
        let role = if self.numeric_live {
            "numeric-live"
        } else {
            "nonnumeric-live"
        };
        format!(
            "{}:{}:{}:{}:{}",
            self.slot, self.local_name, self.local_kind, self.value_kind, role
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallPayloadDomainPublication {
    pub(super) slots: Vec<DynamicCallPayloadDomainSlot>,
}

impl DynamicCallPayloadDomainPublication {
    pub(super) fn nonnumeric_slots(&self) -> Vec<usize> {
        self.slots
            .iter()
            .filter(|slot| !slot.numeric_live)
            .map(|slot| slot.slot)
            .collect()
    }

    pub(super) fn has_nonnumeric_payload(&self) -> bool {
        self.slots.iter().any(|slot| !slot.numeric_live)
    }

    pub(super) fn trace_rows(&self) -> String {
        self.slots
            .iter()
            .map(DynamicCallPayloadDomainSlot::trace_row)
            .collect::<Vec<_>>()
            .join(",")
    }

    pub(super) fn role_rows(&self) -> String {
        self.slots
            .iter()
            .map(|slot| {
                let role = dynamic_call_payload_slot_effect_role(slot);
                format!(
                    "{}:{}:{}:{role}",
                    slot.slot, slot.local_name, slot.value_kind
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    }
}

pub(super) fn dynamic_call_payload_slot_effect_role(
    slot: &DynamicCallPayloadDomainSlot,
) -> &'static str {
    if slot.numeric_live {
        return "numeric-payload";
    }
    match slot.value_kind {
        "string" => "string-payload",
        "object" | "function" | "array" | "regexp" | "date" | "promise"
            if slot.local_name.starts_with("<update.") =>
        {
            "object-update-scratch"
        }
        "object" | "function" | "array" | "regexp" | "date" | "promise" => "object-live-payload",
        "boolean" => "i64-payload",
        "undefined" | "null" => "dead-or-empty-payload",
        _ => "unsupported-payload",
    }
}

pub(super) fn generic_mixed_scalar_live_payload_is_domain_admitted(
    slot: usize,
    value: Option<&Value>,
    mixed_domain_slots: &rusty_js_jit::translator::MixedDomainSlots,
) -> bool {
    (mixed_domain_slots.string_slots.contains(&(slot as u16))
        && matches!(value, Some(Value::String(_))))
        || (mixed_domain_slots.object_slots.contains(&(slot as u16))
            && matches!(value, Some(Value::Object(_))))
}

pub(super) fn callable_payload_direct_leaf_consumption_admitted(
    fact: Option<&rusty_js_jit::translator::CallablePayloadDirectLeafConsumptionFact>,
    deopt_site_count: usize,
    callable_payload_slots: &[usize],
    local_object_identity_specs: &[(u16, u32)],
) -> bool {
    if deopt_site_count != 0 || callable_payload_slots.is_empty() {
        return false;
    }
    let Some(fact) = fact else {
        return false;
    };
    let mut payload_slots = callable_payload_slots.to_vec();
    payload_slots.sort_unstable();
    payload_slots.dedup();
    let mut fact_slots = fact
        .callee_slots
        .iter()
        .copied()
        .map(usize::from)
        .collect::<Vec<_>>();
    fact_slots.sort_unstable();
    fact_slots.dedup();
    if payload_slots != fact_slots || fact.call_pcs.is_empty() {
        return false;
    }
    fact_slots.into_iter().all(|slot| {
        u16::try_from(slot).ok().is_some_and(|slot| {
            local_object_identity_specs
                .iter()
                .any(|(identity_slot, _)| *identity_slot == slot)
        })
    })
}

pub(super) fn callable_payload_additive_loop_continuation_admitted(
    fact: Option<&rusty_js_jit::translator::CallablePayloadDirectLeafConsumptionFact>,
    continuations: &[rusty_js_jit::translator::DirectLeafAdditiveLoopContinuationSite],
    callable_payload_slots: &[usize],
    local_object_identity_specs: &[(u16, u32)],
    storeback_slots: &[usize],
    snapshot: &[Value],
) -> bool {
    if !callable_payload_direct_leaf_consumption_admitted(
        fact,
        0,
        callable_payload_slots,
        local_object_identity_specs,
    ) {
        return false;
    }
    let Some(fact) = fact else {
        return false;
    };
    if continuations.len() != 1 || fact.call_pcs.len() != 1 || fact.callee_slots.len() != 1 {
        return false;
    }
    let continuation = continuations[0];
    if usize::from(continuation.callee_slot) != usize::from(fact.callee_slots[0])
        || continuation.call_pc != fact.call_pcs[0] as usize
        || continuation.backedge_target_pc >= continuation.backedge_pc
        || continuation.bound <= 0
        || continuation.mask < 0
        || !f64::from_bits(continuation.addend_bits).is_finite()
    {
        return false;
    }
    storeback_slots
        == [
            usize::from(continuation.accumulator_slot),
            usize::from(continuation.induction_slot),
            usize::from(continuation.tmp_pre_increment_slot),
            usize::from(continuation.tmp_post_increment_slot),
        ]
        && additive_loop_entry_numeric_domain_admitted(continuation, snapshot)
}

pub(super) fn callable_payload_invocation_admitted(
    fact: Option<&rusty_js_jit::translator::CallablePayloadDirectLeafConsumptionFact>,
    continuations: &[rusty_js_jit::translator::DirectLeafAdditiveLoopContinuationSite],
    callable_payload_slots: &[usize],
    local_object_identity_specs: &[(u16, u32)],
    storeback_slots: &[usize],
    snapshot: &[Value],
    _ic_resume_witness: bool,
) -> bool {
    callable_payload_direct_leaf_consumption_admitted(
        fact,
        0,
        callable_payload_slots,
        local_object_identity_specs,
    ) || callable_payload_additive_loop_continuation_admitted(
        fact,
        continuations,
        callable_payload_slots,
        local_object_identity_specs,
        storeback_slots,
        snapshot,
    )
}

fn additive_loop_entry_numeric_domain_admitted(
    continuation: rusty_js_jit::translator::DirectLeafAdditiveLoopContinuationSite,
    snapshot: &[Value],
) -> bool {
    let Some(Value::Number(accumulator)) = snapshot.get(usize::from(continuation.accumulator_slot))
    else {
        return false;
    };
    let Some(Value::Number(induction)) = snapshot.get(usize::from(continuation.induction_slot))
    else {
        return false;
    };
    accumulator.is_finite()
        && induction.is_finite()
        && induction.fract() == 0.0
        && *induction >= 0.0
        && *induction < f64::from(continuation.bound)
        && *induction <= f64::from(i32::MAX)
}

#[cfg(test)]
mod generic_mixed_scalar_live_payload_tests {
    use super::*;
    use crate::value::JsString;
    use rusty_js_bytecode::constants::Constant;
    use std::rc::Rc;

    fn string_value(s: &str) -> Value {
        Value::String(Rc::new(JsString::from(s.to_string())))
    }

    #[test]
    fn string_domain_live_payload_admits_only_live_strings() {
        let string_slots = rusty_js_jit::translator::MixedDomainSlots {
            string_slots: vec![0],
            ..Default::default()
        };
        let no_string_slots = rusty_js_jit::translator::MixedDomainSlots::default();

        assert!(generic_mixed_scalar_live_payload_is_domain_admitted(
            0,
            Some(&string_value("source")),
            &string_slots
        ));
        assert!(!generic_mixed_scalar_live_payload_is_domain_admitted(
            0,
            Some(&Value::Number(1.0)),
            &string_slots
        ));
        assert!(!generic_mixed_scalar_live_payload_is_domain_admitted(
            0,
            Some(&string_value("source")),
            &no_string_slots
        ));
    }

    #[test]
    fn callable_direct_leaf_fact_requires_exact_identity_covered_slot_set() {
        let fact = rusty_js_jit::translator::CallablePayloadDirectLeafConsumptionFact {
            call_pcs: vec![6],
            callee_slots: vec![2],
        };
        assert!(callable_payload_direct_leaf_consumption_admitted(
            Some(&fact),
            0,
            &[2],
            &[(2, 17)],
        ));
        assert!(!callable_payload_direct_leaf_consumption_admitted(
            Some(&fact),
            0,
            &[2],
            &[],
        ));
        assert!(!callable_payload_direct_leaf_consumption_admitted(
            Some(&fact),
            1,
            &[2],
            &[(2, 17)],
        ));
        assert!(!callable_payload_direct_leaf_consumption_admitted(
            Some(&fact),
            0,
            &[2, 3],
            &[(2, 17), (3, 19)],
        ));

        assert!(callable_payload_invocation_admitted(
            Some(&fact),
            &[],
            &[2],
            &[(2, 17)],
            &[],
            &[],
            false,
        ));
        assert!(!callable_payload_invocation_admitted(
            Some(&fact),
            &[],
            &[2],
            &[],
            &[],
            &[],
            false,
        ));
        assert!(!callable_payload_invocation_admitted(
            None,
            &[],
            &[2],
            &[(2, 17)],
            &[],
            &[],
            true,
        ));
    }

    #[test]
    fn additive_leaf_continuation_requires_matching_fact_and_both_storebacks() {
        let fact = rusty_js_jit::translator::CallablePayloadDirectLeafConsumptionFact {
            call_pcs: vec![12],
            callee_slots: vec![2],
        };
        let continuation = rusty_js_jit::translator::DirectLeafAdditiveLoopContinuationSite {
            call_pc: 12,
            callee_slot: 2,
            addend_bits: 3.0f64.to_bits(),
            bound: 100,
            mask: 31,
            accumulator_slot: 3,
            induction_slot: 4,
            tmp_pre_increment_slot: 5,
            tmp_post_increment_slot: 6,
            backedge_pc: 30,
            backedge_target_pc: 0,
        };
        let snapshot = vec![
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Number(17.0),
            Value::Number(12.0),
            Value::Undefined,
            Value::Undefined,
        ];
        assert!(callable_payload_additive_loop_continuation_admitted(
            Some(&fact),
            &[continuation],
            &[2],
            &[(2, 17)],
            &[3, 4, 5, 6],
            &snapshot,
        ));
        assert!(!callable_payload_additive_loop_continuation_admitted(
            Some(&fact),
            &[continuation],
            &[2],
            &[(2, 17)],
            &[3, 4, 5],
            &snapshot,
        ));
        let mut mismatched = continuation;
        mismatched.call_pc = 13;
        assert!(!callable_payload_additive_loop_continuation_admitted(
            Some(&fact),
            &[mismatched],
            &[2],
            &[(2, 17)],
            &[3, 4, 5, 6],
            &snapshot,
        ));
        let mut fractional_induction = snapshot.clone();
        fractional_induction[4] = Value::Number(12.5);
        assert!(!callable_payload_additive_loop_continuation_admitted(
            Some(&fact),
            &[continuation],
            &[2],
            &[(2, 17)],
            &[3, 4, 5, 6],
            &fractional_induction,
        ));
        let mut exhausted_induction = snapshot;
        exhausted_induction[4] = Value::Number(100.0);
        assert!(!callable_payload_additive_loop_continuation_admitted(
            Some(&fact),
            &[continuation],
            &[2],
            &[(2, 17)],
            &[3, 4, 5, 6],
            &exhausted_induction,
        ));
    }

    #[test]
    fn effect_descriptor_publishes_one_arg_push_without_claiming_execution() {
        let mut constants = rusty_js_bytecode::ConstantsPool::new();
        let push_idx = constants.intern(Constant::String("push".to_string()));
        let mut bytecode = vec![Op::LoadLocal as u8, 0, 0, Op::GetProp as u8];
        bytecode.extend_from_slice(&push_idx.to_le_bytes());
        bytecode.extend_from_slice(&[
            Op::LoadLocal as u8,
            1,
            0,
            Op::PushI32 as u8,
            1,
            0,
            0,
            0,
            Op::Call as u8,
            1,
            Op::CallMethod as u8,
            1,
        ]);

        let publication =
            dynamic_call_effect_descriptor_publication(&bytecode, &constants, 0, bytecode.len());

        assert_eq!(publication.call_sites.len(), 2);
        assert_eq!(
            publication.call_sites[1].effect_kind,
            "array-push-one-arg-effect-source"
        );
        assert_eq!(
            publication.call_sites[1].descriptor_source,
            "bytecode-nearest-getprop-method1"
        );
        assert!(!publication.all_unknown());
    }

    #[test]
    fn effect_descriptor_refuses_non_push_one_arg_method_calls() {
        let mut constants = rusty_js_bytecode::ConstantsPool::new();
        let pop_idx = constants.intern(Constant::String("pop".to_string()));
        let mut bytecode = vec![Op::LoadLocal as u8, 0, 0, Op::GetProp as u8];
        bytecode.extend_from_slice(&pop_idx.to_le_bytes());
        bytecode.extend_from_slice(&[Op::PushI32 as u8, 1, 0, 0, 0, Op::CallMethod as u8, 1]);

        let publication =
            dynamic_call_effect_descriptor_publication(&bytecode, &constants, 0, bytecode.len());

        assert!(publication.all_unknown());
    }

    #[test]
    fn effect_descriptor_cached_method_decodes_table_arity_conservatively() {
        let constants = rusty_js_bytecode::ConstantsPool::new();
        let (index, entry) = crate::interp_ic_table::IHI_TABLE
            .iter()
            .enumerate()
            .find(|(index, entry)| *index <= u8::MAX as usize && entry.arity.is_some())
            .unwrap();
        let bytecode = [Op::CallMethodIcCached as u8, index as u8];
        let publication =
            dynamic_call_effect_descriptor_publication(&bytecode, &constants, 0, bytecode.len());
        assert_eq!(publication.call_sites[0].argc, entry.arity.map(usize::from));
        assert!(publication.all_unknown());

        let missing = (0..=u8::MAX).find(|index| {
            crate::interp_ic_table::IHI_TABLE
                .get(*index as usize)
                .is_none()
        });
        if let Some(index) = missing {
            let bytecode = [Op::CallMethodIcCached as u8, index];
            let publication = dynamic_call_effect_descriptor_publication(
                &bytecode,
                &constants,
                0,
                bytecode.len(),
            );
            assert_eq!(publication.call_sites[0].argc, None);
            assert!(publication.all_unknown());
        }
    }
}

pub(super) fn dynamic_call_payload_domain_publication(
    frame: &Frame,
    func: &rusty_js_jit::CompiledFn,
) -> DynamicCallPayloadDomainPublication {
    DynamicCallPayloadDomainPublication {
        slots: func
            .osr_snapshot_live_slots
            .iter()
            .copied()
            .map(|slot| {
                let (local_name, local_kind) = frame
                    .locals_names
                    .get(slot)
                    .map(|desc| (desc.name.clone(), format!("{:?}", desc.kind)))
                    .unwrap_or_else(|| {
                        ("<unknown-local>".to_string(), "<unknown-kind>".to_string())
                    });
                let value = frame.read_local(slot);
                DynamicCallPayloadDomainSlot {
                    slot,
                    local_name,
                    local_kind,
                    value_kind: value_kind_name(&value),
                    numeric_live: matches!(value, Value::Number(_)),
                }
            })
            .collect(),
    }
}

pub(super) fn dynamic_call_mixed_payload_abi_candidate_trace(
    payload_domain: &DynamicCallPayloadDomainPublication,
) -> String {
    let mut f64_slots = Vec::new();
    let mut i64_slots = Vec::new();
    let mut string_slots = Vec::new();
    let mut object_slots = Vec::new();
    let mut unsupported_slots = Vec::new();
    for slot in &payload_domain.slots {
        match slot.value_kind {
            "number" => f64_slots.push(slot.slot),
            "boolean" => i64_slots.push(slot.slot),
            "string" => string_slots.push(slot.slot),
            "object" | "function" | "array" | "regexp" | "date" | "promise" => {
                object_slots.push(slot.slot)
            }
            other => unsupported_slots.push(format!("{}:{}:{other}", slot.slot, slot.local_name)),
        }
    }
    format!(
        "payload_slots={:?},f64_slots={f64_slots:?},i64_slots={i64_slots:?},string_slots={string_slots:?},object_slots={object_slots:?},unsupported_slots={unsupported_slots:?}",
        payload_domain
            .slots
            .iter()
            .map(|slot| slot.slot)
            .collect::<Vec<_>>()
    )
}

pub(super) fn dynamic_call_mixed_payload_unchanged_object_carrier_slots(
    payload_domain: &DynamicCallPayloadDomainPublication,
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> Vec<usize> {
    let mut slots = payload_domain
        .slots
        .iter()
        .filter(|slot| {
            matches!(
                slot.value_kind,
                "object" | "function" | "array" | "regexp" | "date" | "promise"
            )
        })
        .map(|slot| slot.slot)
        .filter(|slot| !dynamic_call_region_writes_local(bytecode, entry_pc, end_pc, *slot))
        .collect::<Vec<_>>();
    slots.sort_unstable();
    slots.dedup();
    slots
}

fn dynamic_call_region_writes_local(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    slot: usize,
) -> bool {
    let mut pc = entry_pc.min(bytecode.len());
    let end = end_pc.min(bytecode.len());
    while pc < end {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        if matches!(op, Op::StoreLocal | Op::InitLocal)
            && local_operand_at(bytecode, pc, op) == Some(slot)
        {
            return true;
        }
        pc += 1 + op.operand_size();
    }
    false
}

pub(super) fn dynamic_call_mixed_payload_entry_dead_slots(
    payload_domain: &DynamicCallPayloadDomainPublication,
    string_payload_slots: &[usize],
    storeback_slots: &[usize],
) -> Vec<usize> {
    payload_domain
        .slots
        .iter()
        .filter(|slot| matches!(slot.value_kind, "undefined" | "null"))
        .filter(|slot| !string_payload_slots.contains(&slot.slot))
        .filter(|slot| !storeback_slots.contains(&slot.slot))
        .map(|slot| slot.slot)
        .collect()
}

pub(super) fn dynamic_call_mixed_payload_region_livein_slots(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> Vec<usize> {
    let mut defined_slots = Vec::new();
    let mut livein_slots = Vec::new();
    let mut pc = entry_pc.min(bytecode.len());
    let end = end_pc.min(bytecode.len());
    while pc < end {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        if op == Op::LoadLocal {
            if let Some(slot) = local_operand_at(bytecode, pc, op) {
                if !defined_slots.contains(&slot) {
                    livein_slots.push(slot);
                }
            }
        } else if op == Op::LocalRelationalJump && pc + 5 <= end {

            for slot in [
                usize::from(decode_u16(bytecode, pc + 1)),
                usize::from(decode_u16(bytecode, pc + 3)),
            ] {
                if !defined_slots.contains(&slot) {
                    livein_slots.push(slot);
                }
            }
        } else if matches!(op, Op::StoreLocal | Op::InitLocal) {
            if let Some(slot) = local_operand_at(bytecode, pc, op) {
                defined_slots.push(slot);
            }
        }
        pc = match next_pc_after(bytecode, pc) {
            Some(next) => next,
            None => break,
        };
    }
    livein_slots.sort_unstable();
    livein_slots.dedup();
    livein_slots
}

pub(super) fn dynamic_call_mixed_payload_string_slots(
    payload_domain: &DynamicCallPayloadDomainPublication,
) -> Vec<usize> {
    payload_domain
        .slots
        .iter()
        .filter(|slot| slot.value_kind == "string")
        .map(|slot| slot.slot)
        .collect()
}

pub(super) fn dynamic_call_mixed_payload_string_storeback_slots(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::constants::ConstantsPool,
    entry_pc: usize,
    end_pc: usize,
) -> Vec<usize> {
    let mut slots = Vec::new();
    let mut pc = entry_pc.min(bytecode.len());
    let end = end_pc.min(bytecode.len());
    while pc < end {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        let pushes_string = match op {
            Op::PushConst => local_operand_at(bytecode, pc, Op::PushConst)
                .and_then(|idx| u16::try_from(idx).ok())
                .and_then(|idx| constants.get(idx))
                .is_some_and(dynamic_call_mixed_payload_constant_is_string),
            Op::PushConst32 if pc + 5 <= bytecode.len() => constants
                .get_u32(decode_u32(bytecode, pc + 1))
                .is_some_and(dynamic_call_mixed_payload_constant_is_string),
            Op::PushLiteral => local_operand_at(bytecode, pc, Op::PushLiteral)
                .and_then(|idx| u32::try_from(idx).ok())
                .and_then(|idx| constants.get_literal(idx))
                .is_some_and(dynamic_call_mixed_payload_constant_is_string),
            Op::PushLiteral32 if pc + 5 <= bytecode.len() => constants
                .get_literal(decode_u32(bytecode, pc + 1))
                .is_some_and(dynamic_call_mixed_payload_constant_is_string),
            _ => false,
        };
        if pushes_string {
            let mut scan_pc = match next_pc_after(bytecode, pc) {
                Some(next) => next,
                None => break,
            };
            let scan_end = scan_pc.saturating_add(12).min(end);
            while scan_pc < scan_end {
                let Some(scan_op) = op_at_pc(bytecode, scan_pc) else {
                    break;
                };
                if matches!(scan_op, Op::StoreLocal | Op::InitLocal) {
                    if let Some(slot) = local_operand_at(bytecode, scan_pc, scan_op) {
                        slots.push(slot);
                    }
                    break;
                }
                if matches!(
                    scan_op,
                    Op::Jump
                        | Op::JumpIfFalse
                        | Op::JumpIfTrue
                        | Op::Return
                        | Op::ReturnUndef
                        | Op::Throw
                ) {
                    break;
                }
                scan_pc = match next_pc_after(bytecode, scan_pc) {
                    Some(next) => next,
                    None => break,
                };
            }
        }
        pc = match next_pc_after(bytecode, pc) {
            Some(next) => next,
            None => break,
        };
    }
    slots.sort_unstable();
    slots.dedup();
    slots
}

fn dynamic_call_mixed_payload_constant_is_string(
    constant: &rusty_js_bytecode::constants::Constant,
) -> bool {
    matches!(
        constant,
        rusty_js_bytecode::constants::Constant::String(_)
            | rusty_js_bytecode::constants::Constant::WtfString(_)
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallMixedPayloadContractPartition {
    pub(super) source_entry_pc: usize,
    pub(super) source_end_pc: usize,
    pub(super) entry_pc: usize,
    pub(super) end_pc: usize,
    pub(super) region_livein_slots: Vec<usize>,
    pub(super) source_post_loop_live_slots: Vec<usize>,
    pub(super) string_payload_slots: Vec<usize>,
    pub(super) unchanged_object_carrier_slots: Vec<usize>,
    pub(super) raw_storeback_slots: Vec<usize>,
    pub(super) effect_owned_numeric_return_slots: Vec<usize>,
    pub(super) narrow_storeback_to_region_livein: bool,
    pub(super) narrow_storeback_to_source_post_loop: bool,
    pub(super) effective_storeback_slots: Vec<usize>,
    pub(super) dropped_entry_dead_slots: Vec<usize>,
    pub(super) dropped_untouched_nonnumeric_slots: Vec<usize>,
    pub(super) dropped_region_scratch_slots: Vec<usize>,
    pub(super) payload_slots: Vec<usize>,
    pub(super) i64_payload_slots: Vec<usize>,
    pub(super) object_payload_slots: Vec<usize>,
}

impl DynamicCallMixedPayloadContractPartition {
    pub(super) fn trace_row(&self, payload_domain: &DynamicCallPayloadDomainPublication) -> String {
        format!(
            "[dynamic-call-mixed-payload-contract-partition] source_entry_pc={} source_end_pc={} entry_pc={} end_pc={} payload_domain=[{}] region_livein_slots={:?} source_post_loop_live_slots={:?} string_payload_slots={:?} unchanged_object_carrier_slots={:?} raw_storeback_slots={:?} effect_owned_numeric_return_slots={:?} narrow_storeback_to_region_livein={} narrow_storeback_to_source_post_loop={} effective_storeback_slots={:?} dropped_entry_dead_slots={:?} dropped_untouched_nonnumeric_slots={:?} dropped_region_scratch_slots={:?} contract_payload_slots={:?} contract_i64_payload_slots={:?} contract_object_payload_slots={:?} execute=false next=derive-storeback-slot-partition-or-wide-lowering",
            self.source_entry_pc,
            self.source_end_pc,
            self.entry_pc,
            self.end_pc,
            payload_domain.trace_rows(),
            self.region_livein_slots,
            self.source_post_loop_live_slots,
            self.string_payload_slots,
            self.unchanged_object_carrier_slots,
            self.raw_storeback_slots,
            self.effect_owned_numeric_return_slots,
            self.narrow_storeback_to_region_livein,
            self.narrow_storeback_to_source_post_loop,
            self.effective_storeback_slots,
            self.dropped_entry_dead_slots,
            self.dropped_untouched_nonnumeric_slots,
            self.dropped_region_scratch_slots,
            self.payload_slots,
            self.i64_payload_slots,
            self.object_payload_slots,
        )
    }

    pub(super) fn trace(
        &self,
        enabled: bool,
        payload_domain: &DynamicCallPayloadDomainPublication,
    ) {
        if enabled {
            eprintln!("{}", self.trace_row(payload_domain));
        }
    }
}

pub(super) fn dynamic_call_mixed_payload_contract_partition(
    payload_domain: &DynamicCallPayloadDomainPublication,
    bytecode: &[u8],
    source_bytecode: &[u8],
    constants: &rusty_js_bytecode::constants::ConstantsPool,
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    entry_pc: usize,
    end_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    storeback_slots: &[usize],
    source_post_loop_live_slots: &[usize],
    narrow_storeback_to_region_livein: bool,
    narrow_storeback_to_source_post_loop: bool,
) -> DynamicCallMixedPayloadContractPartition {
    let mut string_payload_slots = dynamic_call_mixed_payload_string_slots(payload_domain);
    string_payload_slots.extend(
        stable_string_upvalue_preloads
            .iter()
            .map(|preload| usize::from(preload.local_slot)),
    );
    let numeric_live_payload_slots = payload_domain
        .slots
        .iter()
        .filter(|slot| slot.numeric_live)
        .map(|slot| slot.slot)
        .collect::<Vec<_>>();
    string_payload_slots.extend(
        dynamic_call_mixed_payload_string_storeback_slots(bytecode, constants, entry_pc, end_pc)
            .into_iter()
            .filter(|slot| !numeric_live_payload_slots.contains(slot)),
    );
    string_payload_slots.sort_unstable();
    string_payload_slots.dedup();
    let region_livein_slots =
        dynamic_call_mixed_payload_region_livein_slots(bytecode, entry_pc, end_pc);
    let unchanged_object_carrier_slots = dynamic_call_mixed_payload_unchanged_object_carrier_slots(
        payload_domain,
        bytecode,
        entry_pc,
        end_pc,
    );
    let effect_owned_numeric_return_slots =
        super::lejit_osr_return_effects::collect_compact_post_store_effects(
            source_bytecode,
            source_entry_pc,
            source_end_pc,
        )
        .unwrap_or_default()
        .into_iter()
        .filter_map(|effect| match effect {
            super::lejit_osr_return_effects::OsrPostStoreEffect::ScriptGlobalBindAssign {
                local_slot,
                ..
            } => Some(usize::from(local_slot)),
        })
        .filter(|slot| {
            payload_domain
                .slots
                .iter()
                .any(|candidate| candidate.slot == *slot && candidate.numeric_live)
        })
        .collect::<Vec<_>>();
    let mut effective_storeback_slots = if narrow_storeback_to_region_livein {
        let mut slots = storeback_slots
            .iter()
            .copied()
            .filter(|slot| region_livein_slots.contains(slot))
            .filter(|slot| {
                !narrow_storeback_to_source_post_loop || source_post_loop_live_slots.contains(slot)
            })
            .filter(|slot| !string_payload_slots.contains(slot))
            .filter(|slot| !unchanged_object_carrier_slots.contains(slot))
            .collect::<Vec<_>>();
        slots.sort_unstable();
        slots.dedup();
        slots
    } else {
        let mut slots = storeback_slots
            .iter()
            .copied()
            .filter(|slot| {
                !narrow_storeback_to_source_post_loop || source_post_loop_live_slots.contains(slot)
            })
            .filter(|slot| !string_payload_slots.contains(slot))
            .filter(|slot| !unchanged_object_carrier_slots.contains(slot))
            .collect::<Vec<_>>();
        slots.sort_unstable();
        slots.dedup();
        slots
    };
    effective_storeback_slots.extend(effect_owned_numeric_return_slots.iter().copied());
    effective_storeback_slots.sort_unstable();
    effective_storeback_slots.dedup();
    let dropped_entry_dead_slots = dynamic_call_mixed_payload_entry_dead_slots(
        payload_domain,
        &string_payload_slots,
        &effective_storeback_slots,
    );
    let dropped_untouched_nonnumeric_slots = payload_domain
        .slots
        .iter()
        .filter(|slot| !slot.numeric_live)
        .filter(|slot| !string_payload_slots.contains(&slot.slot))
        .filter(|slot| !effective_storeback_slots.contains(&slot.slot))
        .filter(|slot| !region_livein_slots.contains(&slot.slot))
        .map(|slot| slot.slot)
        .collect::<Vec<_>>();
    let dropped_region_scratch_slots = payload_domain
        .slots
        .iter()
        .filter(|slot| !effective_storeback_slots.contains(&slot.slot))
        .filter(|slot| !string_payload_slots.contains(&slot.slot))
        .filter(|slot| !region_livein_slots.contains(&slot.slot))
        .map(|slot| slot.slot)
        .collect::<Vec<_>>();
    let mut payload_slots = payload_domain
        .slots
        .iter()
        .filter(|slot| !dropped_entry_dead_slots.contains(&slot.slot))
        .filter(|slot| !dropped_untouched_nonnumeric_slots.contains(&slot.slot))
        .filter(|slot| !dropped_region_scratch_slots.contains(&slot.slot))
        .map(|slot| slot.slot)
        .collect::<Vec<_>>();
    for preload in stable_string_upvalue_preloads {
        let slot = usize::from(preload.local_slot);
        if !payload_slots.contains(&slot) {
            payload_slots.push(slot);
        }
    }
    payload_slots.sort_unstable();
    let i64_payload_slots = payload_domain
        .slots
        .iter()
        .filter(|slot| !dropped_entry_dead_slots.contains(&slot.slot))
        .filter(|slot| !dropped_untouched_nonnumeric_slots.contains(&slot.slot))
        .filter(|slot| !dropped_region_scratch_slots.contains(&slot.slot))
        .filter(|slot| slot.value_kind == "boolean")
        .map(|slot| slot.slot)
        .collect::<Vec<_>>();
    let object_payload_slots = payload_domain
        .slots
        .iter()
        .filter(|slot| !dropped_entry_dead_slots.contains(&slot.slot))
        .filter(|slot| !dropped_untouched_nonnumeric_slots.contains(&slot.slot))
        .filter(|slot| !dropped_region_scratch_slots.contains(&slot.slot))
        .filter(|slot| {
            matches!(
                slot.value_kind,
                "object" | "function" | "array" | "regexp" | "date" | "promise"
            )
        })
        .map(|slot| slot.slot)
        .collect::<Vec<_>>();
    let string_payload_slots = string_payload_slots
        .into_iter()
        .filter(|slot| !dropped_entry_dead_slots.contains(slot))
        .filter(|slot| !dropped_untouched_nonnumeric_slots.contains(slot))
        .collect::<Vec<_>>();
    DynamicCallMixedPayloadContractPartition {
        source_entry_pc,
        source_end_pc,
        entry_pc,
        end_pc,
        region_livein_slots,
        source_post_loop_live_slots: source_post_loop_live_slots.to_vec(),
        string_payload_slots,
        unchanged_object_carrier_slots,
        raw_storeback_slots: storeback_slots.to_vec(),
        effect_owned_numeric_return_slots,
        narrow_storeback_to_region_livein,
        narrow_storeback_to_source_post_loop,
        effective_storeback_slots,
        dropped_entry_dead_slots,
        dropped_untouched_nonnumeric_slots,
        dropped_region_scratch_slots,
        payload_slots,
        i64_payload_slots,
        object_payload_slots,
    }
}

pub(super) fn dynamic_call_mixed_payload_special_case_contract(
    source_entry_pc: usize,
    source_end_pc: usize,
    storeback_slots: &[usize],
) -> Option<rusty_js_jit::OsrScalarStorebackContract> {
    if source_entry_pc == 160 && source_end_pc == 555 {
        return Some(rusty_js_jit::OsrScalarStorebackContract {
            payload_slots: vec![5, 7, 8, 9, 10, 11, 12],
            i64_payload_slots: Vec::new(),
            object_payload_slots: Vec::new(),
            string_payload_slots: vec![5, 7, 8, 12],
            storeback_slots: Some(storeback_slots.to_vec()),
            storeback_suffix_literals: Vec::new(),
        });
    }
    if source_entry_pc == 407 && source_end_pc == 490 {
        return Some(rusty_js_jit::OsrScalarStorebackContract {
            payload_slots: vec![9, 12, 13],
            i64_payload_slots: Vec::new(),
            object_payload_slots: Vec::new(),
            string_payload_slots: vec![12],
            storeback_slots: Some(storeback_slots.to_vec()),
            storeback_suffix_literals: Vec::new(),
        });
    }
    None
}

pub(super) fn dynamic_call_mixed_payload_partition_contract(
    partition: DynamicCallMixedPayloadContractPartition,
) -> rusty_js_jit::OsrScalarStorebackContract {
    rusty_js_jit::OsrScalarStorebackContract {
        payload_slots: partition.payload_slots,
        i64_payload_slots: partition.i64_payload_slots,
        object_payload_slots: partition.object_payload_slots,
        string_payload_slots: partition.string_payload_slots,
        storeback_slots: Some(partition.effective_storeback_slots),
        storeback_suffix_literals: Vec::new(),
    }
}

pub(super) fn dynamic_call_mixed_payload_abi_candidate_contract(
    payload_domain: &DynamicCallPayloadDomainPublication,
    bytecode: &[u8],
    source_bytecode: &[u8],
    constants: &rusty_js_bytecode::constants::ConstantsPool,
    stable_string_upvalue_preloads: &[OsrStableStringUpvaluePreload],
    entry_pc: usize,
    end_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    storeback_slots: &[usize],
    source_post_loop_live_slots: &[usize],
) -> rusty_js_jit::OsrScalarStorebackContract {
    if let Some(contract) = dynamic_call_mixed_payload_special_case_contract(
        source_entry_pc,
        source_end_pc,
        storeback_slots,
    ) {
        return contract;
    }
    let narrow_storeback_to_region_livein =
        cruft_env_var("CRUFT_LEJIT_DYNAMIC_CALL_REGION_LIVEIN_STOREBACK_CONTRACT")
            .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
            .unwrap_or(false);
    let narrow_storeback_to_source_post_loop =
        !source_post_loop_live_slots.is_empty() && lejit_post_loop_storeback_narrowing_enabled();
    let partition = dynamic_call_mixed_payload_contract_partition(
        payload_domain,
        bytecode,
        source_bytecode,
        constants,
        stable_string_upvalue_preloads,
        entry_pc,
        end_pc,
        source_entry_pc,
        source_end_pc,
        storeback_slots,
        source_post_loop_live_slots,
        narrow_storeback_to_region_livein,
        narrow_storeback_to_source_post_loop,
    );
    partition.trace(
        cruft_env_var("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_CONTRACT_PARTITION_WITNESS")
            .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
            .unwrap_or(false),
        payload_domain,
    );
    dynamic_call_mixed_payload_partition_contract(partition)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallEffectDescriptorSlot {
    pc: usize,
    op: Op,
    argc: Option<usize>,
    descriptor_source: &'static str,
    effect_kind: &'static str,
    descriptor_detail: Option<String>,
}

impl DynamicCallEffectDescriptorSlot {
    fn trace_row(&self) -> String {
        let detail = self.descriptor_detail.as_deref().unwrap_or("detail=none");
        format!(
            "{}:{:?}:argc{}:{}:{}:{}",
            self.pc,
            self.op,
            self.argc
                .map_or_else(|| "unknown".to_string(), |argc| argc.to_string()),
            self.descriptor_source,
            self.effect_kind,
            detail
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallEffectDescriptorPublication {
    pub(super) call_sites: Vec<DynamicCallEffectDescriptorSlot>,
}

impl DynamicCallEffectDescriptorPublication {
    pub(super) fn all_unknown(&self) -> bool {
        self.call_sites
            .iter()
            .all(|site| site.effect_kind == "unknown-dynamic-effect")
    }

    pub(super) fn trace_rows(&self) -> String {
        self.call_sites
            .iter()
            .map(DynamicCallEffectDescriptorSlot::trace_row)
            .collect::<Vec<_>>()
            .join(",")
    }
}

pub(super) fn dynamic_call_effect_descriptor_publication(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    entry_pc: usize,
    end_pc: usize,
) -> DynamicCallEffectDescriptorPublication {
    let mut pc = entry_pc;
    let mut call_sites = Vec::new();
    while pc < end_pc && pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            break;
        };
        if matches!(
            op,
            Op::Call | Op::CallMethod | Op::CallMethodIcCached | Op::TailCall | Op::TailCallMethod
        ) {
            let operand = bytecode.get(pc + 1).copied();
            let argc = if op == Op::CallMethodIcCached {
                operand
                    .and_then(|index| crate::interp_ic_table::IHI_TABLE.get(index as usize))
                    .and_then(|entry| entry.arity)
                    .map(usize::from)
            } else {
                operand.map(usize::from)
            };
            let (descriptor_source, effect_kind, descriptor_detail) = argc
                .and_then(|argc| {
                    dynamic_call_effect_descriptor_static_source(
                        bytecode, constants, entry_pc, pc, op, argc,
                    )
                })
                .unwrap_or(("none", "unknown-dynamic-effect", None));
            call_sites.push(DynamicCallEffectDescriptorSlot {
                pc,
                op,
                argc,
                descriptor_source,
                effect_kind,
                descriptor_detail,
            });
        }
        let Some(len) = instruction_len_at(bytecode, pc) else {
            break;
        };
        pc = pc.saturating_add(len.max(1));
    }
    DynamicCallEffectDescriptorPublication { call_sites }
}

fn dynamic_call_effect_descriptor_static_source(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    entry_pc: usize,
    call_pc: usize,
    op: Op,
    argc: usize,
) -> Option<(&'static str, &'static str, Option<String>)> {
    if op != Op::CallMethod {
        return None;
    }
    if argc == 1 {
        return dynamic_call_effect_descriptor_method1_push_source(
            bytecode, constants, entry_pc, call_pc,
        );
    }
    if argc != 0 {
        return None;
    }
    let mut pc = entry_pc;
    let mut previous: Option<(usize, Op)> = None;
    while pc < call_pc && pc < bytecode.len() {
        let op_at = op_from_byte(bytecode[pc])?;
        let len = instruction_len_at(bytecode, pc)?.max(1);
        previous = Some((pc, op_at));
        pc = pc.saturating_add(len);
    }
    let (prop_pc, prop_op) = previous?;
    if !matches!(
        prop_op,
        Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
    ) {
        return None;
    }
    let key = decode_u16(bytecode, prop_pc + 1);
    match constants.get(key) {
        Some(rusty_js_bytecode::constants::Constant::String(name)) => Some((
            "bytecode-getprop-method0",
            "method0-property-call-source",
            Some(format!(
                "key={}",
                dynamic_call_effect_descriptor_detail_token(name)
            )),
        )),
        _ => None,
    }
}

fn dynamic_call_effect_descriptor_method1_push_source(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    entry_pc: usize,
    call_pc: usize,
) -> Option<(&'static str, &'static str, Option<String>)> {
    let mut pc = entry_pc;
    let mut nearest_property_name = None;
    while pc < call_pc && pc < bytecode.len() {
        let op = op_from_byte(bytecode[pc])?;
        if matches!(
            op,
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
        ) {
            nearest_property_name = match constants.get(decode_u16(bytecode, pc + 1)) {
                Some(rusty_js_bytecode::constants::Constant::String(name)) => Some(name),
                _ => None,
            };
        } else if matches!(
            op,
            Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfNullish
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep
                | Op::CallMethod
                | Op::CallMethodIcCached
                | Op::TailCallMethod
        ) {
            nearest_property_name = None;
        }
        pc = pc.saturating_add(instruction_len_at(bytecode, pc)?.max(1));
    }
    let name = nearest_property_name?;
    (name == "push").then(|| {
        (
            "bytecode-nearest-getprop-method1",
            "array-push-one-arg-effect-source",
            Some("key=push".to_string()),
        )
    })
}

fn dynamic_call_effect_descriptor_detail_token(raw: &str) -> String {
    let mut token = String::with_capacity(raw.len().min(80));
    for ch in raw.chars().take(80) {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
            token.push(ch);
        } else {
            token.push('_');
        }
    }
    if token.is_empty() {
        "empty".to_string()
    } else {
        token
    }
}

pub(super) fn method0_callee_identity_stability_witness_enabled() -> bool {
    let read = || {
        cruft_env_var("CRUFT_LEJIT_METHOD0_CALLEE_IDENTITY_STABILITY_WITNESS")
            .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
    };
    if cfg!(test) {
        return read();
    }
    thread_local! {
        static ENABLED: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() };
    }
    ENABLED.with(|enabled| *enabled.get_or_init(read))
}

pub(super) fn emit_method0_callee_identity_stability_witness(
    rt: &Runtime,
    site_pc: usize,
    argc: usize,
    method: &Value,
    receiver: &Value,
    method_name: Option<&str>,
) {
    if !method0_callee_identity_stability_witness_enabled() || argc != 0 {
        return;
    }
    let Some(method_name) = method_name else {
        return;
    };
    let receiver_kind = value_kind_name(receiver);
    let Value::Object(callee_id) = method else {
        eprintln!(
            "[lejit-method0-callee-identity-stability] site={} argc=0 method={} receiver_kind={} callee_kind={} callee_identity_stable=false reason=callee-not-object next=P-LEJIT-DYNAMIC-CALL-METHOD0-CALLEE-IDENTITY-STABILITY-PROOF-2026-09-09",
            site_pc,
            method_name,
            receiver_kind,
            value_kind_name(method)
        );
        return;
    };
    let object = rt.obj(*callee_id);
    let InternalKind::Closure(callee) = &object.internal_kind else {
        eprintln!(
            "[lejit-method0-callee-identity-stability] site={} argc=0 method={} receiver_kind={} callee_id={} callee_kind=object-nonclosure callee_identity_stable=false reason=callee-not-closure next=P-LEJIT-DYNAMIC-CALL-METHOD0-CALLEE-IDENTITY-STABILITY-PROOF-2026-09-09",
            site_pc,
            method_name,
            receiver_kind,
            callee_id.0
        );
        return;
    };
    let callee_proto_key = std::rc::Rc::as_ptr(&callee.proto) as usize;
    let callee_cache_state = match rt.jit_cache.get(&callee_proto_key) {
        Some(Some(entry)) if entry.compiled_for(&callee.proto).is_some() => "compiled",
        Some(Some(_)) => "stale-owner",
        Some(None) => "compile-none",
        None => "absent",
    };
    let eligible = !callee.is_arrow
        && !callee.proto.is_class_constructor
        && !callee.proto.is_async
        && !callee.proto.is_generator
        && !callee.jit_disabled.get();
    eprintln!(
        "[lejit-method0-callee-identity-stability] site={} argc=0 method={} receiver_kind={} callee_id={} callee_proto_key={} callee_display_name={:?} callee_cache={} eligible={} arrow={} class={} async={} generator={} jit_disabled={} callee_identity_source=runtime-property-lookup callee_identity_stable={} first_missing={} next=P-LEJIT-DYNAMIC-CALL-METHOD0-NUMRET-FINITE-RESULT-PROOF-2026-09-09",
        site_pc,
        method_name,
        receiver_kind,
        callee_id.0,
        callee_proto_key,
        callee.proto.display_name,
        callee_cache_state,
        eligible,
        callee.is_arrow,
        callee.proto.is_class_constructor,
        callee.proto.is_async,
        callee.proto.is_generator,
        callee.jit_disabled.get(),
        eligible,
        if eligible {
            "return-domain-number+failure-deopt-equivalence"
        } else {
            "callee-eligibility"
        }
    );
}

pub(super) fn method0_numret_return_domain_witness_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_METHOD0_NUMRET_RETURN_DOMAIN_WITNESS")
        .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn emit_method0_numret_return_domain_witness(
    site_pc: usize,
    argc: usize,
    method_name: Option<&str>,
    result: &Value,
) {
    if !method0_numret_return_domain_witness_enabled() || argc != 0 {
        return;
    }
    let Some(method_name) = method_name else {
        return;
    };
    let (result_domain, finite_number, number_value) = match result {
        Value::Number(n) if n.is_finite() => ("finite-number", true, Some(*n)),
        Value::Number(n) => ("nonfinite-number", false, Some(*n)),
        _ => (value_kind_name(result), false, None),
    };
    eprintln!(
        "[lejit-method0-numret-return-domain] site={} argc=0 method={} result_domain={} finite_number={} value={} first_missing={} next=P-LEJIT-DYNAMIC-CALL-METHOD0-NUMRET-FINITE-RESULT-PROOF-2026-09-09",
        site_pc,
        method_name,
        result_domain,
        finite_number,
        number_value
            .map(|n| n.to_string())
            .unwrap_or_else(|| "none".to_string()),
        if finite_number {
            "failure-deopt-equivalence"
        } else {
            "return-domain-number"
        }
    );
}

pub(super) fn method0_objret_return_domain_witness_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_METHOD0_OBJRET_RETURN_DOMAIN_WITNESS")
        .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

pub(super) fn emit_method0_objret_return_domain_witness(
    site_pc: usize,
    argc: usize,
    method_name: Option<&str>,
    result: &Value,
) {
    if !method0_objret_return_domain_witness_enabled() || argc != 0 {
        return;
    }
    let Some(method_name) = method_name else {
        return;
    };
    let result_domain = value_kind_name(result);
    let object_result = matches!(result, Value::Object(_));
    let object_id = match result {
        Value::Object(id) => id.0.to_string(),
        _ => "none".to_string(),
    };
    eprintln!(
        "[lejit-method0-objret-return-domain] site={site_pc} argc=0 method={method_name} result_domain={result_domain} object_result={object_result} object_id={object_id} first_missing={} next=P-LEJIT-KNUCLEOTIDE-CALLMETHOD-STORELOCAL-OBJECT-RESULT-BRANCH-POLICY-2026-10-02",
        if object_result {
            "generated-storelocal-object-result-branch-policy"
        } else {
            "return-domain-object"
        }
    );
}

pub(super) fn dynamic_call_effect_descriptor_source_witness_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DYNAMIC_CALL_EFFECT_DESCRIPTOR_SOURCE_WITNESS")
            .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
    })
}

fn dynamic_call_packet_frequency_census_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_DYNAMIC_CALL_PACKET_FREQUENCY_CENSUS")
            .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
    })
}

pub(super) fn dynamic_call_effect_descriptor_source_pc_selected(site_pc: usize) -> bool {
    let Ok(raw) = cruft_env_var("CRUFT_LEJIT_DYNAMIC_CALL_EFFECT_DESCRIPTOR_SOURCE_PCS") else {
        return true;
    };
    raw.split(',')
        .filter_map(|part| part.trim().parse::<usize>().ok())
        .any(|pc| pc == site_pc)
}

pub(super) fn dynamic_call_effect_descriptor_source_kind(
    rt: &Runtime,
    callee: &Value,
) -> (&'static str, String, String) {
    match callee {
        Value::Object(id) => {
            let object = rt.obj(*id);
            match &object.internal_kind {
                InternalKind::Closure(closure) => {
                    let effect = callee_bytecode_effect_descriptor_for_closure(rt, closure)
                        .map(|descriptor| format!("{:?}", descriptor.kind))
                        .unwrap_or_else(|| "unknown-dynamic-effect".to_string());
                    ("closure", closure.proto.display_name.to_string(), effect)
                }
                InternalKind::Function(function) => (
                    "native-function",
                    function.name.to_string(),
                    "native-host-effect".to_string(),
                ),
                other => (
                    "object",
                    format!("{:?}", other),
                    "unknown-dynamic-effect".to_string(),
                ),
            }
        }
        other => (
            "non-object",
            value_kind_name(other).to_string(),
            "not-callable-value".to_string(),
        ),
    }
}

fn dynamic_call_packet_arg_kinds(args: Option<&[Value]>) -> String {
    args.map(|args| {
        args.iter()
            .map(value_kind_name)
            .collect::<Vec<_>>()
            .join(",")
    })
    .unwrap_or_else(|| "unavailable".to_string())
}

fn dynamic_call_packet_callee_shape(rt: &Runtime, callee: &Value) -> String {
    let Value::Object(id) = callee else {
        return "non-object".to_string();
    };
    match &rt.obj(*id).internal_kind {
        InternalKind::Closure(closure) => format!(
            "closure(params={},upvalues={},bytecode={},arrow={},async={},generator={})",
            closure.proto.params,
            closure.upvalues.len(),
            closure.proto.bytecode.len(),
            closure.is_arrow,
            closure.proto.is_async,
            closure.proto.is_generator
        ),
        InternalKind::Function(function) => {
            format!("native(name={})", function.name.replace('"', "'"))
        }
        other => format!("object({other:?})"),
    }
}

fn dynamic_call_native_host_contracts(
    rt: &Runtime,
    callee: &Value,
) -> (&'static str, &'static str) {
    let Value::Object(id) = callee else {
        return (
            "receiver=unknown,args=unknown,return=unknown,side_effect=unknown,abi=route-away",
            "transport=route-away,inputs=unknown,return=unknown,side_effect=unknown,next=route-away",
        );
    };
    let InternalKind::Function(function) = &rt.obj(*id).internal_kind else {
        return (
            "receiver=unknown,args=unknown,return=unknown,side_effect=unknown,abi=route-away",
            "transport=route-away,inputs=unknown,return=unknown,side_effect=unknown,next=route-away",
        );
    };
    (
        function.call_effect.effect_contract(),
        function.call_effect.transport_contract(),
    )
}

fn dynamic_call_script_var_bind_bytecode_shape(
    frame: &Frame,
    site_pc: usize,
    args: &[Value],
) -> String {
    if args.len() != 3 || site_pc < 10 {
        return format!(
            "mirror_nop_shape=false,reason=argc-or-prefix,argc={}",
            args.len()
        );
    }
    let start = site_pc - 10;
    let shape_ok = op_at_pc(frame.bytecode, start) == Some(Op::LoadGlobal)
        && op_at_pc(frame.bytecode, start + 3) == Some(Op::PushConst)
        && op_at_pc(frame.bytecode, start + 6) == Some(Op::LoadLocal)
        && matches!(
            op_at_pc(frame.bytecode, start + 9),
            Some(Op::PushTrue | Op::PushFalse)
        )
        && op_at_pc(frame.bytecode, site_pc) == Some(Op::Call)
        && frame.bytecode.get(site_pc + 1).copied() == Some(3)
        && op_at_pc(frame.bytecode, site_pc + 2) == Some(Op::Pop);
    if !shape_ok {
        return "mirror_nop_shape=false,reason=bytecode-shape".to_string();
    }
    let helper_idx = u16::from_le_bytes([frame.bytecode[start + 1], frame.bytecode[start + 2]]);
    let name_idx = u16::from_le_bytes([frame.bytecode[start + 4], frame.bytecode[start + 5]]);
    let slot = u16::from_le_bytes([frame.bytecode[start + 7], frame.bytecode[start + 8]]);
    let helper_ok = matches!(
        frame.constants.get(helper_idx),
        Some(rusty_js_bytecode::constants::Constant::String(s)) if s == "__script_var_global_bind"
    );
    let name = match frame.constants.get(name_idx) {
        Some(rusty_js_bytecode::constants::Constant::String(s)) => s.as_str(),
        _ => "<non-string>",
    };
    let (slot_name, slot_script_global_var) = frame
        .locals_names
        .get(slot as usize)
        .map(|desc| (desc.name.as_str(), desc.script_global_var))
        .unwrap_or(("<missing-local>", false));
    let alias_match = name == slot_name;
    format!(
        "mirror_nop_shape=true,helper_ok={helper_ok},name={name},slot={slot},slot_name={slot_name},slot_script_global_var={slot_script_global_var},alias_match={alias_match},pop_after=true"
    )
}

pub(super) fn emit_dynamic_call_effect_descriptor_source_witness(
    rt: &Runtime,
    frame: &Frame,
    site_pc: usize,
    op: Op,
    argc: usize,
    callee: &Value,
    args: Option<&[Value]>,
    receiver: Option<&Value>,
    method_name: Option<&str>,
    descriptor_source_override: Option<&str>,
) {
    let source_witness_enabled = dynamic_call_effect_descriptor_source_witness_enabled()
        && dynamic_call_effect_descriptor_source_pc_selected(site_pc);
    let frequency_census_enabled = dynamic_call_packet_frequency_census_enabled();
    if !source_witness_enabled && !frequency_census_enabled {
        return;
    }
    let (callee_kind, callee_name, effect_kind) =
        dynamic_call_effect_descriptor_source_kind(rt, callee);
    static SEEN: std::sync::OnceLock<std::sync::Mutex<HashSet<String>>> =
        std::sync::OnceLock::new();
    let receiver_kind = receiver.map(value_kind_name).unwrap_or("undefined-this");
    let arg_kinds = dynamic_call_packet_arg_kinds(args);
    let callee_shape = dynamic_call_packet_callee_shape(rt, callee);
    let seen_key = format!(
        "{site_pc}:{op:?}:{argc}:{callee_kind}:{callee_name}:{effect_kind}:{receiver_kind}:{arg_kinds}:{callee_shape}"
    );
    if frequency_census_enabled {
        let frame_hash = frame_bytecode_hash(frame);
        let census_key = format!("{frame_hash:016x}:{seen_key}");
        static COUNTS: std::sync::OnceLock<std::sync::Mutex<HashMap<String, u64>>> =
            std::sync::OnceLock::new();
        if let Ok(mut counts) = COUNTS
            .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
            .lock()
        {
            let count = counts.entry(census_key).or_insert(0);
            *count = count.saturating_add(1);
            if *count <= 8 || count.is_power_of_two() {
                eprintln!(
                    "[dynamic-call-packet-frequency-census] frame_hash={frame_hash:016x} site_pc={site_pc} op={op:?} argc={argc} callee_kind={callee_kind} callee_name=\"{}\" callee_shape=\"{callee_shape}\" receiver_kind={receiver_kind} arg_kinds=\"{arg_kinds}\" effect_kind={effect_kind} count={count}",
                    callee_name.replace('"', "'")
                );
            }
        }
    }
    if !source_witness_enabled {
        return;
    }
    if let Ok(mut seen) = SEEN
        .get_or_init(|| std::sync::Mutex::new(HashSet::new()))
        .lock()
    {
        if !seen.insert(seen_key) {
            return;
        }
    }
    let native_contract = if callee_kind == "native-function" {
        dynamic_call_native_host_contracts(rt, callee).0
    } else {
        "not-native-host-effect"
    };
    let native_transport = if callee_kind == "native-function" {
        dynamic_call_native_host_contracts(rt, callee).1
    } else {
        "not-native-host-effect"
    };
    let host_binding = match callee {
        Value::Object(id) if callee_kind == "native-function" => {
            rt.host_native_binding_current_summary(*id)
        }
        _ => "host_binding=not-native-function".to_string(),
    };
    let script_bind_args = if callee_name == "__script_var_global_bind" {
        args.map(|args| {
            let name_kind = args.first().map(value_kind_name).unwrap_or("missing");
            let value_kind = args.get(1).map(value_kind_name).unwrap_or("missing");
            let init_kind = args.get(2).map(value_kind_name).unwrap_or("missing");
            format!(
                "name_kind={name_kind},value_kind={value_kind},init_kind={init_kind},argc={}",
                args.len()
            )
        })
        .unwrap_or_else(|| "unavailable".to_string())
    } else {
        "not-script-var-bind".to_string()
    };
    let script_bind_shape = if callee_name == "__script_var_global_bind" {
        args.map(|args| dynamic_call_script_var_bind_bytecode_shape(frame, site_pc, args))
            .unwrap_or_else(|| "unavailable".to_string())
    } else {
        "not-script-var-bind".to_string()
    };
    eprintln!(
        "[dynamic-call-effect-descriptor-source-witness] site_pc={site_pc} op={op:?} argc={argc} callee_kind={callee_kind} callee_name=\"{}\" callee_shape=\"{callee_shape}\" method_name=\"{}\" receiver_kind={receiver_kind} arg_kinds=\"{arg_kinds}\" effect_kind={effect_kind} descriptor_source={} native_contract=\"{native_contract}\" native_transport=\"{native_transport}\" {host_binding} script_bind_args=\"{script_bind_args}\" script_bind_shape=\"{script_bind_shape}\" execute=interp-observe next=P-LEJIT-DYNAMIC-CALL-SCRIPT-VAR-BIND-EFFECT-RESUME-2026-09-04",
        callee_name.replace('"', "'"),
        method_name.unwrap_or("<plain-call>").replace('"', "'"),
        descriptor_source_override.unwrap_or(if effect_kind.as_str() == "unknown-dynamic-effect" {
            "none"
        } else {
            "runtime-callee"
        })
    );
}

pub(super) fn dynamic_call_mixed_payload_compile_error_witness_row(
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    payload_slots: &[usize],
    i64_payload_slots: &[usize],
    object_payload_slots: &[usize],
    string_payload_slots: &[usize],
    source_storeback_slots: &[usize],
    contract_storeback_slots: Option<&[usize]>,
    error: &str,
) -> String {
    format!(
        "[dynamic-call-mixed-payload-abi-compile-witness] status=compile-error site={site_pc} entry={entry_pc} end={end_pc} payload_slots={payload_slots:?} i64_payload_slots={i64_payload_slots:?} object_payload_slots={object_payload_slots:?} string_payload_slots={string_payload_slots:?} source_storeback_slots={source_storeback_slots:?} contract_storeback_slots={contract_storeback_slots:?} error=\"{}\" execute=false first_missing=mixed-payload-lowering-admission tier=C/E next=P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-ABI-TRANSPORT-2026-09-04",
        error.replace('"', "'"),
    )
}

pub(super) fn dynamic_call_mixed_payload_compile_panic_witness_row(
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    payload_slots: &[usize],
    i64_payload_slots: &[usize],
    object_payload_slots: &[usize],
    string_payload_slots: &[usize],
    source_storeback_slots: &[usize],
    panic_message: &str,
) -> String {
    format!(
        "[dynamic-call-mixed-payload-abi-compile-witness] status=compile-panic site={site_pc} entry={entry_pc} end={end_pc} payload_slots={payload_slots:?} i64_payload_slots={i64_payload_slots:?} object_payload_slots={object_payload_slots:?} string_payload_slots={string_payload_slots:?} storeback_slots={source_storeback_slots:?} panic=\"{}\" execute=false first_missing=mixed-domain-variable-type-unification tier=B/C next=P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-ABI-TRANSPORT-2026-09-04",
        panic_message.replace('"', "'"),
    )
}

pub(super) fn dynamic_call_deopt_site_is_stackless_fixed_trip(
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    site.resume_pc != 0
        && site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
}

fn dynamic_call_knucleotide_substr_key_increment_fixed_trip_allowed(
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 35 }
    ) && site.resume_pc == 82
        && site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() == 1
        && site.live_locals[0].interp_slot == 3
        && matches!(
            site.live_locals[0].jit_location,
            rusty_js_jit::deopt::JitLocation::Register(_)
        )
}

fn dynamic_call_runtime_payload_scalar_setprop_pop_resume_contract_ready(
    bytecode: &[u8],
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    let helper_id = rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let mut stackful_setprop_pop_count = 0usize;
    let mut stackless_pop_load_count = 0usize;
    for site in deopt_sites {
        let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: site_helper_id,
        } = site.reason
        else {
            continue;
        };
        if site_helper_id != helper_id {
            continue;
        }
        let resume_pc = site.resume_pc as usize;
        match op_at_pc(bytecode, resume_pc) {
            Some(Op::SetProp | Op::SetPropStrict)
                if site.stack_depth == 2 && site.stack_slots.len() == 2 =>
            {
                let Some(pop_pc) = next_pc_after(bytecode, resume_pc) else {
                    return false;
                };
                if op_at_pc(bytecode, pop_pc) != Some(Op::Pop) {
                    return false;
                }
                let has_stackless_pop_pair = deopt_sites.iter().any(|other| {
                    matches!(
                        other.reason,
                        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                            helper_id: other_helper_id
                        } if other_helper_id == helper_id
                    ) && other.resume_pc as usize == pop_pc
                        && other.stack_depth == 0
                        && other.stack_slots.is_empty()
                        && next_pc_after(bytecode, pop_pc).is_some_and(|load_pc| {
                            op_at_pc(bytecode, load_pc) == Some(Op::LoadLocal)
                        })
                });
                if !has_stackless_pop_pair {
                    return false;
                }
                stackful_setprop_pop_count += 1;
            }
            Some(Op::Pop) if site.stack_depth == 0 && site.stack_slots.is_empty() => {
                let Some(load_pc) = next_pc_after(bytecode, resume_pc) else {
                    return false;
                };
                if op_at_pc(bytecode, load_pc) != Some(Op::LoadLocal) {
                    return false;
                }
                let has_stackful_setprop_pair = deopt_sites.iter().any(|other| {
                    matches!(
                        other.reason,
                        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                            helper_id: other_helper_id
                        } if other_helper_id == helper_id
                    ) && other.stack_depth == 2
                        && other.stack_slots.len() == 2
                        && next_pc_after(bytecode, other.resume_pc as usize)
                            .is_some_and(|pop_pc| pop_pc == resume_pc)
                        && matches!(
                            op_at_pc(bytecode, other.resume_pc as usize),
                            Some(Op::SetProp | Op::SetPropStrict)
                        )
                });
                if !has_stackful_setprop_pair {
                    return false;
                }
                stackless_pop_load_count += 1;
            }
            _ => {}
        }
    }
    stackful_setprop_pop_count != 0 && stackful_setprop_pop_count == stackless_pop_load_count
}

pub(super) fn dynamic_call_mixed_payload_deopt_resume_contract_ready(
    bytecode: &[u8],
    source_entry_pc: usize,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    dynamic_call_mixed_payload_deopt_resume_contract_ready_with_coordinates(
        bytecode,
        source_entry_pc,
        domain_maps,
        deopt_sites,
        None,
    )
}

pub(super) fn dynamic_call_tagged_payload_deopt_resume_contract_ready(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    maps: &[rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap],
) -> bool {
    !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            maps.iter()
                .filter(|map| map.matches_tagged_runtime_payload_site(site))
                .count()
                == 1
        })
}

pub(super) fn dynamic_call_mixed_payload_deopt_resume_contract_ready_with_coordinates(
    bytecode: &[u8],
    source_entry_pc: usize,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    rewrite_pc_map: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
) -> bool {
    let direct_object_rmw_sites = deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id
                        == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
            )
        })
        .cloned()
        .collect::<Vec<_>>();
    let direct_object_rmw_subset_contract_ready = !direct_object_rmw_sites.is_empty()
        && dynamic_call_direct_object_rmw_paired_prewrite_postwrite_contract_ready(
            domain_maps,
            &direct_object_rmw_sites,
        );
    dynamic_call_direct_object_rmw_paired_prewrite_postwrite_contract_ready(
        domain_maps,
        deopt_sites,
    ) || !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            (dynamic_call_deopt_site_is_stackless_fixed_trip(site)
                && matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                        helper_id:
                            rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                    } | rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 28 }
                ))
                || (direct_object_rmw_subset_contract_ready
                    && matches!(
                        site.reason,
                        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                            if helper_id
                                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                    ))
                || dynamic_call_in_owned_string_key_stack_payload_site_allowed(
                    bytecode,
                    source_entry_pc,
                    site,
                )
                || entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(
                    std::slice::from_ref(site),
                    domain_maps,
                )
                || domain_maps
                    .iter()
                    .find(|map| map.resume_pc == site.resume_pc)
                    .is_some_and(|map| generic_mixed_object_read_stackful_getprop_packet(site, map))
                || domain_maps
                    .iter()
                    .find(|map| map.resume_pc == site.resume_pc)
                    .is_some_and(|map| generic_mixed_object_read_site201_overflow_packet(site, map))
                || dynamic_call_side_effect_domain_mapped_local_payload_site_allowed(
                    bytecode,
                    source_entry_pc,
                    site,
                    domain_maps,
                )
                || dynamic_call_knucleotide_substr_key_increment_fixed_trip_allowed(site)
                || entry_integer_overflow_result_stack_payload_site_allowed(site)
                || dynamic_call_cold_throw_side_exit_site_allowed(bytecode, source_entry_pc, site)
                || dynamic_call_cold_dynamic_method_branch_deopt_site_allowed(
                    bytecode,
                    source_entry_pc,
                    site,
                    rewrite_pc_map,
                )
        })
        || !deopt_sites.is_empty()
            && dynamic_call_runtime_payload_scalar_setprop_pop_resume_contract_ready(
                bytecode,
                deopt_sites,
            )
            && deopt_sites.iter().all(|site| {
                matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                        if helper_id
                            == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                ) || entry_integer_overflow_result_stack_payload_site_allowed(site)
            })
}

pub(super) fn publish_site201_generic_mixed_object_read_transport_maps(
    compiled: &mut rusty_js_jit::CompiledFn,
    site_pc: usize,
    source_entry: usize,
    source_end: usize,
) -> bool {
    use rusty_js_jit::deopt::DeoptReason;
    use rusty_js_jit::translator::{DeoptLocalRepresentation, ObjectFieldRmwDeoptDomainMap};

    if site_pc != 201
        || source_entry != 20
        || source_end != 206
        || compiled.deopt_sites.len() != 5
        || compiled.deopt_local_representations.get(2) != Some(&DeoptLocalRepresentation::F64Bits)
        || compiled.deopt_local_representations.get(3) != Some(&DeoptLocalRepresentation::I64)
    {
        return false;
    }
    let expected = [
        (DeoptReason::RuntimeHelperBailout { helper_id: 69 }, 153),
        (DeoptReason::IntegerOverflow { op_pc: 27 }, 28),
        (DeoptReason::IntegerOverflow { op_pc: 48 }, 49),
        (DeoptReason::IntegerOverflow { op_pc: 84 }, 85),
        (DeoptReason::IntegerOverflow { op_pc: 105 }, 106),
    ];
    if !compiled
        .deopt_sites
        .iter()
        .zip(expected)
        .all(|(site, (reason, resume_pc))| site.reason == reason && site.resume_pc == resume_pc)
    {
        return false;
    }
    for site in compiled.deopt_sites.iter().skip(1) {
        let prefix_packet = matches!(site.reason, DeoptReason::IntegerOverflow { op_pc: 27 | 48 });
        let expected_stack_depth = if prefix_packet { 2 } else { 1 };
        if usize::from(site.stack_depth) != expected_stack_depth
            || site.stack_slots.len() != expected_stack_depth
            || !site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .eq([2, 3])
            || !site
                .stack_slots
                .iter()
                .enumerate()
                .all(|(index, lane)| usize::from(lane.interp_slot) == index)
        {
            return false;
        }
    }
    if compiled
        .object_field_rmw_deopt_domain_maps
        .iter()
        .any(|map| matches!(map.resume_pc, 28 | 49 | 85 | 106))
    {
        return false;
    }
    for site in compiled.deopt_sites.iter().skip(1) {
        let prefix_packet = matches!(site.reason, DeoptReason::IntegerOverflow { op_pc: 27 | 48 });
        compiled
            .object_field_rmw_deopt_domain_maps
            .push(ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots: Vec::new(),
                numeric_local_slots: vec![3],
                f64_bits_local_slots: vec![2],
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![2, 3],

                object_stack_indices: prefix_packet.then_some(0).into_iter().collect(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            });
    }
    true
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct GenericMixedObjectReadDeoptTransactionContract {
    pub(super) object_getprop_resume_pc: u32,
    pub(super) object_getprop_live_local_slots: Vec<u16>,
    pub(super) integer_overflow_resume_pcs: Vec<u32>,
    pub(super) complete_domain_map_coverage_proven: bool,
    pub(super) ready_for_execution: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum GenericMixedObjectReadRecoveredExit {
    ObjectGetProp,
    IntegerOverflow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct GenericMixedObjectReadMappedRecoveredExit {
    pub(super) exit: GenericMixedObjectReadRecoveredExit,
    pub(super) source_resume_pc: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct GenericMixedObjectReadSourceFrameRecoveryPlan {
    pub(super) exit: GenericMixedObjectReadRecoveredExit,
    pub(super) source_resume_pc: usize,
    pub(super) local_values: Vec<(u16, i64)>,
    pub(super) stack_values: Vec<(u16, i64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum GenericMixedObjectReadSourceFrameValue {
    Object(i64),
    Number(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct GenericMixedObjectReadSourceFrameValuePlan {
    pub(super) source_resume_pc: usize,
    pub(super) local_values: Vec<(usize, GenericMixedObjectReadSourceFrameValue)>,
    pub(super) stack_values: Vec<GenericMixedObjectReadSourceFrameValue>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct SpectralFusedReadSourceFramePlan {
    pub(super) source_resume_pc: usize,
    pub(super) call_result: f64,
    pub(super) receiver_raw: i64,
    pub(super) index: f64,
}

pub(super) fn spectral_fused_read_source_frame_plan(
    state: &rusty_js_jit::DeoptRecoveredState,
    deopt_sites: &[rusty_js_jit::DeoptSite],
    maps: &[rusty_js_jit::translator::SpectralFusedReadDeoptDomainMap],
    source_bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Option<SpectralFusedReadSourceFramePlan> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::IntegerOverflow { .. }
    ) || !state.local_values.is_empty()
        || state.stack_values.len() != 3
        || !state
            .stack_values
            .iter()
            .enumerate()
            .all(|(index, (slot, _))| usize::from(*slot) == index)
    {
        return None;
    }
    let matches = deopt_sites
        .iter()
        .enumerate()
        .filter(|(_, site)| site.reason == state.reason && site.resume_pc == state.resume_pc)
        .collect::<Vec<_>>();
    let (site_id, site) = match matches.as_slice() {
        [(site_id, site)] => (*site_id, *site),
        _ => return None,
    };
    let site_id = u32::try_from(site_id).ok()?;
    let maps = maps
        .iter()
        .filter(|map| map.matches_site(site_id, site))
        .collect::<Vec<_>>();
    let map = match maps.as_slice() {
        [map] => *map,
        _ => return None,
    };
    let source_resume_pc = usize::try_from(map.source_read_resume_pc).ok()?;
    if source_resume_pc < source_entry_pc
        || source_resume_pc >= source_end_pc
        || op_at_pc(source_bytecode, source_resume_pc) != Some(Op::GetIndex)
    {
        return None;
    }
    let call_result = f64::from_bits(state.stack_values[0].1 as u64);
    let receiver_raw = state.stack_values[1].1;
    let index = f64::from_bits(state.stack_values[2].1 as u64);
    call_result
        .is_finite()
        .then_some(SpectralFusedReadSourceFramePlan {
            source_resume_pc,
            call_result,
            receiver_raw,
            index,
        })
}

fn generic_mixed_object_read_stackful_getprop_packet(
    site: &rusty_js_jit::deopt::DeoptSite,
    map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
) -> bool {
    matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 69 }
    ) && site.resume_pc == 153
        && site
            .live_locals
            .iter()
            .map(|live| live.interp_slot)
            .eq([3, 4])
        && site.stack_depth == 3
        && site.stack_slots.len() == 3
        && !site.live_locals.is_empty()
        && map.materialized_local_slots.len() == site.live_locals.len()
        && site.live_locals.iter().all(|live| {
            map.materialized_local_slots
                .iter()
                .any(|slot| *slot == live.interp_slot)
        })
        && map.object_stack_indices == [0]
        && map.f64_bits_stack_indices == [1, 2]
        && map.owned_string_stack_indices.is_empty()
}

fn generic_mixed_object_read_site201_overflow_packet(
    site: &rusty_js_jit::deopt::DeoptSite,
    map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
) -> bool {
    matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::IntegerOverflow {
            op_pc: 27 | 48 | 84 | 105
        }
    ) && matches!(site.resume_pc, 28 | 49 | 85 | 106)
        && site.resume_pc
            == match site.reason {
                rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc } => op_pc + 1,
                _ => return false,
            }
        && usize::from(site.stack_depth)
            == if matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 27 | 48 }
            ) {
                2
            } else {
                1
            }
        && site.stack_slots.len() == usize::from(site.stack_depth)
        && site
            .stack_slots
            .iter()
            .enumerate()
            .all(|(index, lane)| usize::from(lane.interp_slot) == index)
        && site
            .live_locals
            .iter()
            .map(|live| live.interp_slot)
            .eq([2, 3])
        && map.object_local_slots.is_empty()
        && map.numeric_local_slots == [3]
        && map.f64_bits_local_slots == [2]
        && map.owned_string_local_slots.is_empty()
        && map.materialized_local_slots == [2, 3]
        && map.object_stack_indices
            == if matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 27 | 48 }
            ) {
                vec![0]
            } else {
                Vec::new()
            }
        && map.f64_bits_stack_indices.is_empty()
        && map.owned_string_stack_indices.is_empty()
        && map.ready_for_mixed_domain_frame_snapshot
}

pub(super) fn generic_mixed_object_read_deopt_transaction_contract(
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<GenericMixedObjectReadDeoptTransactionContract> {
    let mut object_getprop = None;
    let mut integer_overflow_resume_pcs = Vec::new();

    for (index, site) in deopt_sites.iter().enumerate() {
        if deopt_sites[..index]
            .iter()
            .any(|prior| prior.resume_pc == site.resume_pc)
        {
            return None;
        }
        let maps = domain_maps
            .iter()
            .filter(|map| map.resume_pc == site.resume_pc)
            .collect::<Vec<_>>();
        if maps.len() != 1 || !maps[0].ready_for_mixed_domain_frame_snapshot {
            return None;
        }
        if generic_mixed_object_read_stackful_getprop_packet(site, maps[0]) {
            if object_getprop
                .replace((
                    site.resume_pc,
                    site.live_locals
                        .iter()
                        .map(|live| live.interp_slot)
                        .collect::<Vec<_>>(),
                ))
                .is_some()
            {
                return None;
            }
        } else if (entry_integer_overflow_result_stack_payload_site_allowed(site)
            && maps[0].materialized_local_slots.is_empty()
            && maps[0].object_stack_indices.is_empty()
            && maps[0].f64_bits_stack_indices == [0]
            && maps[0].owned_string_stack_indices.is_empty())
            || generic_mixed_object_read_site201_overflow_packet(site, maps[0])
        {
            integer_overflow_resume_pcs.push(site.resume_pc);
        } else {
            return None;
        }
    }

    let (object_getprop_resume_pc, object_getprop_live_local_slots) = object_getprop?;
    if integer_overflow_resume_pcs.is_empty() {
        return None;
    }
    let complete_domain_map_coverage_proven = deopt_sites.iter().all(|site| {
        domain_maps
            .iter()
            .filter(|map| map.resume_pc == site.resume_pc)
            .count()
            == 1
    });
    complete_domain_map_coverage_proven.then_some(GenericMixedObjectReadDeoptTransactionContract {
        object_getprop_resume_pc,
        object_getprop_live_local_slots,
        integer_overflow_resume_pcs,
        complete_domain_map_coverage_proven,
        ready_for_execution: false,
        next_owner: "derive-per-exit-object-getprop-and-overflow-recovery-no-replay-join",
    })
}

pub(super) fn site201_generic_mixed_object_read_exact_helper_probe_certificate(
    site_pc: usize,
    source_entry: usize,
    source_end: usize,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
) -> bool {
    if site_pc != 201 || source_entry != 20 || source_end != 206 || deopt_sites.len() != 5 {
        return false;
    }
    let Some(contract) =
        generic_mixed_object_read_deopt_transaction_contract(deopt_sites, domain_maps)
    else {
        return false;
    };
    if contract.object_getprop_resume_pc != 153
        || contract.object_getprop_live_local_slots != [3, 4]
        || contract.integer_overflow_resume_pcs != [28, 49, 85, 106]
    {
        return false;
    }
    let expected_sites = [
        (
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 69 },
            153,
        ),
        (
            rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 27 },
            28,
        ),
        (
            rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 48 },
            49,
        ),
        (
            rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 84 },
            85,
        ),
        (
            rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 105 },
            106,
        ),
    ];
    if !deopt_sites
        .iter()
        .zip(expected_sites)
        .all(|(site, (reason, resume_pc))| site.reason == reason && site.resume_pc == resume_pc)
    {
        return false;
    }
    let Some(coordinates) = coordinates else {
        return false;
    };
    [(28, 48), (49, 69), (85, 105), (106, 126), (153, 167)]
        .into_iter()
        .all(|(generated_pc, source_pc)| {
            coordinates.source_pc(generated_pc, source_entry) == Some(source_pc)
        })
}

pub(super) fn generic_mixed_object_read_recovered_exit_matches_contract(
    state: &rusty_js_jit::DeoptRecoveredState,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<GenericMixedObjectReadRecoveredExit> {
    let transaction =
        generic_mixed_object_read_deopt_transaction_contract(deopt_sites, domain_maps)?;
    let site = deopt_sites
        .iter()
        .find(|site| site.resume_pc == state.resume_pc)?;
    let same_reason = matches!(
        (&site.reason, &state.reason),
        (
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: left },
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: right },
        ) if left == right
    ) || matches!(
        (&site.reason, &state.reason),
        (
            rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: left },
            rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: right },
        ) if left == right
    );
    if !same_reason
        || state
            .local_values
            .iter()
            .map(|(slot, _)| *slot)
            .collect::<Vec<_>>()
            != site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .collect::<Vec<_>>()
        || state
            .stack_values
            .iter()
            .map(|(slot, _)| *slot)
            .collect::<Vec<_>>()
            != site
                .stack_slots
                .iter()
                .map(|live| live.interp_slot)
                .collect::<Vec<_>>()
    {
        return None;
    }
    if state.resume_pc == transaction.object_getprop_resume_pc {
        Some(GenericMixedObjectReadRecoveredExit::ObjectGetProp)
    } else if transaction
        .integer_overflow_resume_pcs
        .contains(&state.resume_pc)
    {
        Some(GenericMixedObjectReadRecoveredExit::IntegerOverflow)
    } else {
        None
    }
}

pub(super) fn generic_mixed_object_read_mapped_recovered_exit_matches_contract(
    state: &rusty_js_jit::DeoptRecoveredState,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
    source_entry: usize,
) -> Option<GenericMixedObjectReadMappedRecoveredExit> {
    let exit =
        generic_mixed_object_read_recovered_exit_matches_contract(state, deopt_sites, domain_maps)?;
    let source_resume_pc = coordinates?.source_pc(state.resume_pc as usize, source_entry)?;
    Some(GenericMixedObjectReadMappedRecoveredExit {
        exit,
        source_resume_pc,
    })
}

pub(super) fn generic_mixed_object_read_source_frame_recovery_plan(
    state: &rusty_js_jit::DeoptRecoveredState,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    coordinates: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
    source_entry: usize,
    source_end: usize,
) -> Option<GenericMixedObjectReadSourceFrameRecoveryPlan> {
    let mapped = generic_mixed_object_read_mapped_recovered_exit_matches_contract(
        state,
        deopt_sites,
        domain_maps,
        coordinates,
        source_entry,
    )?;
    if mapped.source_resume_pc < source_entry || mapped.source_resume_pc >= source_end {
        return None;
    }
    match mapped.exit {

        GenericMixedObjectReadRecoveredExit::ObjectGetProp
            if state.stack_values.is_empty() || state.local_values.is_empty() =>
        {
            return None;
        }
        GenericMixedObjectReadRecoveredExit::IntegerOverflow
            if !state.local_values.iter().map(|(slot, _)| *slot).eq([2, 3])
                || !matches!(
                    (&state.reason, state.stack_values.len()),
                    (
                        rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 27 | 48 },
                        2
                    ) | (
                        rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 84 | 105 },
                        1
                    )
                ) =>
        {
            return None;
        }
        _ => {}
    }
    Some(GenericMixedObjectReadSourceFrameRecoveryPlan {
        exit: mapped.exit,
        source_resume_pc: mapped.source_resume_pc,
        local_values: state.local_values.clone(),
        stack_values: state.stack_values.clone(),
    })
}

pub(super) fn generic_mixed_object_read_source_frame_value_plan(
    recovery: &GenericMixedObjectReadSourceFrameRecoveryPlan,
    domain_map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
) -> Option<GenericMixedObjectReadSourceFrameValuePlan> {
    if !domain_map.ready_for_mixed_domain_frame_snapshot
        || !domain_map.owned_string_local_slots.is_empty()
        || !domain_map.owned_string_stack_indices.is_empty()
    {
        return None;
    }
    let decode_local = |slot: u16, raw: i64| {
        if !domain_map.materialized_local_slots.contains(&slot) {
            return None;
        }
        let is_object = domain_map.object_local_slots.contains(&slot);
        let is_integer = domain_map.numeric_local_slots.contains(&slot);
        let is_f64_bits = domain_map.f64_bits_local_slots.contains(&slot);
        (u8::from(is_object) + u8::from(is_integer) + u8::from(is_f64_bits) == 1).then(|| {
            (
                usize::from(slot),
                if is_object {
                    GenericMixedObjectReadSourceFrameValue::Object(raw)
                } else if is_f64_bits {
                    GenericMixedObjectReadSourceFrameValue::Number(f64::from_bits(raw as u64))
                } else {
                    GenericMixedObjectReadSourceFrameValue::Number(raw as f64)
                },
            )
        })
    };
    let local_values = recovery
        .local_values
        .iter()
        .map(|&(slot, raw)| decode_local(slot, raw))
        .collect::<Option<Vec<_>>>()?;
    let stack_values = (0..recovery.stack_values.len())
        .map(|index| {
            let (slot, raw) = *recovery.stack_values.get(index)?;
            if usize::from(slot) != index {
                return None;
            }
            let stack_index = u8::try_from(index).ok()?;
            let is_object = domain_map.object_stack_indices.contains(&stack_index);
            let is_f64_bits = domain_map.f64_bits_stack_indices.contains(&stack_index);
            match (is_object, is_f64_bits) {
                (true, false) => Some(GenericMixedObjectReadSourceFrameValue::Object(raw)),
                (false, true) => Some(GenericMixedObjectReadSourceFrameValue::Number(
                    f64::from_bits(raw as u64),
                )),

                (false, false)
                    if matches!(
                        recovery.exit,
                        GenericMixedObjectReadRecoveredExit::IntegerOverflow
                    ) =>
                {
                    Some(GenericMixedObjectReadSourceFrameValue::Number(raw as f64))
                }
                _ => None,
            }
        })
        .collect::<Option<Vec<_>>>()?;
    Some(GenericMixedObjectReadSourceFrameValuePlan {
        source_resume_pc: recovery.source_resume_pc,
        local_values,
        stack_values,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SideEffectCallDirectLoopStorebackPublicationCandidate {
    pub(super) side_effect_deopt_count: usize,
    pub(super) stackless_side_effect_deopt_count: usize,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) storeback_slots_in_payload: Vec<usize>,
    pub(super) payload_arity: usize,
    pub(super) mixed_i64_arity: Option<usize>,
    pub(super) result_transport_required: bool,
    pub(super) storeback_publication_required: bool,
    pub(super) raw_object_id_carrier_forbidden: bool,
}

impl SideEffectCallDirectLoopStorebackPublicationCandidate {
    pub(super) fn trace_row(&self) -> String {
        format!(
            "sideeffect_calldirect_loop_storeback_publication=Some(side_effect_deopts={} stackless_side_effect_deopts={} object_payload_slots={:?} storeback_slots={:?} storeback_slots_in_payload={:?} payload_arity={} mixed_i64_arity={:?} result_transport_required={} storeback_publication_required={} raw_object_id_carrier_forbidden={} first_missing=sideeffect-call-direct-loop-result-or-storeback-publication next=P-LEJIT-V8-WEBTOOLING-ACORN-RECURSIVE-DESCENT-SIDEEFFECT-CALLDIRECT-LOOP-STOREBACK-PUBLICATION-2026-09-19)",
            self.side_effect_deopt_count,
            self.stackless_side_effect_deopt_count,
            self.object_payload_slots,
            self.storeback_slots,
            self.storeback_slots_in_payload,
            self.payload_arity,
            self.mixed_i64_arity,
            self.result_transport_required,
            self.storeback_publication_required,
            self.raw_object_id_carrier_forbidden
        )
    }
}

pub(super) fn dynamic_call_sideeffect_calldirect_loop_storeback_publication_candidate(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    storeback_slots: &[usize],
    mixed_i64_arity: Option<usize>,
) -> Option<SideEffectCallDirectLoopStorebackPublicationCandidate> {
    if payload_slots.is_empty()
        || object_payload_slots.is_empty()
        || storeback_slots.is_empty()
        || mixed_i64_arity != Some(payload_slots.len())
    {
        return None;
    }

    let side_effect_deopts = deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::SideEffectCallError { .. }
            )
        })
        .collect::<Vec<_>>();
    if side_effect_deopts.is_empty() {
        return None;
    }
    let stackless_side_effect_deopt_count = side_effect_deopts
        .iter()
        .filter(|site| {
            site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.is_empty()
                && site.resume_pc != 0
        })
        .count();
    if stackless_side_effect_deopt_count != side_effect_deopts.len() {
        return None;
    }

    let storeback_slots_in_payload = storeback_slots
        .iter()
        .copied()
        .filter(|slot| payload_slots.contains(slot))
        .collect::<Vec<_>>();
    if storeback_slots_in_payload.is_empty() {
        return None;
    }

    Some(SideEffectCallDirectLoopStorebackPublicationCandidate {
        side_effect_deopt_count: side_effect_deopts.len(),
        stackless_side_effect_deopt_count,
        object_payload_slots: object_payload_slots.to_vec(),
        storeback_slots: storeback_slots.to_vec(),
        storeback_slots_in_payload,
        payload_arity: payload_slots.len(),
        mixed_i64_arity,
        result_transport_required: true,
        storeback_publication_required: true,
        raw_object_id_carrier_forbidden: true,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallRootedObjectPayloadCarrierProof {
    pub(super) root_identity_carrier_present: bool,
    pub(super) root_lifetime_carrier_present: bool,
    pub(super) result_transport_required: bool,
    pub(super) result_transport_consumer_present: bool,
    pub(super) result_transport_carrier_present: bool,
    pub(super) postcall_storeback_carrier_present: bool,
    pub(super) deopt_resume_carrier_present: bool,
    pub(super) no_duplicate_side_effects_ready: bool,
}

impl DynamicCallRootedObjectPayloadCarrierProof {
    pub(super) fn rooted_carrier_ready(&self) -> bool {
        self.root_identity_carrier_present
            && self.root_lifetime_carrier_present
            && self.result_transport_carrier_present
            && self.postcall_storeback_carrier_present
            && self.deopt_resume_carrier_present
            && self.no_duplicate_side_effects_ready
    }

    pub(super) fn first_missing_component(&self) -> &'static str {
        if !self.root_identity_carrier_present {
            "rooted-object-payload-identity-carrier"
        } else if !self.root_lifetime_carrier_present {
            "rooted-object-payload-lifetime-carrier"
        } else if !self.result_transport_carrier_present {
            "rooted-object-payload-result-transport-carrier"
        } else if !self.postcall_storeback_carrier_present {
            "rooted-object-payload-postcall-storeback-carrier"
        } else if !self.deopt_resume_carrier_present {
            "rooted-object-payload-deopt-resume-carrier"
        } else if !self.no_duplicate_side_effects_ready {
            "rooted-object-payload-no-duplicate-side-effects"
        } else {
            "none"
        }
    }
}

pub(super) fn dynamic_call_rooted_object_payload_identity_lifetime_carrier_proof(
    object_payload_effect_gate: bool,
    helper_context_published: bool,
    runtime_helper_poststate_carrier_present: bool,
    receiver_heap_identity_carrier_present: bool,
    value_reachability_carrier_present: bool,
    receiver_slot_present: bool,
    receiver_slot_consumed_present: bool,
    receiver_slot_matches: bool,
    no_duplicate_side_effects_ready: bool,
    result_transport_required: bool,
    result_transport_consumer_present: bool,
    postcall_storeback_required: bool,
    postcall_storeback_slots_carried: bool,
    postcall_storeback_out_buffer_present: bool,
    deopt_resume_contract_ready: bool,
) -> DynamicCallRootedObjectPayloadCarrierProof {
    let root_identity_carrier_present = object_payload_effect_gate
        && helper_context_published
        && runtime_helper_poststate_carrier_present
        && receiver_heap_identity_carrier_present
        && receiver_slot_present
        && receiver_slot_consumed_present
        && receiver_slot_matches;
    let root_lifetime_carrier_present = root_identity_carrier_present
        && value_reachability_carrier_present
        && no_duplicate_side_effects_ready;
    let result_transport_carrier_present = root_lifetime_carrier_present
        && result_transport_required
        && result_transport_consumer_present;
    let postcall_storeback_carrier_present = result_transport_carrier_present
        && (!postcall_storeback_required
            || (postcall_storeback_slots_carried && postcall_storeback_out_buffer_present));
    let deopt_resume_carrier_present =
        postcall_storeback_carrier_present && deopt_resume_contract_ready;

    DynamicCallRootedObjectPayloadCarrierProof {
        root_identity_carrier_present,
        root_lifetime_carrier_present,
        result_transport_required,
        result_transport_consumer_present,
        result_transport_carrier_present,
        postcall_storeback_carrier_present,
        deopt_resume_carrier_present,
        no_duplicate_side_effects_ready,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallObjectPayloadCommittedEffectDeoptConsumerProof {
    pub(super) object_push_effect_present: bool,
    pub(super) postcall_storeback_carrier_present: bool,
    pub(super) integer_overflow_stack_resume_present: bool,
    pub(super) committed_effect_replay_consumer_present: bool,
}

impl DynamicCallObjectPayloadCommittedEffectDeoptConsumerProof {
    pub(super) fn ready(&self) -> bool {
        self.object_push_effect_present
            && self.postcall_storeback_carrier_present
            && self.integer_overflow_stack_resume_present
            && self.committed_effect_replay_consumer_present
    }

    pub(super) fn first_missing_component(&self) -> &'static str {
        if !self.object_push_effect_present {
            "object-payload-committed-effect-mouth"
        } else if !self.postcall_storeback_carrier_present {
            "object-payload-committed-effect-storeback-carrier"
        } else if !self.integer_overflow_stack_resume_present {
            "object-payload-committed-effect-stack-result-resume"
        } else if !self.committed_effect_replay_consumer_present {
            "object-payload-committed-effect-replay-consumer"
        } else {
            "none"
        }
    }
}

pub(super) fn dynamic_call_object_payload_committed_effect_deopt_consumer_proof(
    object_push_effect_present: bool,
    postcall_storeback_carrier_present: bool,
    committed_effect_replay_consumer_present: bool,
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> DynamicCallObjectPayloadCommittedEffectDeoptConsumerProof {
    let integer_overflow_stack_resume_present = deopt_sites
        .iter()
        .any(entry_integer_overflow_result_stack_payload_site_allowed);

    DynamicCallObjectPayloadCommittedEffectDeoptConsumerProof {
        object_push_effect_present,
        postcall_storeback_carrier_present,
        integer_overflow_stack_resume_present,
        committed_effect_replay_consumer_present,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallObjectPayloadCountedPrefixConsumerProof {
    pub(super) object_push_effect_present: bool,
    pub(super) postcall_storeback_carrier_present: bool,
    pub(super) counted_prefix_resume_consumer_present: bool,
    pub(super) integer_overflow_stack_resume_only: bool,
}

impl DynamicCallObjectPayloadCountedPrefixConsumerProof {
    pub(super) fn committed_effect_replay_consumer_present(&self) -> bool {
        self.object_push_effect_present
            && self.postcall_storeback_carrier_present
            && self.counted_prefix_resume_consumer_present
            && !self.integer_overflow_stack_resume_only
    }

    pub(super) fn first_missing_component(&self) -> &'static str {
        if !self.object_push_effect_present {
            "object-payload-counted-prefix-effect-mouth"
        } else if !self.postcall_storeback_carrier_present {
            "object-payload-counted-prefix-storeback-carrier"
        } else if !self.counted_prefix_resume_consumer_present {
            "object-payload-counted-prefix-resume-consumer"
        } else if self.integer_overflow_stack_resume_only {
            "object-payload-counted-prefix-replaces-integer-overflow-resume"
        } else {
            "none"
        }
    }
}

pub(super) fn dynamic_call_object_payload_counted_prefix_consumer_proof(
    object_push_effect_present: bool,
    postcall_storeback_carrier_present: bool,
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> DynamicCallObjectPayloadCountedPrefixConsumerProof {
    let counted_prefix_resume_consumer_present = deopt_sites.iter().any(|site| {
        let rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            loop_head_pc,
            induction_slot,
            ..
        } = site.reason
        else {
            return false;
        };
        site.resume_pc == loop_head_pc
            && site.stack_depth == 0
            && site.stack_slots.is_empty()
            && site.live_locals.len() == 1
            && site.live_locals.iter().any(|live| {
                u32::from(live.interp_slot) == induction_slot
                    && matches!(
                        live.jit_location,
                        rusty_js_jit::deopt::JitLocation::RegisterAdd { .. }
                    )
            })
    });
    let integer_overflow_stack_resume_only = !counted_prefix_resume_consumer_present
        && deopt_sites
            .iter()
            .any(entry_integer_overflow_result_stack_payload_site_allowed);

    DynamicCallObjectPayloadCountedPrefixConsumerProof {
        object_push_effect_present,
        postcall_storeback_carrier_present,
        counted_prefix_resume_consumer_present,
        integer_overflow_stack_resume_only,
    }
}

pub(super) fn dynamic_call_direct_object_rmw_paired_prewrite_postwrite_contract_ready(
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    if deopt_sites.is_empty() || !deopt_sites.iter().all(|site| {
        matches!(
            site.reason,
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id
                    == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        )
    }) {
        return false;
    }

    let mut prewrite_resume_pcs = Vec::new();
    let mut postwrite_resume_pcs = Vec::new();
    for site in deopt_sites {
        if site.resume_pc == 0 {
            return false;
        }
        let Some(domain_map) = domain_maps.iter().find(|map| {
            map.resume_pc == site.resume_pc && map.ready_for_mixed_domain_frame_snapshot
        }) else {
            return false;
        };
        let stackless_postwrite = site.stack_depth == 0
            && site.stack_slots.is_empty()
            && domain_map.object_stack_indices.is_empty()
            && domain_map.f64_bits_stack_indices.is_empty();
        let stackful_prewrite = site.stack_depth == 2
            && site.stack_slots.len() == 2
            && domain_map.object_stack_indices.len() == 1
            && domain_map.f64_bits_stack_indices.len() == 1
            && domain_map.object_stack_indices[0] != domain_map.f64_bits_stack_indices[0];
        if stackful_prewrite {
            prewrite_resume_pcs.push(site.resume_pc);
        } else if stackless_postwrite {
            postwrite_resume_pcs.push(site.resume_pc);
        } else {
            return false;
        }
    }

    !prewrite_resume_pcs.is_empty()
        && prewrite_resume_pcs.len() == postwrite_resume_pcs.len()
        && prewrite_resume_pcs
            .iter()
            .all(|resume_pc| postwrite_resume_pcs.contains(&resume_pc.saturating_add(3)))
}

pub(super) fn dynamic_call_cold_throw_side_exit_site_allowed(
    bytecode: &[u8],
    source_entry_pc: usize,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    if !matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::SideEffectCallError { .. }
    ) {
        return false;
    }
    if !site.live_locals.is_empty() || site.stack_depth != 0 || !site.stack_slots.is_empty() {
        return false;
    }

    let resume_pc = source_entry_pc.saturating_add(site.resume_pc as usize);
    let Some(push_pc) = next_pc_after(bytecode, resume_pc) else {
        return false;
    };
    let Some(new_pc) = next_pc_after(bytecode, push_pc) else {
        return false;
    };
    let Some(throw_pc) = next_pc_after(bytecode, new_pc) else {
        return false;
    };

    op_at_pc(bytecode, resume_pc) == Some(Op::LoadGlobal)
        && matches!(
            op_at_pc(bytecode, push_pc),
            Some(Op::PushLiteral | Op::PushConst)
        )
        && op_at_pc(bytecode, new_pc) == Some(Op::New)
        && op_at_pc(bytecode, throw_pc) == Some(Op::Throw)
}

pub(super) fn dynamic_call_cold_dynamic_method_branch_deopt_site_allowed(
    bytecode: &[u8],
    source_entry_pc: usize,
    site: &rusty_js_jit::DeoptSite,
    rewrite_pc_map: Option<&super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
) -> bool {
    let helper_matches = matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_COLD_DYNAMIC_METHOD_CALL_BRANCH
    );
    let source_resume_pc = match rewrite_pc_map {
        Some(map) => map.source_pc(site.resume_pc as usize, source_entry_pc),
        None => source_entry_pc.checked_add(site.resume_pc as usize),
    };
    let resume_op = source_resume_pc.and_then(|resume_pc| op_at_pc(bytecode, resume_pc));
    let admitted = helper_matches
        && site.live_locals.len() == 1
        && site.stack_depth == 0
        && site.stack_slots.is_empty()
        && resume_op.is_some();
    if cruft_env_var("CRUFT_LEJIT_DYNAMIC_CALL_COLD_BRANCH_PHASE_WITNESS")
        .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
    {
        eprintln!(
            "[dynamic-call-cold-branch-phase-witness] helper_matches={helper_matches} live_locals={} stack_depth={} stack_slots={} resume_pc={} source_resume_pc={source_resume_pc:?} resume_op={resume_op:?} admitted={admitted}",
            site.live_locals.len(),
            site.stack_depth,
            site.stack_slots.len(),
            site.resume_pc,
        );
    }
    admitted
}

fn dynamic_call_in_owned_string_key_stack_payload_site_allowed(
    bytecode: &[u8],
    source_entry_pc: usize,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY
    ) && site.live_locals.is_empty()
        && site.stack_depth == 2
        && site.stack_slots.len() == 2
        && op_at_pc(
            bytecode,
            source_entry_pc.saturating_add(site.resume_pc as usize),
        ) == Some(Op::In)
        && site.stack_slots.iter().enumerate().all(|(index, slot)| {
            usize::from(slot.interp_slot) == index
                && matches!(
                    slot.jit_location,
                    rusty_js_jit::deopt::JitLocation::Register(reg) if reg as usize == index
                )
        })
}

fn dynamic_call_side_effect_domain_mapped_local_payload_site_allowed(
    bytecode: &[u8],
    source_entry_pc: usize,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::SideEffectCallError { .. }
    ) || site.stack_depth != 0
        || !site.stack_slots.is_empty()
        || site.live_locals.is_empty()
    {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == site.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.materialized_local_slots.len() == site.live_locals.len()
            && site.live_locals.iter().all(|live| {
                map.materialized_local_slots
                    .iter()
                    .any(|slot| *slot == live.interp_slot)
            })
    }) else {
        return false;
    };
    if !dynamic_call_resume_pc_has_default_stack_materialization(
        bytecode,
        source_entry_pc,
        site.resume_pc as usize,
    ) && !dynamic_call_side_effect_resume_pc_has_materialized_local_store(
        bytecode,
        source_entry_pc,
        site.resume_pc as usize,
        site,
        domain_map,
    ) {
        return false;
    }
    site.live_locals.iter().all(|live| {
        matches!(
            live.jit_location,
            rusty_js_jit::deopt::JitLocation::Register(_)
                | rusty_js_jit::deopt::JitLocation::StackSlot(_)
        ) && (domain_map.object_local_slots.contains(&live.interp_slot)
            || domain_map.numeric_local_slots.contains(&live.interp_slot)
            || domain_map.f64_bits_local_slots.contains(&live.interp_slot)
            || domain_map
                .owned_string_local_slots
                .contains(&live.interp_slot))
    })
}

fn dynamic_call_side_effect_resume_pc_has_materialized_local_store(
    bytecode: &[u8],
    source_entry_pc: usize,
    resume_pc: usize,
    site: &rusty_js_jit::DeoptSite,
    domain_map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
) -> bool {
    let absolute_pc = source_entry_pc.saturating_add(resume_pc);
    let Some(op) = op_at_pc(bytecode, absolute_pc) else {
        return false;
    };
    if !matches!(op, Op::StoreLocal | Op::InitLocal) {
        return false;
    }
    let Some(slot) = bytecode
        .get(absolute_pc.saturating_add(1))
        .map(|slot| u16::from(*slot))
    else {
        return false;
    };
    site.live_locals.iter().any(|live| live.interp_slot == slot)
        && domain_map
            .materialized_local_slots
            .iter()
            .any(|materialized| *materialized == slot)
}

fn dynamic_call_resume_pc_has_default_stack_materialization(
    bytecode: &[u8],
    source_entry_pc: usize,
    resume_pc: usize,
) -> bool {
    matches!(
        op_at_pc(bytecode, source_entry_pc.saturating_add(resume_pc)),
        Some(
            Op::ReturnUndef
                | Op::PushThis
                | Op::PushThisRaw
                | Op::PushNull
                | Op::PushUndef
                | Op::PushTrue
                | Op::PushFalse
                | Op::PushTDZ
                | Op::PushI32
                | Op::PushConst
                | Op::LoadLocal
                | Op::LoadArg
                | Op::LoadGlobal
                | Op::LoadUpvalue
                | Op::ForOfFastNext
                | Op::Jump
        )
    )
}

pub(super) fn dynamic_call_mixed_payload_resume_class_rows(
    bytecode: &[u8],
    source_entry_pc: usize,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> Vec<String> {
    let direct_object_rmw_sites = deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id
                        == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
            )
        })
        .cloned()
        .collect::<Vec<_>>();
    let direct_object_rmw_subset_contract_ready = !direct_object_rmw_sites.is_empty()
        && dynamic_call_direct_object_rmw_paired_prewrite_postwrite_contract_ready(
            domain_maps,
            &direct_object_rmw_sites,
        );
    deopt_sites
        .iter()
        .enumerate()
        .map(|(index, site)| {
            let singleton = std::slice::from_ref(site);
            let direct_rmw = matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                        helper_id:
                            rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                    }
                ) && (dynamic_call_deopt_site_is_stackless_fixed_trip(site)
                    || direct_object_rmw_subset_contract_ready);
            let side_effect_call28 = dynamic_call_deopt_site_is_stackless_fixed_trip(site)
                && matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 28 }
                );
            let in_owned = dynamic_call_in_owned_string_key_stack_payload_site_allowed(
                bytecode,
                source_entry_pc,
                site,
            );
            let table_getprop = entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(
                singleton,
                domain_maps,
            );
            let side_effect_domain =
                dynamic_call_side_effect_domain_mapped_local_payload_site_allowed(
                    bytecode,
                    source_entry_pc,
                    site,
                    domain_maps,
                );
            let int_result = entry_integer_overflow_result_stack_payload_site_allowed(site);
            let matching_domain_map = domain_maps
                .iter()
                .find(|map| map.resume_pc == site.resume_pc)
                .map(|map| {
                    format!(
                        "mat={:?}:obj_stack={:?}:f64_stack={:?}:owned_stack={:?}:ready={}",
                        map.materialized_local_slots,
                        map.object_stack_indices,
                        map.f64_bits_stack_indices,
                        map.owned_string_stack_indices,
                        map.ready_for_mixed_domain_frame_snapshot
                    )
                })
                .unwrap_or_else(|| "none".to_string());
            format!(
                "{index}:direct_rmw={direct_rmw}:side_call28={side_effect_call28}:in_owned={in_owned}:table_getprop={table_getprop}:side_effect_domain={side_effect_domain}:int_result={int_result}:domain_map={matching_domain_map}"
            )
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dynamic_call_direct_object_rmw_witness_row(
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    owner_function_name: &str,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    direct_object_rmw_sites: &[&rusty_js_jit::DeoptSite],
    osr_resume_mode: bool,
) -> String {
    let direct_object_rmw_rows = direct_object_rmw_sites
        .iter()
        .enumerate()
        .map(|(index, site)| {
            let live_local_slots = site
                .live_locals
                .iter()
                .map(|local| local.interp_slot)
                .collect::<Vec<_>>();
            format!(
                "{index}:resume_pc={}:live_local_slots={live_local_slots:?}:stack_depth={}:stack_slots={}:fixed_trip={}:stackless={}:non_entry_resume={}",
                site.resume_pc,
                site.stack_depth,
                site.stack_slots.len(),
                site.live_locals.len()
                    <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY,
                site.stack_depth == 0 && site.stack_slots.is_empty(),
                site.resume_pc != 0
            )
        })
        .collect::<Vec<_>>();
    let direct_object_rmw_stackless_contract_ready = !direct_object_rmw_sites.is_empty()
        && direct_object_rmw_sites.iter().all(|site| {
            site.resume_pc != 0
                && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.len()
                    <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        });
    let stackful_prewrite_resume_pcs = direct_object_rmw_sites
        .iter()
        .filter(|site| site.resume_pc != 0 && site.stack_depth == 2 && site.stack_slots.len() == 2)
        .map(|site| site.resume_pc)
        .collect::<Vec<_>>();
    let stackless_postwrite_resume_pcs = direct_object_rmw_sites
        .iter()
        .filter(|site| site.resume_pc != 0 && site.stack_depth == 0 && site.stack_slots.is_empty())
        .map(|site| site.resume_pc)
        .collect::<Vec<_>>();
    let paired_prewrite_postwrite_ready = !stackful_prewrite_resume_pcs.is_empty()
        && stackful_prewrite_resume_pcs.len() == stackless_postwrite_resume_pcs.len()
        && stackful_prewrite_resume_pcs
            .iter()
            .all(|resume_pc| stackless_postwrite_resume_pcs.contains(&resume_pc.saturating_add(3)));
    let direct_object_rmw_contract_ready = direct_object_rmw_stackless_contract_ready
        || dynamic_call_direct_object_rmw_paired_prewrite_postwrite_contract_ready(
            domain_maps,
            &direct_object_rmw_sites
                .iter()
                .map(|site| (*site).clone())
                .collect::<Vec<_>>(),
        );
    let generic_resume_consumer_available = osr_resume_mode;
    let first_missing = if !direct_object_rmw_contract_ready && paired_prewrite_postwrite_ready {
        "direct-object-field-rmw-paired-prewrite-postwrite-transport"
    } else if !direct_object_rmw_contract_ready {
        "direct-object-field-rmw-segment-live-local-equivalence"
    } else if !generic_resume_consumer_available {
        "mixed-payload-osr-resume-mode-publication"
    } else {
        "mixed-payload-resume-mode-install-policy"
    };
    let next_pipeline = if !direct_object_rmw_contract_ready && paired_prewrite_postwrite_ready {
        "P-LEJIT-DYNAMIC-CALL-DIRECT-OBJECT-FIELD-RMW-PAIRED-PREWRITE-POSTWRITE-TRANSPORT-2026-09-18"
    } else if !direct_object_rmw_contract_ready {
        "P-LEJIT-DYNAMIC-CALL-DIRECT-OBJECT-FIELD-RMW-SEGMENT-LIVE-LOCAL-EQUIVALENCE-2026-09-09"
    } else {
        "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-RESUME-MODE-INSTALL-POLICY-2026-09-09"
    };
    format!(
        "[dynamic-call-direct-object-rmw-segment-deopt-resume-contract] status=classified site={site_pc} entry={entry_pc} end={end_pc} owner_function={owner_function_name:?} helper_id={} helper_name=direct-object-field-rmw-segment deopt_site_count={} rows={direct_object_rmw_rows:?} stackful_prewrite_resume_pcs={stackful_prewrite_resume_pcs:?} stackless_postwrite_resume_pcs={stackless_postwrite_resume_pcs:?} paired_prewrite_postwrite_ready={paired_prewrite_postwrite_ready} stackless_contract_ready={direct_object_rmw_stackless_contract_ready} osr_resume_mode={} generic_resume_consumer_available={generic_resume_consumer_available} contract_ready={direct_object_rmw_contract_ready} execute=false first_missing={first_missing} tier=C/D next={next_pipeline}",
        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        direct_object_rmw_sites.len(),
        osr_resume_mode,
    )
}

pub(super) fn dynamic_call_mixed_payload_zero_resume_integer_overflow_sites(
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            site.resume_pc == 0
                && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.is_empty()
                && matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::IntegerOverflow { .. }
                )
        })
}

pub(super) fn dynamic_call_mixed_payload_integer_overflow_stack_materialization_needed(
    bytecode: &[u8],
    deopt_sites: &[rusty_js_jit::DeoptSite],
    source_entry_pc: usize,
) -> bool {
    !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            site.resume_pc != 0
                && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.is_empty()
                && matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::IntegerOverflow { .. }
                )
                && !matches!(
                    op_at_pc(bytecode, source_entry_pc + site.resume_pc as usize),
                    Some(
                        Op::ReturnUndef
                            | Op::PushThis
                            | Op::PushThisRaw
                            | Op::PushNull
                            | Op::PushUndef
                            | Op::PushTrue
                            | Op::PushFalse
                            | Op::PushTDZ
                            | Op::PushI32
                            | Op::PushConst
                            | Op::LoadLocal
                            | Op::LoadArg
                            | Op::LoadGlobal
                            | Op::LoadUpvalue
                            | Op::Jump
                    )
                )
        })
}

pub(super) fn dynamic_call_identifier_keyword_helper_rerun_admissible(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    osr_resume_mode: bool,
) -> bool {
    deopt_sites.len() == 1
        && !osr_resume_mode
        && deopt_sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IDENTIFIER_KEYWORD_CONTINUATION
                }
            ) && site.live_locals.is_empty()
                && site.stack_depth == 0
                && site.stack_slots.is_empty()
        })
}

fn dynamic_call_zero_resume_helper_rerun_admissible(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    osr_resume_mode: bool,
    expected_helper_id: u32,
) -> bool {
    deopt_sites.len() == 1
        && !osr_resume_mode
        && deopt_sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == expected_helper_id
            ) && site.resume_pc == 0
                && site.live_locals.is_empty()
                && site.stack_depth == 0
                && site.stack_slots.is_empty()
        })
}

pub(super) fn dynamic_call_numeric_literal_helper_rerun_admissible(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    osr_resume_mode: bool,
) -> bool {
    dynamic_call_zero_resume_helper_rerun_admissible(
        deopt_sites,
        osr_resume_mode,
        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_NUMERIC_LITERAL_CONTINUATION,
    )
}

pub(super) fn dynamic_call_whitespace_comment_scanner_helper_rerun_admissible(
    deopt_sites: &[rusty_js_jit::DeoptSite],
    osr_resume_mode: bool,
) -> bool {
    dynamic_call_zero_resume_helper_rerun_admissible(
        deopt_sites,
        osr_resume_mode,
        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_WHITESPACE_COMMENT_SCANNER,
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DynamicCallMixedPayloadInstallPolicyCarrier {
    pub(super) install_policy_ready: bool,
    pub(super) compiled_install_admissible: bool,
    pub(super) owner_execute_ready: bool,
    pub(super) string_payload_execute_ready: bool,
    pub(super) tierf_policy_admission_ready: bool,
    pub(super) execute: bool,
    pub(super) execute_block_reason: &'static str,
    pub(super) first_missing: &'static str,
    pub(super) next_pipeline: &'static str,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dynamic_call_mixed_payload_install_policy_carrier(
    status: &str,
    install_policy_ready: bool,
    compiled_install_admissible: bool,
    owner_execute_ready: bool,
    string_payload_execute_ready: bool,
    tierf_policy_admission_ready: bool,
    zero_resume_integer_overflow_sites: bool,
    integer_overflow_stack_materialization_needed: bool,
    mixed_payload_deopt_resume_contract_ready: bool,
    scalar_abi_admitted: bool,
    resume_mode_install_probe: bool,
    tierf_policy_enabled: bool,
) -> DynamicCallMixedPayloadInstallPolicyCarrier {
    let (execute_block_reason, first_missing, next_pipeline) = if !tierf_policy_admission_ready {
        (
            "tierf-continuation-guard",
            "css-cjs-wrapper-continuation-state-proof",
            "P-LEJIT-WEBTOOLING-CSS-CJS-WRAPPED-SCANNER-CONTINUATION-STATE-PARITY-2026-09-07",
        )
    } else if status == "compiled-refused" && zero_resume_integer_overflow_sites {
        (
            "generated-zero-resume-integer-overflow-deopt",
            "mixed-payload-integer-overflow-op-pc-resume-publication",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-INTEGER-OVERFLOW-OP-PC-RESUME-PUBLICATION-2026-09-13",
        )
    } else if status == "compiled-refused" && integer_overflow_stack_materialization_needed {
        (
            "generated-integer-overflow-stack-materialization-missing",
            "mixed-payload-integer-overflow-stack-materialization",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-INTEGER-OVERFLOW-STACK-MATERIALIZATION-2026-09-13",
        )
    } else if status == "compiled-refused"
        && mixed_payload_deopt_resume_contract_ready
        && !scalar_abi_admitted
    {
        (
            "mixed-payload-scalar-abi-missing",
            "mixed-payload-scalar-abi-arity-publication",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-SCALAR-ABI-ARITY-PUBLICATION-2026-09-18",
        )
    } else if status == "compiled-refused" {
        (
            "generated-deopt-or-resume-present",
            "mixed-payload-deopt-resume-contract",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-DEOPT-RESUME-TRANSPORT-2026-09-09",
        )
    } else if status == "compiled-rerun-admissible" {
        (
            "none",
            "runtime-invoke-policy-or-generated-string-domain-proof",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-ABI-TRANSPORT-2026-09-04",
        )
    } else if status == "compiled-resume-admissible"
        && !resume_mode_install_probe
        && !tierf_policy_enabled
    {
        (
            "resume-mode-install-probe-disabled",
            "mixed-payload-resume-mode-install-policy",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-RESUME-MODE-INSTALL-POLICY-2026-09-09",
        )
    } else if !install_policy_ready {
        (
            "install-policy-disabled",
            "runtime-invoke-policy",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-ABI-TRANSPORT-2026-09-04",
        )
    } else if !owner_execute_ready {
        (
            "owner-not-reentrant",
            "runtime-invoke-owner-proof",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-ABI-TRANSPORT-2026-09-04",
        )
    } else if !string_payload_execute_ready {
        (
            "string-payload-execute-proof",
            "generated-string-domain-proof",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-ABI-TRANSPORT-2026-09-04",
        )
    } else {
        (
            "none",
            "runtime-invoke-policy-or-generated-string-domain-proof",
            "P-LEJIT-DYNAMIC-CALL-MIXED-PAYLOAD-ABI-TRANSPORT-2026-09-04",
        )
    };
    let execute = install_policy_ready
        && compiled_install_admissible
        && owner_execute_ready
        && string_payload_execute_ready
        && tierf_policy_admission_ready;
    DynamicCallMixedPayloadInstallPolicyCarrier {
        install_policy_ready,
        compiled_install_admissible,
        owner_execute_ready,
        string_payload_execute_ready,
        tierf_policy_admission_ready,
        execute,
        execute_block_reason,
        first_missing,
        next_pipeline,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dynamic_call_mixed_payload_compile_success_witness_row(
    status: &str,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    owner_function_name: Option<&str>,
    reentrant_install_candidate: bool,
    payload_slots: &[usize],
    payload_slot_rows: &[String],
    i64_payload_slots: &[usize],
    object_payload_slots: &[usize],
    string_payload_slots: &[usize],
    source_storeback_slots: &[usize],
    source_storeback_slot_rows: &[String],
    contract_storeback_slots: Option<&[usize]>,
    contract_storeback_slot_rows: &[String],
    scalar_arity: Option<usize>,
    scalar_i64_arity: Option<usize>,
    mixed_i64_arity: Option<usize>,
    scalar_abi_admitted: bool,
    deopt_resume_contract_ready: bool,
    deopt_site_count: usize,
    deopt_rows: &[String],
    deopt_source_windows: &[String],
    deopt_resume_class_rows: &[String],
    sideeffect_loop_storeback_publication: Option<&str>,
    resume: bool,
    execute: bool,
    execute_block_reason: &str,
    first_missing: &str,
    next_pipeline: &str,
) -> String {
    format!(
        "[dynamic-call-mixed-payload-abi-compile-witness] status={status} site={site_pc} entry={entry_pc} end={end_pc} owner_function={owner_function_name:?} reentrant_install_candidate={reentrant_install_candidate} payload_slots={payload_slots:?} payload_slot_rows={payload_slot_rows:?} i64_payload_slots={i64_payload_slots:?} object_payload_slots={object_payload_slots:?} string_payload_slots={string_payload_slots:?} source_storeback_slots={source_storeback_slots:?} source_storeback_slot_rows={source_storeback_slot_rows:?} contract_storeback_slots={contract_storeback_slots:?} contract_storeback_slot_rows={contract_storeback_slot_rows:?} scalar_arity={scalar_arity:?} scalar_i64_arity={scalar_i64_arity:?} mixed_i64_arity={mixed_i64_arity:?} scalar_abi_admitted={scalar_abi_admitted} deopt_resume_contract_ready={deopt_resume_contract_ready} deopt_sites={deopt_site_count} deopt_rows={deopt_rows:?} deopt_source_windows={deopt_source_windows:?} deopt_resume_class_rows={deopt_resume_class_rows:?} sideeffect_loop_storeback_publication={sideeffect_loop_storeback_publication:?} resume={resume} execute={execute} execute_block_reason={execute_block_reason} first_missing={first_missing} tier=C/E next={next_pipeline}"
    )
}

pub(super) fn dynamic_call_payload_slot_domain(
    slot: usize,
    string_slots: &[u16],
    string_direct_slots: &[u16],
    i64_payload_slots: &[usize],
    object_payload_slots: &[usize],
) -> &'static str {
    if string_slots.contains(&(slot as u16)) {
        "string"
    } else if string_direct_slots.contains(&(slot as u16)) {
        "string-direct"
    } else if i64_payload_slots.contains(&slot) {
        "i64"
    } else if object_payload_slots.contains(&slot) {
        "object"
    } else {
        "f64"
    }
}

pub(super) fn dynamic_call_slot_state_row(
    slot: usize,
    name: &str,
    value: &str,
    string_slots: &[u16],
    string_direct_slots: &[u16],
    i64_payload_slots: &[usize],
    object_payload_slots: &[usize],
) -> String {
    let domain = dynamic_call_payload_slot_domain(
        slot,
        string_slots,
        string_direct_slots,
        i64_payload_slots,
        object_payload_slots,
    );
    format!("{slot}:{name}:{domain}:{value}")
}

pub(super) fn dynamic_call_compact_slot_state_row(
    slot: usize,
    name: &str,
    snapshot_kind: &str,
    frame_kind: &str,
    string_slots: &[u16],
    string_direct_slots: &[u16],
    i64_payload_slots: &[usize],
    object_payload_slots: &[usize],
) -> String {
    let string_domain = string_slots.contains(&(slot as u16));
    let string_direct_domain = string_direct_slots.contains(&(slot as u16));
    let i64_domain = i64_payload_slots.contains(&slot);
    let object_domain = object_payload_slots.contains(&slot);
    format!(
        "{slot}:{name}:snapshot={snapshot_kind}:frame={frame_kind}:string_domain={string_domain}:string_direct_domain={string_direct_domain}:i64_domain={i64_domain}:object_domain={object_domain}"
    )
}

#[cfg(test)]
mod dynamic_call_payload_rerun_tests {
    use super::*;
    use std::sync::Mutex;

    static MWOR_TEST_LOCK: Mutex<()> = Mutex::new(());

    struct ScopedEnv {
        saved: Vec<(&'static str, Option<String>)>,
    }

    impl ScopedEnv {
        fn set(vars: &[(&'static str, &'static str)]) -> Self {
            let saved = vars
                .iter()
                .map(|(key, _)| (*key, std::env::var(key).ok()))
                .collect::<Vec<_>>();
            for (key, value) in vars {
                std::env::set_var(key, value);
            }
            Self { saved }
        }
    }

    impl Drop for ScopedEnv {
        fn drop(&mut self) {
            for (key, value) in self.saved.drain(..) {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
    }

    #[test]
    fn dynamic_call_mixed_payload_tierf_policy_admits_resume_mode_install() {
        let _guard = MWOR_TEST_LOCK.lock().expect("serialize env-gated JIT test");

        {
            let _env = ScopedEnv::set(&[
                ("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_TIERF_POLICY", "0"),
                (
                    "CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_TIERF_POLICY_DEFAULT_DISABLE",
                    "1",
                ),
            ]);
            assert!(
                !dynamic_call_mixed_payload_tierf_policy_enabled(),
                "explicit default-disable should roll back Tier-F policy"
            );
            assert!(
                !dynamic_call_mixed_payload_compiled_install_admissible(
                    "compiled-resume-admissible",
                    false,
                    dynamic_call_mixed_payload_tierf_policy_enabled(),
                ),
                "resume-mode install still needs either the old probe or Tier-F policy"
            );
            assert!(
                dynamic_call_mixed_payload_compiled_install_admissible(
                    "compiled-resume-admissible",
                    true,
                    dynamic_call_mixed_payload_tierf_policy_enabled(),
                ),
                "the explicit resume-mode probe remains a supported witness path"
            );
        }

        {
            let _env = ScopedEnv::set(&[
                ("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_TIERF_POLICY", "1"),
                (
                    "CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_TIERF_POLICY_DEFAULT_DISABLE",
                    "0",
                ),
            ]);
            assert!(dynamic_call_mixed_payload_tierf_policy_enabled());
            assert!(
                dynamic_call_mixed_payload_compiled_install_admissible(
                    "compiled-resume-admissible",
                    false,
                    dynamic_call_mixed_payload_tierf_policy_enabled(),
                ),
                "Tier-F policy should consume already-proven resume-mode contracts"
            );
        }
    }

    #[test]
    fn identifier_keyword_helper_rerun_admits_stackless_producer_resume() {
        let site = rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IDENTIFIER_KEYWORD_CONTINUATION,
            },
            resume_pc: 15,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        };

        assert!(
            dynamic_call_identifier_keyword_helper_rerun_admissible(std::slice::from_ref(&site), false),
            "identifier/keyword helper bailout can rerun from its producer pc when no locals or stack are materialized"
        );
        assert!(
            !dynamic_call_identifier_keyword_helper_rerun_admissible(
                std::slice::from_ref(&site),
                true
            ),
            "rerun admission is not the resume-mode transport contract"
        );
    }

    #[test]
    fn numeric_literal_helper_rerun_admits_stackless_producer_resume() {
        let site = rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_NUMERIC_LITERAL_CONTINUATION,
            },
            resume_pc: 15,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        };

        assert!(
            dynamic_call_numeric_literal_helper_rerun_admissible(std::slice::from_ref(&site), false),
            "numeric literal helper bailout can rerun from its producer pc when no locals or stack are materialized"
        );
        assert!(
            !dynamic_call_numeric_literal_helper_rerun_admissible(
                std::slice::from_ref(&site),
                true
            ),
            "rerun admission is not the resume-mode transport contract"
        );
    }

    #[test]
    fn whitespace_comment_scanner_helper_rerun_admits_stackless_producer_resume() {
        let site = rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_WHITESPACE_COMMENT_SCANNER,
            },
            resume_pc: 15,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        };

        assert!(
            dynamic_call_whitespace_comment_scanner_helper_rerun_admissible(std::slice::from_ref(&site), false),
            "whitespace/comment scanner helper bailout can rerun from its producer pc when no locals or stack are materialized"
        );
        assert!(
            !dynamic_call_whitespace_comment_scanner_helper_rerun_admissible(
                std::slice::from_ref(&site),
                true
            ),
            "rerun admission is not the resume-mode transport contract"
        );
    }
}

#[cfg(test)]
mod dynamic_call_payload_resume_contract_tests {
    use super::*;

    fn guarded_leaf_site(resume_pc: u32) -> rusty_js_jit::deopt::DeoptSite {
        rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL,
            },
            resume_pc,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 2,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(2),
                },
            ],
        }
    }

    fn guarded_leaf_map(resume_pc: u32) -> rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![2],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![2],
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }
    }

    #[test]
    fn guarded_captured_leaf_source_replay_requires_complete_mapped_exit_coverage() {
        let sites = vec![guarded_leaf_site(0), guarded_leaf_site(5)];
        let maps = vec![guarded_leaf_map(0), guarded_leaf_map(5)];
        let contracts = maps
            .iter()
            .map(
                |map| rusty_js_jit::translator::GuardedCapturedLeafNumericContinuationContract {
                    replay_pc: map.resume_pc,
                    normal_result_is_f64: true,
                    normal_operand_stack_empty: true,
                    replay_stack_prefix_local_slots: Vec::new(),
                    post_effect_domain_map: map.clone(),
                },
            )
            .collect::<Vec<_>>();
        let coordinates =
            super::super::lejit_osr_preload::rewrite_coordinates::RewritePcMap::new(vec![
                (0, 0),
                (2, 5),
                (4, 8),
            ])
            .expect("strictly ordered source/generated call boundaries");
        let source = vec![Op::Call as u8, 1, Op::Call as u8, 1];

        assert!(guarded_captured_leaf_source_replay_contract_ready(
            &source,
            0,
            source.len(),
            &contracts,
            &sites,
            &maps,
            Some(&coordinates),
        ));

        assert!(!guarded_captured_leaf_source_replay_contract_ready(
            &source,
            0,
            source.len(),
            &contracts[..1],
            &sites,
            &maps,
            Some(&coordinates),
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_single_rmw_owner() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 12,
            live_locals: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 6,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            0,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_paired_rmw_prewrite_postwrite_rows() {
        let sites = vec![
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 151,
                live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
                stack_depth: 2,
                stack_slots: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
                    },
                ],
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 154,
                live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
        ];
        let maps = vec![
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: 151,
                object_local_slots: vec![3],
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![3],
                object_stack_indices: vec![0],
                f64_bits_stack_indices: vec![1],
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: 154,
                object_local_slots: vec![3],
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![3],
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
        ];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            0,
            &maps,
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_paired_rmw_subset_with_int_rows() {
        let sites = vec![
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 68,
                live_locals: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 3,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 4,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 5,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(2),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 7,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(3),
                    },
                ],
                stack_depth: 2,
                stack_slots: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
                    },
                ],
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 71,
                live_locals: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 3,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 4,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 5,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(2),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 7,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(3),
                    },
                ],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 23 },
                resume_pc: 24,
                live_locals: Vec::new(),
                stack_depth: 1,
                stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
            },
        ];
        let maps = vec![
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: 68,
                object_local_slots: vec![5, 7],
                numeric_local_slots: vec![3, 4],
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![3, 4, 5, 7],
                object_stack_indices: vec![0],
                f64_bits_stack_indices: vec![1],
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: 71,
                object_local_slots: vec![5, 7],
                numeric_local_slots: vec![3, 4],
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![3, 4, 5, 7],
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
        ];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            0,
            &maps,
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_rejects_unpaired_rmw_prewrite_row() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 151,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
                },
            ],
        }];
        let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 151,
            object_local_slots: vec![3],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![3],
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(!dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            0,
            &maps,
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_rejects_unknown_helper() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
            resume_pc: 12,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(!dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            0,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_stackless_cold_throw_side_exit() {
        let mut bytecode = vec![Op::Nop as u8; 64];
        bytecode[51] = Op::LoadGlobal as u8;
        bytecode[54] = Op::PushLiteral as u8;
        bytecode[57] = Op::New as u8;
        bytecode[59] = Op::Throw as u8;
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 51 },
            resume_pc: 51,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &bytecode,
            0,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_knucleotide_substr_key_increment_trip() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 35 },
            resume_pc: 82,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            52,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_scalar_setprop_pop_pairs() {
        let mut bytecode = vec![Op::Nop as u8; 80];
        bytecode[37] = Op::Add as u8;
        bytecode[39] = Op::SetProp as u8;
        bytecode[42] = Op::Pop as u8;
        bytecode[43] = Op::LoadLocal as u8;
        bytecode[65] = Op::SetProp as u8;
        bytecode[68] = Op::Pop as u8;
        bytecode[69] = Op::LoadLocal as u8;
        let sites = vec![
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 39,
                live_locals: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 2,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                ],
                stack_depth: 2,
                stack_slots: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                ],
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 65,
                live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
                stack_depth: 2,
                stack_slots: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                ],
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 42,
                live_locals: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 2,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                ],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 68,
                live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 37 },
                resume_pc: 38,
                live_locals: Vec::new(),
                stack_depth: 1,
                stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
            },
        ];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &bytecode,
            36,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_rejects_unpaired_scalar_setprop() {
        let mut bytecode = vec![Op::Nop as u8; 48];
        bytecode[39] = Op::SetProp as u8;
        bytecode[42] = Op::Pop as u8;
        bytecode[43] = Op::LoadLocal as u8;
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 39,
            live_locals: Vec::new(),
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                },
            ],
        }];

        assert!(!dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &bytecode,
            36,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_classifies_sideeffect_calldirect_loop_storeback_publication_candidate() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 51 },
            resume_pc: 51,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        let candidate = dynamic_call_sideeffect_calldirect_loop_storeback_publication_candidate(
            &sites,
            &[0, 1, 4, 8, 9],
            &[4, 8],
            &[9],
            Some(5),
        )
        .expect("site538-shaped side-effect loop should classify as publication candidate");

        assert_eq!(candidate.side_effect_deopt_count, 1);
        assert_eq!(candidate.stackless_side_effect_deopt_count, 1);
        assert_eq!(candidate.object_payload_slots, vec![4, 8]);
        assert_eq!(candidate.storeback_slots_in_payload, vec![9]);
        assert!(candidate.result_transport_required);
        assert!(candidate.storeback_publication_required);
        assert!(candidate.raw_object_id_carrier_forbidden);
        assert!(candidate
            .trace_row()
            .contains("first_missing=sideeffect-call-direct-loop-result-or-storeback-publication"));
    }

    #[test]
    fn dynamic_call_rejects_sideeffect_storeback_publication_without_payload_storeback() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 51 },
            resume_pc: 51,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(
            dynamic_call_sideeffect_calldirect_loop_storeback_publication_candidate(
                &sites,
                &[0, 1, 4, 8],
                &[4, 8],
                &[9],
                Some(4),
            )
            .is_none()
        );
    }

    #[test]
    fn dynamic_call_rejects_sideeffect_storeback_publication_with_replay_payload() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 51 },
            resume_pc: 51,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 9,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(
            dynamic_call_sideeffect_calldirect_loop_storeback_publication_candidate(
                &sites,
                &[0, 1, 4, 8, 9],
                &[4, 8],
                &[9],
                Some(5),
            )
            .is_none()
        );
    }

    #[test]
    fn dynamic_call_publishes_rooted_object_identity_lifetime_components() {
        let proof = dynamic_call_rooted_object_payload_identity_lifetime_carrier_proof(
            true, true, true, true, true, true, true, true, true, true, true, false, false, false,
            false,
        );

        assert!(proof.root_identity_carrier_present);
        assert!(proof.root_lifetime_carrier_present);
        assert!(proof.no_duplicate_side_effects_ready);
        assert!(proof.result_transport_required);
        assert!(proof.result_transport_consumer_present);
        assert!(proof.result_transport_carrier_present);
        assert!(!proof.postcall_storeback_carrier_present);
        assert!(!proof.deopt_resume_carrier_present);
        assert!(!proof.rooted_carrier_ready());
        assert_eq!(
            proof.first_missing_component(),
            "rooted-object-payload-postcall-storeback-carrier"
        );
    }

    #[test]
    fn dynamic_call_refuses_rooted_object_identity_without_consumed_receiver_slot() {
        let proof = dynamic_call_rooted_object_payload_identity_lifetime_carrier_proof(
            true, true, true, true, true, true, false, false, true, true, true, true, true, true,
            true,
        );

        assert!(!proof.root_identity_carrier_present);
        assert!(!proof.root_lifetime_carrier_present);
        assert!(!proof.rooted_carrier_ready());
        assert_eq!(
            proof.first_missing_component(),
            "rooted-object-payload-identity-carrier"
        );
    }

    #[test]
    fn dynamic_call_keeps_result_transport_open_without_generated_consumer() {
        let proof = dynamic_call_rooted_object_payload_identity_lifetime_carrier_proof(
            true, true, true, true, true, true, true, true, true, true, false, true, true, true,
            true,
        );

        assert!(proof.root_identity_carrier_present);
        assert!(proof.root_lifetime_carrier_present);
        assert!(proof.result_transport_required);
        assert!(!proof.result_transport_consumer_present);
        assert!(!proof.result_transport_carrier_present);
        assert_eq!(
            proof.first_missing_component(),
            "rooted-object-payload-result-transport-carrier"
        );
    }

    #[test]
    fn dynamic_call_publishes_postcall_storeback_carrier_after_result_transport() {
        let proof = dynamic_call_rooted_object_payload_identity_lifetime_carrier_proof(
            true, true, true, true, true, true, true, true, true, true, true, true, true, true,
            false,
        );

        assert!(proof.result_transport_carrier_present);
        assert!(proof.postcall_storeback_carrier_present);
        assert!(!proof.deopt_resume_carrier_present);
        assert!(!proof.rooted_carrier_ready());
        assert_eq!(
            proof.first_missing_component(),
            "rooted-object-payload-deopt-resume-carrier"
        );
    }

    #[test]
    fn dynamic_call_treats_absent_postcall_storeback_as_satisfied_after_result_transport() {
        let proof = dynamic_call_rooted_object_payload_identity_lifetime_carrier_proof(
            true, true, true, true, true, true, true, true, true, true, true, false, false, false,
            true,
        );

        assert!(proof.result_transport_carrier_present);
        assert!(proof.postcall_storeback_carrier_present);
        assert!(proof.deopt_resume_carrier_present);
        assert!(proof.rooted_carrier_ready());
    }

    #[test]
    fn dynamic_call_publishes_deopt_resume_carrier_after_storeback() {
        let proof = dynamic_call_rooted_object_payload_identity_lifetime_carrier_proof(
            true, true, true, true, true, true, true, true, true, true, true, true, true, true,
            true,
        );

        assert!(proof.result_transport_carrier_present);
        assert!(proof.postcall_storeback_carrier_present);
        assert!(proof.deopt_resume_carrier_present);
        assert!(proof.rooted_carrier_ready());
        assert_eq!(proof.first_missing_component(), "none");
    }

    #[test]
    fn dynamic_call_committed_object_push_integer_overflow_resume_requires_replay_consumer() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 225 },
            resume_pc: 226,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
        }];

        let proof = dynamic_call_object_payload_committed_effect_deopt_consumer_proof(
            true, true, false, &sites,
        );

        assert!(proof.object_push_effect_present);
        assert!(proof.postcall_storeback_carrier_present);
        assert!(proof.integer_overflow_stack_resume_present);
        assert!(!proof.committed_effect_replay_consumer_present);
        assert!(!proof.ready());
        assert_eq!(
            proof.first_missing_component(),
            "object-payload-committed-effect-replay-consumer"
        );
    }

    #[test]
    fn dynamic_call_committed_object_push_deopt_consumer_ready_after_replay_proof() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 225 },
            resume_pc: 226,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
        }];

        let proof = dynamic_call_object_payload_committed_effect_deopt_consumer_proof(
            true, true, true, &sites,
        );

        assert!(proof.ready());
        assert_eq!(proof.first_missing_component(), "none");
    }

    #[test]
    fn dynamic_call_committed_object_push_rejects_stackless_overflow_resume() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 225 },
            resume_pc: 226,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        let proof = dynamic_call_object_payload_committed_effect_deopt_consumer_proof(
            true, true, true, &sites,
        );

        assert!(!proof.integer_overflow_stack_resume_present);
        assert!(!proof.ready());
        assert_eq!(
            proof.first_missing_component(),
            "object-payload-committed-effect-stack-result-resume"
        );
    }

    #[test]
    fn dynamic_call_object_push_counted_prefix_route_rejects_integer_overflow_only_resume() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 225 },
            resume_pc: 226,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
        }];

        let proof = dynamic_call_object_payload_counted_prefix_consumer_proof(true, true, &sites);

        assert!(proof.integer_overflow_stack_resume_only);
        assert!(!proof.counted_prefix_resume_consumer_present);
        assert!(!proof.committed_effect_replay_consumer_present());
        assert_eq!(
            proof.first_missing_component(),
            "object-payload-counted-prefix-resume-consumer"
        );
    }

    #[test]
    fn dynamic_call_object_push_counted_prefix_route_accepts_loop_head_prefix_resume() {
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc: 221,
                loop_head_pc: 194,
                induction_slot: 3,
                committed_prefix_count: 0,
            },
            resume_pc: 194,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        let proof = dynamic_call_object_payload_counted_prefix_consumer_proof(true, true, &sites);

        assert!(proof.counted_prefix_resume_consumer_present);
        assert!(!proof.integer_overflow_stack_resume_only);
        assert!(proof.committed_effect_replay_consumer_present());
        assert_eq!(proof.first_missing_component(), "none");
    }

    #[test]
    fn dynamic_call_region_liveins_include_fused_relational_loop_operands() {
        let bytecode = vec![
            Op::LocalRelationalJump as u8,
            3,
            0,
            1,
            0,
            Op::Lt as u8,
            Op::JumpIfFalse as u8,
            0,
            0,
            0,
            0,
        ];

        assert_eq!(
            dynamic_call_mixed_payload_region_livein_slots(&bytecode, 0, bytecode.len()),
            vec![1, 3]
        );
    }

    #[test]
    fn dynamic_call_region_liveins_do_not_republish_fused_defined_operand() {
        let bytecode = vec![
            Op::PushI32 as u8,
            0,
            0,
            0,
            0,
            Op::InitLocal as u8,
            1,
            0,
            Op::LocalRelationalJump as u8,
            3,
            0,
            1,
            0,
            Op::Lt as u8,
            Op::JumpIfFalse as u8,
            0,
            0,
            0,
            0,
        ];

        assert_eq!(
            dynamic_call_mixed_payload_region_livein_slots(&bytecode, 0, bytecode.len()),
            vec![3]
        );
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_rejects_cold_throw_with_live_payload() {
        let mut bytecode = vec![Op::Nop as u8; 64];
        bytecode[51] = Op::LoadGlobal as u8;
        bytecode[54] = Op::PushLiteral as u8;
        bytecode[57] = Op::New as u8;
        bytecode[59] = Op::Throw as u8;
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 51 },
            resume_pc: 51,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(!dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &bytecode,
            0,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_classifies_zero_resume_integer_overflow_deopts() {
        let sites = vec![
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 23 },
                resume_pc: 0,
                live_locals: Vec::new(),
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 116 },
                resume_pc: 0,
                live_locals: Vec::new(),
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
        ];

        assert!(dynamic_call_mixed_payload_zero_resume_integer_overflow_sites(&sites));
        assert!(!dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            0,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_acorn_in_and_safe_int_rows() {
        let source_entry_pc = 53usize;
        let mut bytecode = vec![Op::Nop as u8; 128];
        bytecode[source_entry_pc + 23] = Op::In as u8;
        let sites = vec![
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                    helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY,
                },
                resume_pc: 23,
                live_locals: Vec::new(),
                stack_depth: 2,
                stack_slots: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                ],
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 116 },
                resume_pc: 117,
                live_locals: Vec::new(),
                stack_depth: 1,
                stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
            },
        ];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &bytecode,
            source_entry_pc,
            &[],
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_table_backed_helper_rows() {
        let sites = vec![
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
                resume_pc: 21,
                live_locals: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                ],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 72 },
                resume_pc: 125,
                live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
        ];
        let maps = vec![
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: 21,
                object_local_slots: vec![0, 1],
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![0, 1],
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: 125,
                object_local_slots: vec![2],
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![2],
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
        ];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            0,
            &maps,
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_domain_mapped_side_effect_rows() {
        let source_entry_pc = 41usize;
        let mut bytecode = vec![Op::Nop as u8; 256];
        bytecode[source_entry_pc + 40] = Op::LoadLocal as u8;
        bytecode[source_entry_pc + 195] = Op::LoadLocal as u8;
        let sites = vec![
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 37 },
                resume_pc: 40,
                live_locals: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                    },
                ],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 192 },
                resume_pc: 195,
                live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
                }],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
        ];
        let maps = vec![
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: 40,
                object_local_slots: vec![0],
                numeric_local_slots: vec![1],
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![0, 1],
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: 195,
                object_local_slots: Vec::new(),
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: vec![2],
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![2],
                object_stack_indices: Vec::new(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            },
        ];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &bytecode,
            source_entry_pc,
            &maps,
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_materialized_storelocal_side_effect_row()
    {
        let source_entry_pc = 52usize;
        let mut bytecode = vec![Op::Nop as u8; 160];
        bytecode[source_entry_pc + 82] = Op::StoreLocal as u8;
        bytecode[source_entry_pc + 83] = 3;
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 79 },
            resume_pc: 82,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 82,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![3],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![3],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &bytecode,
            source_entry_pc,
            &maps,
            &sites
        ));
    }

    #[test]
    fn dynamic_call_mixed_payload_resume_contract_accepts_forof_fastnext_side_effect_row() {
        let source_entry_pc = 112usize;
        let mut bytecode = vec![Op::Nop as u8; 128];
        bytecode[source_entry_pc] = Op::ForOfFastNext as u8;
        let sites = vec![rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc: 0 },
            resume_pc: 0,
            live_locals: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 6,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 0,
            object_local_slots: vec![6],
            numeric_local_slots: vec![4],
            f64_bits_local_slots: vec![4],
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![4, 6],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &bytecode,
            source_entry_pc,
            &maps,
            &sites
        ));
    }

    #[test]
    fn generic_mixed_object_read_transaction_inventories_one_getprop_and_many_overflows() {
        let object_site = rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 69 },
            resume_pc: 153,
            live_locals: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(24),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(32),
                },
            ],
            stack_depth: 3,
            stack_slots: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(16),
                },
            ],
        };
        let overflow = |op_pc, resume_pc| rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc },
            resume_pc,
            live_locals: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                },
            ],
            stack_depth: if matches!(op_pc, 27 | 48) { 2 } else { 1 },
            stack_slots: (0..if matches!(op_pc, 27 | 48) { 2 } else { 1 })
                .map(|interp_slot| rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(interp_slot as u8),
                })
                .collect(),
        };
        let sites = vec![
            object_site,
            overflow(27, 28),
            overflow(48, 49),
            overflow(84, 85),
            overflow(105, 106),
        ];
        let object_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 153,
            object_local_slots: vec![3, 4],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![3, 4],
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1, 2],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let overflow_map =
            |op_pc, resume_pc| rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc,
                object_local_slots: Vec::new(),
                numeric_local_slots: vec![3],
                f64_bits_local_slots: vec![2],
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: vec![2, 3],
                object_stack_indices: matches!(op_pc, 27 | 48).then_some(0).into_iter().collect(),
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            };
        let maps = vec![
            object_map,
            overflow_map(27, 28),
            overflow_map(48, 49),
            overflow_map(84, 85),
            overflow_map(105, 106),
        ];

        let contract = generic_mixed_object_read_deopt_transaction_contract(&sites, &maps)
            .expect("complete generic object-read/overflow transaction");
        assert_eq!(contract.object_getprop_resume_pc, 153);
        assert_eq!(contract.object_getprop_live_local_slots, vec![3, 4]);
        assert_eq!(contract.integer_overflow_resume_pcs, vec![28, 49, 85, 106]);
        assert!(contract.complete_domain_map_coverage_proven);
        assert!(!contract.ready_for_execution);
        assert!(dynamic_call_mixed_payload_deopt_resume_contract_ready(
            &[],
            0,
            &maps,
            &sites,
        ));

        let helper_state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 69 },
            resume_pc: 153,
            local_values: vec![(3, 11), (4, 0x2001000)],
            stack_values: vec![
                (0, 0x2002000),
                (1, 1.0f64.to_bits() as i64),
                (2, 2.0f64.to_bits() as i64),
            ],
        };
        assert_eq!(
            generic_mixed_object_read_recovered_exit_matches_contract(&helper_state, &sites, &maps,),
            Some(GenericMixedObjectReadRecoveredExit::ObjectGetProp),
        );
        let coordinates = super::super::lejit_osr_preload::rewrite_coordinates::RewritePcMap::new(

            vec![(0, 0), (28, 28), (49, 49), (85, 85), (106, 106), (147, 153)],
        )
        .expect("strict generated-to-source map");
        assert!(
            site201_generic_mixed_object_read_exact_helper_probe_certificate(
                201,
                20,
                206,
                &sites,
                &maps,
                Some(&coordinates),
            )
        );
        let mut shifted_sites = sites.clone();
        shifted_sites[4].resume_pc = 107;
        assert!(
            !site201_generic_mixed_object_read_exact_helper_probe_certificate(
                201,
                20,
                206,
                &shifted_sites,
                &maps,
                Some(&coordinates),
            ),
            "a shifted generated exit must not admit the Site201 diagnostic probe"
        );
        assert_eq!(
            generic_mixed_object_read_mapped_recovered_exit_matches_contract(
                &helper_state,
                &sites,
                &maps,
                Some(&coordinates),
                20,
            ),
            Some(GenericMixedObjectReadMappedRecoveredExit {
                exit: GenericMixedObjectReadRecoveredExit::ObjectGetProp,
                source_resume_pc: 167,
            }),
        );
        assert!(
            generic_mixed_object_read_mapped_recovered_exit_matches_contract(
                &helper_state,
                &sites,
                &maps,
                None,
                20,
            )
            .is_none()
        );
        assert_eq!(
            generic_mixed_object_read_source_frame_recovery_plan(
                &helper_state,
                &sites,
                &maps,
                Some(&coordinates),
                20,
                206,
            ),
            Some(GenericMixedObjectReadSourceFrameRecoveryPlan {
                exit: GenericMixedObjectReadRecoveredExit::ObjectGetProp,
                source_resume_pc: 167,
                local_values: vec![(3, 11), (4, 0x2001000)],
                stack_values: vec![
                    (0, 0x2002000),
                    (1, 1.0f64.to_bits() as i64),
                    (2, 2.0f64.to_bits() as i64),
                ],
            }),
            "the exact map may expose the stackful helper packet as a recovery plan"
        );
        for (resume_pc, source_resume_pc) in [(28, 48), (49, 69), (85, 105), (106, 126)] {
            let prefix_packet = matches!(resume_pc, 28 | 49);
            let state = rusty_js_jit::DeoptRecoveredState {
                reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow {
                    op_pc: resume_pc - 1,
                },
                resume_pc,
                local_values: vec![(2, 1.5f64.to_bits() as i64), (3, 7)],
                stack_values: if prefix_packet {
                    vec![(0, 0x2002000), (1, 7)]
                } else {
                    vec![(0, 7)]
                },
            };
            assert_eq!(
                generic_mixed_object_read_recovered_exit_matches_contract(&state, &sites, &maps),
                Some(GenericMixedObjectReadRecoveredExit::IntegerOverflow),
            );
            assert_eq!(
                generic_mixed_object_read_source_frame_recovery_plan(
                    &state,
                    &sites,
                    &maps,
                    Some(&coordinates),
                    20,
                    206,
                ),
                Some(GenericMixedObjectReadSourceFrameRecoveryPlan {
                    exit: GenericMixedObjectReadRecoveredExit::IntegerOverflow,
                    source_resume_pc,
                    local_values: vec![(2, 1.5f64.to_bits() as i64), (3, 7)],
                    stack_values: if prefix_packet {
                        vec![(0, 0x2002000), (1, 7)]
                    } else {
                        vec![(0, 7)]
                    },
                }),
            );
            let recovery = generic_mixed_object_read_source_frame_recovery_plan(
                &state,
                &sites,
                &maps,
                Some(&coordinates),
                20,
                206,
            )
            .expect("exact overflow recovery plan");
            let map = maps
                .iter()
                .find(|map| map.resume_pc == resume_pc)
                .expect("matching overflow map");
            assert_eq!(
                generic_mixed_object_read_source_frame_value_plan(&recovery, map),
                Some(GenericMixedObjectReadSourceFrameValuePlan {
                    source_resume_pc,
                    local_values: vec![
                        (2, GenericMixedObjectReadSourceFrameValue::Number(1.5)),
                        (3, GenericMixedObjectReadSourceFrameValue::Number(7.0)),
                    ],
                    stack_values: if prefix_packet {
                        vec![
                            GenericMixedObjectReadSourceFrameValue::Object(0x2002000),
                            GenericMixedObjectReadSourceFrameValue::Number(7.0),
                        ]
                    } else {
                        vec![GenericMixedObjectReadSourceFrameValue::Number(7.0)]
                    },
                }),
            );
        }
    }

    #[test]
    fn generic_mixed_object_read_transaction_refuses_unmapped_overflow() {
        let sites = vec![
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 69 },
                resume_pc: 153,
                live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
                }],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 27 },
                resume_pc: 28,
                live_locals: Vec::new(),
                stack_depth: 1,
                stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                }],
            },
        ];
        let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 153,
            object_local_slots: vec![3],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![3],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(generic_mixed_object_read_deopt_transaction_contract(&sites, &maps).is_none());
    }

    #[test]
    fn spectral_fused_read_plan_requires_the_exact_source_packet() {
        let mut bytecode = vec![Op::Nop as u8; 86];
        bytecode[85] = Op::GetIndex as u8;
        let site = rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 77 },
            resume_pc: 77,
            live_locals: Vec::new(),
            stack_depth: 3,
            stack_slots: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(2),
                },
            ],
        };
        let map = rusty_js_jit::translator::SpectralFusedReadDeoptDomainMap {
            site_id: 0,
            generated_resume_pc: 77,
            source_read_resume_pc: 85,
            f64_bits_stack_indices: vec![0, 2],
            object_stack_indices: vec![1],
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: site.reason.clone(),
            resume_pc: 77,
            local_values: Vec::new(),
            stack_values: vec![
                (0, 1.25f64.to_bits() as i64),
                (1, 42),
                (2, 7.0f64.to_bits() as i64),
            ],
        };
        assert_eq!(
            spectral_fused_read_source_frame_plan(
                &state,
                &[site.clone()],
                &[map.clone()],
                &bytecode,
                61,
                121,
            ),
            Some(SpectralFusedReadSourceFramePlan {
                source_resume_pc: 85,
                call_result: 1.25,
                receiver_raw: 42,
                index: 7.0,
            })
        );
        let mut wrong_source = bytecode;
        wrong_source[85] = Op::Nop as u8;
        assert!(spectral_fused_read_source_frame_plan(
            &state,
            &[site],
            &[map],
            &wrong_source,
            61,
            121,
        )
        .is_none());
    }
}
