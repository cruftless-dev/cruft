use std::collections::HashSet;

use super::admission_rewrite::{
    call_direct_pop_arity3_diagnostic_lane_ready,
    call_direct_pop_scanner_identifier_num_num_lane_ready, direct_call1_void_return_sites,
    direct_call3_diag_object_arg_getprop_sites, direct_call_pop_side_effect_sites,
    object_index_read_result_pcs, regexp_exec_object_or_null_admitted_call_pcs,
    regexp_exec_object_or_null_domain_enabled,
    regexp_exec_object_or_null_indexed_length_sites_from_consumers,
    regexp_exec_object_or_null_narrowed_getindex_sites,
    regexp_exec_object_or_null_narrowed_getprop_sites,
    regexp_exec_object_or_null_nonnull_region_sites, RegexpObjectOrNullLengthConsumer,
};
use super::admission_types::ParsedOp;
use super::direct_call_facts::DirectCallLeafSpec;
use super::direct_call_returns::{
    direct_call1_object_return_nonnull_guard_sites, direct_call1_object_return_sites,
    direct_call2_object_return_sites, direct_call3_object_return_sites,
    numeric_direct_call2_leaf_callee_slots,
};
use super::domain::LocalDomain;
use super::object_call_classifiers::direct_call0_object_return_store_sites;
use super::policy::{env_flag_enabled_by_default, env_flag_truthy};

pub(super) struct DirectRegexpSiteSets {
    pub(super) direct_call1_object_return_pcs: HashSet<usize>,
    pub(super) direct_call2_object_return_pcs: HashSet<usize>,
    pub(super) direct_call3_object_return_pcs: HashSet<usize>,
    pub(super) direct_call1_object_return_nonnull_guard_pcs: HashSet<usize>,
    pub(super) regexp_exec_global_object_or_null_call_pcs: HashSet<usize>,
    pub(super) regexp_exec_object_or_null_narrowed_getindex_sites: HashSet<usize>,
    pub(super) regexp_exec_object_or_null_narrowed_getprop_sites: HashSet<usize>,
    pub(super) regexp_exec_object_or_null_length_consumer_sites: HashSet<usize>,
}

pub(super) struct SideEffectSiteSets {
    pub(super) direct_call1_void_return_pcs: HashSet<usize>,
    pub(super) direct_call2_obj_num_void_return_pcs: HashSet<usize>,
    pub(super) direct_call2_scanner_identifier_num_num_void_return_pcs: HashSet<usize>,
    pub(super) direct_call3_diag_obj_num_mixed_void_return_pcs: HashSet<usize>,
    pub(super) direct_call3_obj_obj_obj_void_return_pcs: HashSet<usize>,
    pub(super) direct_call3_diag_object_arg_getprop_sites: HashSet<usize>,
    pub(super) direct_call0_object_return_pcs: HashSet<usize>,
    pub(super) object_index_read_pcs: HashSet<usize>,
}

pub(super) fn derive_direct_regexp_site_sets(
    parsed: &[(usize, ParsedOp)],
    scanner_codeunit_predicate_chain_pcs: &HashSet<usize>,
    scanner_identifier_callee_slots: &HashSet<u16>,
    direct_call_leafs: &[DirectCallLeafSpec],
    regexp_exec_object_or_null_length_consumers: &[RegexpObjectOrNullLengthConsumer],
) -> DirectRegexpSiteSets {
    let direct_call1_object_return_pcs: HashSet<usize> = direct_call1_object_return_sites(parsed)
        .into_iter()
        .filter(|(pc, _, _)| !scanner_codeunit_predicate_chain_pcs.contains(pc))
        .map(|(pc, _, _)| pc)
        .collect();
    let numeric_direct_call2_leaf_callees =
        numeric_direct_call2_leaf_callee_slots(direct_call_leafs);
    let direct_call2_object_return_pcs: HashSet<usize> = direct_call2_object_return_sites(parsed)
        .into_iter()
        .filter(|(_, callee_slot, _)| {
            !scanner_identifier_callee_slots.contains(callee_slot)
                && !numeric_direct_call2_leaf_callees.contains(callee_slot)
        })
        .map(|(pc, _, _)| pc)
        .collect();
    let direct_call3_object_return_pcs: HashSet<usize> = direct_call3_object_return_sites(parsed)
        .into_iter()
        .map(|(pc, _, _)| pc)
        .collect();
    let direct_call1_object_return_nonnull_guard_pcs: HashSet<usize> =
        direct_call1_object_return_nonnull_guard_sites(parsed)
            .into_iter()
            .map(|(pc, _, _)| pc)
            .collect();
    let regexp_exec_object_or_null_nonnull_region_sites =
        regexp_exec_object_or_null_nonnull_region_sites(parsed);
    let regexp_exec_global_object_or_null_call_pcs = regexp_exec_object_or_null_admitted_call_pcs(
        parsed,
        regexp_exec_object_or_null_length_consumers,
    );
    let regexp_exec_object_or_null_narrowed_getindex_sites: HashSet<usize> =
        regexp_exec_object_or_null_narrowed_getindex_sites(parsed)
            .into_iter()
            .collect();
    let regexp_exec_object_or_null_narrowed_getprop_sites: HashSet<usize> =
        regexp_exec_object_or_null_narrowed_getprop_sites(parsed)
            .into_iter()
            .collect();
    let regexp_exec_object_or_null_length_consumer_sites: HashSet<usize> =
        regexp_exec_object_or_null_indexed_length_sites_from_consumers(
            regexp_exec_object_or_null_length_consumers,
        )
        .into_iter()
        .collect();

    if regexp_exec_object_or_null_domain_enabled(parsed)
        && !regexp_exec_object_or_null_nonnull_region_sites.is_empty()
        && env_flag_truthy("CRUFT_LEJIT_REGEXP_EXEC_OBJECT_OR_NULL_TRACE")
    {
        eprintln!(
            "[regexp-exec-object-or-null] nonnull_region_sites={:?} narrowed_getindex_sites={:?} narrowed_getprop_sites={:?} lowering=global-object-or-null-ic-ready next=preflight-admission",
            regexp_exec_object_or_null_nonnull_region_sites,
            regexp_exec_object_or_null_narrowed_getindex_sites,
            regexp_exec_object_or_null_narrowed_getprop_sites
        );
        if !regexp_exec_object_or_null_length_consumers.is_empty() {
            eprintln!(
                "[regexp-exec-object-or-null] length_consumer_sites={:?} lowering=owned-string-indexed-length next=verify-generated-admission",
                regexp_exec_object_or_null_length_consumers
            );
        }
    }

    DirectRegexpSiteSets {
        direct_call1_object_return_pcs,
        direct_call2_object_return_pcs,
        direct_call3_object_return_pcs,
        direct_call1_object_return_nonnull_guard_pcs,
        regexp_exec_global_object_or_null_call_pcs,
        regexp_exec_object_or_null_narrowed_getindex_sites,
        regexp_exec_object_or_null_narrowed_getprop_sites,
        regexp_exec_object_or_null_length_consumer_sites,
    }
}

pub(super) fn derive_side_effect_site_sets(
    parsed: &[(usize, ParsedOp)],
    mixed_local_domains: Option<&[LocalDomain]>,
    scanner_identifier_callee_slots: &HashSet<u16>,
) -> SideEffectSiteSets {
    let direct_call1_void_return_pcs: HashSet<usize> = direct_call1_void_return_sites(parsed)
        .into_iter()
        .map(|(pc, _)| pc)
        .collect();
    let direct_call2_obj_num_void_return_pcs: HashSet<usize> =
        direct_call_pop_side_effect_sites(parsed)
            .into_iter()
            .filter(|site| {
                site.arity == 2
                    && !call_direct_pop_scanner_identifier_num_num_lane_ready(
                        site,
                        mixed_local_domains,
                        scanner_identifier_callee_slots,
                    )
            })
            .map(|site| site.pc)
            .collect();
    let direct_call2_scanner_identifier_num_num_void_return_pcs: HashSet<usize> =
        direct_call_pop_side_effect_sites(parsed)
            .into_iter()
            .filter(|site| {
                call_direct_pop_scanner_identifier_num_num_lane_ready(
                    site,
                    mixed_local_domains,
                    scanner_identifier_callee_slots,
                )
            })
            .map(|site| site.pc)
            .collect();
    let direct_call3_diag_obj_num_mixed_void_return_pcs: HashSet<usize> =
        direct_call_pop_side_effect_sites(parsed)
            .into_iter()
            .filter(|site| call_direct_pop_arity3_diagnostic_lane_ready(site, mixed_local_domains))
            .map(|site| site.pc)
            .collect();
    let direct_call3_obj_obj_obj_void_return_pcs: HashSet<usize> =
        direct_call_pop_side_effect_sites(parsed)
            .into_iter()
            .filter(|site| {
                site.arity == 3
                    && env_flag_enabled_by_default(
                        "CRUFT_LEJIT_SPECTRAL_ATAU_CALLDIRECT3_OBJ3_PROBE",
                    )
                    && matches!(site.callee_origin, super::admission_types::Origin::Local(_))
                    && site.arg_local_slots.iter().all(Option::is_some)
                    && site.arg_local_slots.iter().copied().flatten().all(|slot| {
                        mixed_local_domains
                            .and_then(|domains| domains.get(usize::from(slot)).copied())
                            == Some(LocalDomain::ObjectBits)
                    })
            })
            .map(|site| site.pc)
            .collect();
    let direct_call3_diag_object_arg_getprop_sites: HashSet<usize> =
        direct_call3_diag_object_arg_getprop_sites(parsed, mixed_local_domains)
            .into_iter()
            .collect();
    let direct_call0_object_return_pcs: HashSet<usize> =
        direct_call0_object_return_store_sites(parsed)
            .into_iter()
            .filter(|(_, _, dst_slot)| {
                mixed_local_domains.is_none_or(|domains| {
                    matches!(
                        domains.get(usize::from(*dst_slot)).copied(),
                        Some(LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits)
                    )
                })
            })
            .map(|(pc, _, _)| pc)
            .collect();
    let object_index_read_pcs: HashSet<usize> =
        object_index_read_result_pcs(parsed).into_iter().collect();

    SideEffectSiteSets {
        direct_call1_void_return_pcs,
        direct_call2_obj_num_void_return_pcs,
        direct_call2_scanner_identifier_num_num_void_return_pcs,
        direct_call3_diag_obj_num_mixed_void_return_pcs,
        direct_call3_obj_obj_obj_void_return_pcs,
        direct_call3_diag_object_arg_getprop_sites,
        direct_call0_object_return_pcs,
        object_index_read_pcs,
    }
}
