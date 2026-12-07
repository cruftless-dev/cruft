use std::collections::{HashMap, HashSet};

use super::admission_rewrite::{
    call_direct_pop_arity3_diagnostic_property_arg_shape,
    call_direct_pop_side_effect_void_contract_ready, direct_call_pop_side_effect_sites,
    object_field_rmw_callsite_first_missing, object_field_rmw_callsite_receiver_role,
};
use super::admission_types::{CallDirectPopSideEffectSite, ParsedOp};
use super::direct_call_facts::CalleeBytecodeEffectDescriptor;
use super::domain::LocalDomain;

pub(super) struct CallDirectPopSideEffectReadiness {
    pub(super) sites: Vec<CallDirectPopSideEffectSite>,
    pub(super) all_void_ready: bool,
}

pub(super) fn call_direct_pop_side_effect_readiness(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    stable_callee_object_arg_param_masks: &HashMap<u16, u64>,
    stable_callee_object_mutation_arg_param_masks: &HashMap<u16, u64>,
    stable_callee_bytecode_effect_descriptors: &HashMap<u16, CalleeBytecodeEffectDescriptor>,
    scanner_identifier_callee_slots: &HashSet<u16>,
) -> CallDirectPopSideEffectReadiness {
    let sites = direct_call_pop_side_effect_sites(parsed);
    let all_void_ready = sites.iter().all(|site| {
        call_direct_pop_side_effect_void_contract_ready(
            site,
            mixed_local_domains,
            stable_callee_object_arg_param_masks
                .get(&site.callee_slot)
                .copied()
                .unwrap_or(0),
            stable_callee_object_mutation_arg_param_masks
                .get(&site.callee_slot)
                .copied()
                .unwrap_or(0),
            stable_callee_bytecode_effect_descriptors
                .get(&site.callee_slot)
                .copied(),
            scanner_identifier_callee_slots,
        )
    });

    CallDirectPopSideEffectReadiness {
        sites,
        all_void_ready,
    }
}

pub(super) fn call_direct_pop_first_missing_summary(
    sites: &[CallDirectPopSideEffectSite],
    mixed_local_domains: Option<&[LocalDomain]>,
    stable_callee_object_arg_param_masks: &HashMap<u16, u64>,
    stable_callee_object_mutation_arg_param_masks: &HashMap<u16, u64>,
    stable_callee_bytecode_effect_descriptors: &HashMap<u16, CalleeBytecodeEffectDescriptor>,
) -> String {
    sites
        .iter()
        .map(|site| {
            let stable_callee_object_arg_param_mask = stable_callee_object_arg_param_masks
                .get(&site.callee_slot)
                .copied()
                .unwrap_or(0);
            let stable_callee_object_mutation_arg_param_mask =
                stable_callee_object_mutation_arg_param_masks
                    .get(&site.callee_slot)
                    .copied()
                    .unwrap_or(0);
            let stable_callee_bytecode_effect_descriptor =
                stable_callee_bytecode_effect_descriptors
                    .get(&site.callee_slot)
                    .copied();
            let object_field_rmw_receiver_role = object_field_rmw_callsite_receiver_role(
                site,
                mixed_local_domains,
                stable_callee_object_arg_param_mask,
                stable_callee_object_mutation_arg_param_mask,
            );
            format!(
                "pc={}:arity={}:callee_slot={}:{}",
                site.pc,
                site.arity,
                site.callee_slot,
                if call_direct_pop_arity3_diagnostic_property_arg_shape(site) {
                    "arity3-diagnostic-property-arg-materialization"
                } else {
                    object_field_rmw_callsite_first_missing(
                        object_field_rmw_receiver_role,
                        stable_callee_bytecode_effect_descriptor,
                    )
                }
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}
