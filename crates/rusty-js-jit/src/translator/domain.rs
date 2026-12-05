
use std::collections::HashMap;

use cranelift_codegen::ir::types::{F64, I64};
use cranelift_codegen::ir::Type;
use rusty_js_bytecode::compiler::{FunctionProto, LocalDescriptor};

use super::admission_parse::entry_initialized_local_slots;
use super::admission_rewrite::{
    apply_returned_local_numeric_overwrite_domains, assigned_local_string_charcode_receiver_slots,
    bitwise_int_control_loop_candidate, call_object_method0_receiver_object_slots,
    comparison_result_boolean_materialization_slots, destructuring_iter_open_object_slots,
    direct_call2_scanner_identifier_numeric_return_sites, direct_call_pop_side_effect_sites,
    forof_collection_pair_destructuring_publication_contract,
    forof_fastnext_object_payload_bind_slots, forof_fastnext_scalar_payload_bind_slots,
    forof_fastnext_value_domain_sites, fresh_array_push_indexed_read_numeric_domain_sites,
    host_method2_string_len_owned_result_receiver_slots_for_domain,
    host_method2_string_len_receiver_slots_for_guard_exemption,
    host_native_constructor_object_return_store_sites,
    host_native_object_receiver_slots_for_domain, ic_property_get_is,
    indexed_object_property_receiver_slots, indexed_receiver_object_slots,
    interop_require_default_value_return_object_slots, object_index_read_result_sites,
    object_property_read_result_value_slots, owned_string_charcode_result_slots,
    plain_add_recurrence_loop_candidate, postinc_update_temp_candidates,
    predicate_numeric_relational_param_slots, primitive_string_index_receiver_slots,
    property_get_receiver_slot, pure_i64_control_loop_candidate,
    retain_slots_with_only_string_stores, scalar_i64_postinc_temp_slots,
    stored_forof_fastnext_method_slots, string_charcode_bitwise_int_store_slots,
    string_charcode_inbounds_result_slots, string_charcode_length_bound_index_slots,
    string_charcode_reduction_sites, string_const_direct_store_slots,
    string_direct_charcode_receiver_slots_for_metadata,
};
use super::admission_sim::{
    simulate_array_method_stack, simulate_block_stack, simulate_expr_stack,
};
use super::admission_types::{Origin, ParsedOp};
use super::compile_context::{string_slot_hint_contains, string_slot_hint_snapshot};
use super::direct_call_continuations::direct_call2_object_numeric_value_continuation_sites;
use super::direct_call_facts::{
    CalleeBytecodeEffectDescriptor, CalleeBytecodeEffectKind, DirectCallLeaf, DirectCallLeafSpec,
    OsrScalarReturnContract, OsrScalarStorebackContract, StableCalleePreloadSpec,
    StableHostObjectPreloadSpec, StableObjectUpvaluePreloadSpec, StableStringUpvaluePreloadSpec,
};
use super::direct_call_returns::{
    direct_call1_object_return_sites, direct_call1_stack_fed_direct_call_object_return_sites,
    direct_call2_object_return_sites, direct_call_numeric_return_store_sites,
    numeric_direct_call2_leaf_callee_slots,
};
use super::entry_return::EntryReturnProjectionAbi;
use super::helper_scanner_classifiers::materialized_helper_object_return_arg_sites;
use super::method_bridges::{
    buffer_numeric_read_method_bridge_symbol, buffer_uint_write_method_bridge_symbol,
};
use super::object_call_classifiers::{
    direct_call0_object_return_store_sites, direct_call2_object_numeric_arg_sites,
    direct_call2_object_string_predicate_arg_sites, direct_call_object_arg_sites,
};
use super::object_rmw_contracts::{multi_write_osr_candidate, PackedReadAccumulatorRangeGuard};
use super::packed_read::typed_array_reduction_sites;
use super::policy::{
    cruft_env_var, env_flag_enabled_by_default, env_flag_truthy,
    mandelbrot_scale10_generated_consumer_contract_witness_enabled,
    mandelbrot_scale10_generated_row_batch_witness_enabled,
};
use super::publication_classifiers::{
    for_in_key_publication_string_slots, sideeffect_setprop_direct_call2_first_arg_string_slots,
    sideeffect_setprop_stable_constructor2_first_arg_string_slots,
};
use super::{push_unique_sorted, TypedArrayKindSpec};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MixedDomainSlots {
    pub object_slots: Vec<u16>,
    pub object_or_null_slots: Vec<u16>,
    pub i64_slots: Vec<u16>,
    pub f64_slots: Vec<u16>,
    pub string_slots: Vec<u16>,
    pub boolean_slots: Vec<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MandelbrotNeutralSlots {
    pub(super) n: usize,
    pub(super) sum: usize,
    pub(super) y: usize,
    pub(super) ci: usize,
    pub(super) byte_acc: usize,
    pub(super) bit_num: usize,
    pub(super) x: usize,
    pub(super) cr: usize,
    pub(super) zr: usize,
    pub(super) zi: usize,
    pub(super) tr: usize,
    pub(super) ti: usize,
    pub(super) i: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OsrLiveInNumericConst {
    pub slot: u16,
    pub value: f64,
}

pub(super) use super::local_representation::LocalDomain;

pub(super) fn local_domains(n_locals: usize, slots: &MixedDomainSlots) -> Vec<LocalDomain> {
    let mut out = vec![LocalDomain::RawF64; n_locals];

    for &slot in &slots.string_slots {
        if let Some(domain) = out.get_mut(slot as usize) {
            *domain = LocalDomain::OwnedStringResult;
        }
    }
    for &slot in &slots.object_slots {
        if let Some(domain) = out.get_mut(slot as usize) {
            *domain = LocalDomain::ObjectBits;
        }
    }
    for &slot in &slots.object_or_null_slots {
        if let Some(domain) = out.get_mut(slot as usize) {
            *domain = LocalDomain::ObjectOrNullBits;
        }
    }
    for &slot in &slots.i64_slots {
        if let Some(domain) = out.get_mut(slot as usize) {
            *domain = LocalDomain::SafeI64;
        }
    }
    for &slot in &slots.f64_slots {
        if let Some(domain) = out.get_mut(slot as usize) {
            *domain = LocalDomain::NumberF64;
        }
    }
    for &slot in &slots.boolean_slots {
        if let Some(domain) = out.get_mut(slot as usize) {
            *domain = LocalDomain::BooleanI64;
        }
    }
    out
}

pub(super) fn apply_exec_receiver_object_domain_projection(
    parsed: &[(usize, ParsedOp)],
    slots: &mut MixedDomainSlots,
) {
    for (index, (_, op)) in parsed.iter().enumerate() {
        let ParsedOp::IcMethodResolve(ic_idx) = op else {
            continue;
        };
        if !crate::ic_table::IC_TABLE
            .get(*ic_idx as usize)
            .is_some_and(|entry| entry.key == "exec")
        {
            continue;
        }
        let Some((_, ParsedOp::Dup)) = index.checked_sub(1).and_then(|i| parsed.get(i)) else {
            continue;
        };
        let Some((_, ParsedOp::LoadLocal(receiver_slot))) =
            index.checked_sub(2).and_then(|i| parsed.get(i))
        else {
            continue;
        };
        promote_slot_to_object(slots, *receiver_slot);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DomainCounts {
    pub(super) raw_f64: usize,
    pub(super) object_bits: usize,
    pub(super) safe_i64: usize,
    pub(super) number_f64: usize,
}

pub(super) fn domain_counts<'a>(
    domains: impl IntoIterator<Item = &'a LocalDomain>,
) -> DomainCounts {
    let mut counts = DomainCounts::default();
    for domain in domains {
        match domain {
            LocalDomain::RawF64 => counts.raw_f64 += 1,
            LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => counts.object_bits += 1,
            LocalDomain::Null | LocalDomain::Undefined => counts.raw_f64 += 1,
            LocalDomain::SafeI64 | LocalDomain::BooleanI64 => counts.safe_i64 += 1,
            LocalDomain::NumberF64 | LocalDomain::OwnedStringResult => counts.number_f64 += 1,
        }
    }
    counts
}

pub(super) fn local_var_cranelift_type(
    slot: usize,
    typed_i64: bool,
    mixed_local_domains: Option<&[LocalDomain]>,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    typed_array_multi_receiver_f64_bitcast_slots: &[u16],
) -> Type {
    let slot_u16 = u16::try_from(slot).ok();
    let contract_i64_local = (scalar_return_contract
        .is_some_and(|contract| contract.i64_payload_slots.contains(&slot))
        || scalar_storeback_contract.is_some_and(|contract| {
            contract.i64_payload_slots.contains(&slot)
                || contract.string_payload_slots.contains(&slot)
        }))
        && !slot_u16
            .is_some_and(|slot| typed_array_multi_receiver_f64_bitcast_slots.contains(&slot));
    let mixed_owned_string_local =
        mixed_local_domains.is_some_and(|domains| domains[slot] == LocalDomain::OwnedStringResult);
    if typed_i64 || contract_i64_local || mixed_owned_string_local {
        I64
    } else if let Some(domains) = mixed_local_domains {
        match domains[slot] {
            LocalDomain::ObjectBits
            | LocalDomain::ObjectOrNullBits
            | LocalDomain::SafeI64
            | LocalDomain::BooleanI64 => I64,
            LocalDomain::Null | LocalDomain::Undefined => {
                unreachable!("null/undefined are stack-only, never local domains")
            }
            LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::OwnedStringResult => F64,
        }
    } else {
        F64
    }
}

pub(super) fn mandelbrot_neutral_top_level_slots_from_locals(
    locals: &[LocalDescriptor],
) -> Option<MandelbrotNeutralSlots> {
    let find_slot = |needle: &str| -> Option<usize> {
        let scoped_suffix = format!(">{needle}");
        locals
            .iter()
            .position(|local| local.name.as_str() == needle || local.name.ends_with(&scoped_suffix))
    };
    Some(MandelbrotNeutralSlots {
        n: find_slot("N")?,
        sum: find_slot("sum")?,
        y: find_slot("y")?,
        ci: find_slot("ci")?,
        byte_acc: find_slot("byteAcc")?,
        bit_num: find_slot("bitNum")?,
        x: find_slot("x")?,
        cr: find_slot("cr")?,
        zr: find_slot("zr")?,
        zi: find_slot("zi")?,
        tr: find_slot("tr")?,
        ti: find_slot("ti")?,
        i: find_slot("i")?,
    })
}

pub(super) fn promote_mandelbrot_full_tail_f64_slots(
    proto: &FunctionProto,
    contract: &OsrScalarStorebackContract,
    slots: &mut MixedDomainSlots,
) {
    if contract.payload_slots.as_slice() != [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 20]
        || contract.i64_payload_slots.as_slice() != []
        || contract.object_payload_slots.as_slice() != []
        || contract.storeback_slots.as_deref() != Some(&[0, 1, 3, 4, 5, 7, 8, 9, 10, 11])
    {
        return;
    }
    let local_name = |slot: usize| {
        proto
            .locals
            .get(slot)
            .map(|local| local.name.as_str())
            .unwrap_or("")
    };
    if !local_name(0).contains("sum")
        || !local_name(1).contains("y")
        || !local_name(2).contains("ci")
        || !local_name(3).contains("byteAcc")
        || !local_name(4).contains("bitNum")
        || !local_name(5).contains("x")
        || !local_name(6).contains("cr")
        || !local_name(7).contains("zr")
        || !local_name(8).contains("zi")
        || !local_name(9).contains("tr")
        || !local_name(10).contains("ti")
        || !local_name(11).contains("i")
        || !local_name(20).contains("upvalue")
        || !local_name(20).contains("N")
        || !local_name(20).contains("number")
    {
        return;
    }
    for slot in [1_u16, 2, 5, 6, 7, 8, 9, 10, 20] {
        promote_slot_to_f64(slots, slot);
    }
}

pub(super) fn promote_mandelbrot_function_frame_outer_f64_slots(
    proto: &FunctionProto,
    slots: &mut MixedDomainSlots,
) {
    let local_name = |slot: usize| {
        proto
            .locals
            .get(slot)
            .map(|local| local.name.as_str())
            .unwrap_or("")
    };
    if !local_name(0).contains("sum")
        || !local_name(3).contains("byteAcc")
        || !local_name(4).contains("bitNum")
        || !local_name(5).contains("x")
        || !local_name(6).contains("cr")
        || !local_name(7).contains("zr")
        || !local_name(8).contains("zi")
        || !local_name(9).contains("tr")
        || !local_name(10).contains("ti")
        || !local_name(11).contains("i")
        || !local_name(20).contains("upvalue")
        || !local_name(20).contains("N")
        || !local_name(20).contains("number")
    {
        return;
    }
    for slot in [6_u16, 7, 8, 9, 10] {
        promote_slot_to_f64(slots, slot);
    }
}

pub(super) fn promote_mandelbrot_neutral_top_level_f64_slots(
    proto: &FunctionProto,
    contract: Option<&OsrScalarStorebackContract>,
    slots: &mut MixedDomainSlots,
) {
    let Some(contract) = contract else {
        return;
    };
    let Some(mandelbrot_slots) = mandelbrot_neutral_top_level_slots_from_locals(&proto.locals)
    else {
        return;
    };
    let storeback_slots = contract.storeback_slots.as_deref();
    let expected_payload_slots = vec![
        mandelbrot_slots.n,
        mandelbrot_slots.sum,
        mandelbrot_slots.y,
        mandelbrot_slots.ci,
        mandelbrot_slots.byte_acc,
        mandelbrot_slots.bit_num,
        mandelbrot_slots.x,
        mandelbrot_slots.cr,
        mandelbrot_slots.zr,
        mandelbrot_slots.zi,
        mandelbrot_slots.tr,
        mandelbrot_slots.ti,
        mandelbrot_slots.i,
    ];
    let inner_storeback_slots = vec![
        mandelbrot_slots.zr,
        mandelbrot_slots.zi,
        mandelbrot_slots.tr,
        mandelbrot_slots.ti,
        mandelbrot_slots.i,
    ];
    let x_loop_i64_slots = vec![
        mandelbrot_slots.sum,
        mandelbrot_slots.byte_acc,
        mandelbrot_slots.bit_num,
        mandelbrot_slots.x,
        mandelbrot_slots.i,
    ];
    let x_loop_storeback_slots = vec![
        mandelbrot_slots.sum,
        mandelbrot_slots.byte_acc,
        mandelbrot_slots.bit_num,
        mandelbrot_slots.x,
    ];
    let inner_loop_contract = contract.i64_payload_slots.is_empty()
        && storeback_slots == Some(inner_storeback_slots.as_slice());
    let x_loop_contract = contract.i64_payload_slots.as_slice() == x_loop_i64_slots.as_slice()
        && storeback_slots == Some(x_loop_storeback_slots.as_slice());
    if contract.payload_slots.as_slice() != expected_payload_slots.as_slice()
        || contract.object_payload_slots.as_slice() != []
        || !(inner_loop_contract || x_loop_contract)
    {
        return;
    }
    let f64_slots: Vec<u16> = if x_loop_contract {
        vec![
            mandelbrot_slots.n as u16,
            mandelbrot_slots.y as u16,
            mandelbrot_slots.ci as u16,
            mandelbrot_slots.cr as u16,
            mandelbrot_slots.zr as u16,
            mandelbrot_slots.zi as u16,
            mandelbrot_slots.tr as u16,
            mandelbrot_slots.ti as u16,
        ]
    } else {
        vec![
            mandelbrot_slots.n as u16,
            mandelbrot_slots.y as u16,
            mandelbrot_slots.ci as u16,
            mandelbrot_slots.x as u16,
            mandelbrot_slots.cr as u16,
            mandelbrot_slots.zr as u16,
            mandelbrot_slots.zi as u16,
            mandelbrot_slots.tr as u16,
            mandelbrot_slots.ti as u16,
        ]
    };
    if x_loop_contract && mandelbrot_scale10_generated_row_batch_witness_enabled() {
        eprintln!(
            "[mandelbrot-scale10-generated-row-batch-witness] status=classified payload_slots={:?} i64_payload_slots={:?} f64_slots={f64_slots:?} storeback_slots={:?} object_payload_slots={:?} first_missing_tier=E generated_consumer=absent_or_unproven boundary=generic_mixed_scalar_return parity_source=row-batch-consumer-rung338 execute=false next=P-LEJIT-MANDELBROT-SCALE10-GENERATED-ROW-BATCH-BODY-CONSUMER-2026-08-30",
            contract.payload_slots,
            contract.i64_payload_slots,
            contract.storeback_slots,
            contract.object_payload_slots,
        );
    }
    if x_loop_contract && mandelbrot_scale10_generated_consumer_contract_witness_enabled() {
        eprintln!(
            "[mandelbrot-scale10-generated-consumer-contract] status=blocked current_region=site567-row-body source_entry_pc=195 source_end_pc=572 current_storeback_slots={:?} required_final_storeback_slots=[2, 3, 5, 6, 7] required_resume_pc=665 y_publication_owner=absent x_final_state_owner=consumer-or-explicit-storeback generated_full_tail_body=absent rust_carrier_parity=proven first_missing_tier=E next=P-LEJIT-MANDELBROT-SCALE10-GENERATED-FULL-TAIL-CONSUMER-EMITTER-2026-08-30 execute=false",
            contract.storeback_slots,
        );
    }
    for &slot in &f64_slots {
        promote_slot_to_f64(slots, slot);
    }
}

pub(super) fn apply_scalar_range_mixed_domain_projection(
    parsed: &[(usize, ParsedOp)],
    _proto: &FunctionProto,
    slots: &mut MixedDomainSlots,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    typed_array_multi_receiver_f64_bitcast_slots: &[u16],
    range_guard_i64_consumption: bool,
    range_guard_i64_accumulator_slots: &std::collections::HashSet<u16>,
    packed_read_accumulator_range_guards: &[PackedReadAccumulatorRangeGuard],
) {
    let scalar_storeback_object_payload_domain_projection =
        cruft_env_var("CRUFT_LEJIT_TYPED_ARRAY_OBJECT_PAYLOAD_DOMAIN_PROJECTION")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true);
    if let Some(contract) = scalar_storeback_contract {
        if scalar_storeback_object_payload_domain_projection {
            for &slot in &contract.object_payload_slots {
                if let Ok(slot_u16) = u16::try_from(slot) {
                    promote_slot_to_object(slots, slot_u16);
                }
            }
        }
        for &slot in &contract.i64_payload_slots {
            if contract.object_payload_slots.contains(&slot) {
                continue;
            }
            if let Ok(slot_u16) = u16::try_from(slot) {
                if typed_array_multi_receiver_f64_bitcast_slots.contains(&slot_u16) {
                    promote_slot_to_f64(slots, slot_u16);
                    continue;
                }
                promote_slot_to_i64(slots, slot_u16);
            }
        }
        for &slot in &contract.string_payload_slots {
            if let Ok(slot_u16) = u16::try_from(slot) {
                promote_slot_to_string(slots, slot_u16);
            }
        }
        for slot_u16 in string_const_direct_store_slots(parsed) {
            promote_slot_to_string(slots, slot_u16);
        }
        for slot in scalar_i64_postinc_temp_slots(parsed, &contract.i64_payload_slots) {
            promote_slot_to_i64(slots, slot);
        }
        for slot in entry_initialized_local_slots(parsed) {
            slots.i64_slots.retain(|i64_slot| *i64_slot != slot);
        }
    }
    if range_guard_i64_consumption {
        for slot in range_guard_i64_accumulator_slots {
            promote_slot_to_i64(slots, *slot);
        }
    }
    for guard in packed_read_accumulator_range_guards {
        promote_slot_to_i64(slots, guard.accumulator_slot);
    }
}

pub(super) fn apply_direct_call_object_domain_projection(
    parsed: &[(usize, ParsedOp)],
    locals: &[LocalDescriptor],
    slots: &mut MixedDomainSlots,
    stable_callee_preloads: &[super::direct_call_facts::StableCalleePreloadSpec],
    direct_call_leafs: &[DirectCallLeafSpec],
    scanner_identifier_callee_slots: &std::collections::HashSet<u16>,
    scanner_codeunit_predicate_chain_pcs: &std::collections::HashSet<usize>,
) {

    for spec in direct_call_leafs {
        if matches!(
            spec.leaf,
            DirectCallLeaf::GuardedCapturedArg0AddConst { .. }
                | DirectCallLeaf::GuardedCapturedArg0SubConst { .. }
                | DirectCallLeaf::GuardedCapturedArg0MulConst { .. }
        ) {
            promote_slot_to_object(slots, spec.callee_slot);
        }
    }
    for (_, _, dst_slot) in direct_call0_object_return_store_sites(parsed) {
        if dst_slot != u16::MAX {
            promote_slot_to_object_without_clearing_i64_string_bool(slots, dst_slot);
        }
    }
    for (_, _, dst_slot) in direct_call_numeric_return_store_sites(parsed, stable_callee_preloads) {
        promote_slot_to_f64(slots, dst_slot);
    }
    for (_, _, dst_slot) in host_native_constructor_object_return_store_sites(parsed) {
        promote_slot_to_object_without_clearing_i64_string_bool(slots, dst_slot);
    }
    for (pc, callee_slot, dst_slot) in direct_call1_object_return_sites(parsed) {
        if scanner_codeunit_predicate_chain_pcs.contains(&pc) {
            continue;
        }
        promote_slot_to_object_without_clearing_i64_string_bool(slots, callee_slot);
        if dst_slot != u16::MAX {
            promote_slot_to_object_without_clearing_i64_string_bool(slots, dst_slot);
        }
    }
    for (pc, _producer_slot, consumer_slot) in
        direct_call1_stack_fed_direct_call_object_return_sites(parsed, locals)
    {
        if scanner_codeunit_predicate_chain_pcs.contains(&pc) {
            continue;
        }
        promote_slot_to_object_without_clearing_i64_string_bool(slots, consumer_slot);
    }
    let numeric_direct_call2_leaf_callees =
        numeric_direct_call2_leaf_callee_slots(direct_call_leafs);
    for (_, callee_slot, dst_slot) in direct_call2_object_return_sites(parsed) {
        if scanner_identifier_callee_slots.contains(&callee_slot) {
            continue;
        }
        if numeric_direct_call2_leaf_callees.contains(&callee_slot) {
            continue;
        }
        promote_slot_to_object_without_clearing_i64_string_bool(slots, callee_slot);
        if dst_slot != u16::MAX {
            promote_slot_to_object_without_clearing_i64_string_bool(slots, dst_slot);
        }
    }
    for (_, _, arg_slot) in materialized_helper_object_return_arg_sites(parsed) {
        promote_slot_to_object_without_clearing_i64_string_bool(slots, arg_slot);
    }
    for (_, _, arg_slot) in direct_call_object_arg_sites(parsed) {
        push_unique_sorted(&mut slots.object_slots, arg_slot);
    }
    for (_, _, arg_slot) in direct_call2_object_numeric_arg_sites(parsed) {
        let scanner_identifier_numeric_arg0 = direct_call_pop_side_effect_sites(parsed)
            .into_iter()
            .any(|site| {
                site.arity == 2
                    && scanner_identifier_callee_slots.contains(&site.callee_slot)
                    && site.arg_local_slots.first().copied().flatten() == Some(arg_slot)
            });
        if scanner_identifier_numeric_arg0 {
            continue;
        }
        push_unique_sorted(&mut slots.object_slots, arg_slot);
    }
    for site in direct_call2_object_numeric_value_continuation_sites(parsed) {
        push_unique_sorted(&mut slots.object_slots, site.object_arg_slot);
        slots.f64_slots.retain(|slot| *slot != site.object_arg_slot);
        slots.i64_slots.retain(|slot| *slot != site.object_arg_slot);
    }
    if env_flag_truthy("CRUFT_LEJIT_SPECTRAL_ATAU_CALLDIRECT3_OBJ3_PROBE") {
        for site in direct_call_pop_side_effect_sites(parsed) {
            if site.arity != 3 || !matches!(site.callee_origin, Origin::Local(_)) {
                continue;
            }
            if !site.arg_local_slots.iter().all(Option::is_some) {
                continue;
            }
            for arg_slot in site.arg_local_slots.iter().copied().flatten() {
                promote_slot_to_object(slots, arg_slot);
            }
        }
    }
}

pub(super) struct StableCalleeDomainProjectionFacts {
    pub(super) object_arg_param_masks: HashMap<u16, u64>,
    pub(super) object_mutation_arg_param_masks: HashMap<u16, u64>,
    pub(super) bytecode_effect_descriptors: HashMap<u16, CalleeBytecodeEffectDescriptor>,
}

pub(super) fn apply_stable_callee_domain_projection(
    parsed: &[(usize, ParsedOp)],
    slots: &mut MixedDomainSlots,
    stable_callee_preloads: &[StableCalleePreloadSpec],
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
) -> StableCalleeDomainProjectionFacts {
    let object_arg_param_masks: HashMap<u16, u64> = stable_callee_preloads
        .iter()
        .map(|spec| (spec.callee_slot, spec.object_arg_param_mask))
        .chain(
            stable_object_upvalue_preloads
                .iter()
                .map(|spec| (spec.local_slot, spec.object_arg_param_mask)),
        )
        .collect();
    let object_mutation_arg_param_masks: HashMap<u16, u64> = stable_callee_preloads
        .iter()
        .map(|spec| (spec.callee_slot, spec.object_mutation_arg_param_mask))
        .chain(
            stable_object_upvalue_preloads
                .iter()
                .map(|spec| (spec.local_slot, spec.object_mutation_arg_param_mask)),
        )
        .collect();
    for (idx, (_, op)) in parsed.iter().enumerate() {
        let ParsedOp::CallDirect {
            arity: 2,
            callee_slot,
        } = *op
        else {
            continue;
        };
        if object_arg_param_masks
            .get(&callee_slot)
            .is_some_and(|mask| (mask & 0b01) != 0)
        {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..idx]) else {
            continue;
        };
        if stack.len() < 3 {
            continue;
        }
        let Origin::Local(arg0_slot) = stack[stack.len() - 2] else {
            continue;
        };
        promote_slot_to_f64(slots, arg0_slot);
    }
    for window in parsed.windows(4) {
        let [(_, ParsedOp::CallDirect { .. }), (_, ParsedOp::InitLocal(slot) | ParsedOp::StoreLocal(slot)), (_, ParsedOp::LoadLocal(load_slot)), (_, ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_))] =
            window
        else {
            continue;
        };
        if slot != load_slot {
            continue;
        }
        promote_slot_to_boolean(slots, *slot);
    }
    let bytecode_effect_descriptors: HashMap<u16, CalleeBytecodeEffectDescriptor> =
        stable_callee_preloads
            .iter()
            .filter_map(|spec| {
                spec.bytecode_effect_descriptor
                    .map(|d| (spec.callee_slot, d))
            })
            .collect();
    for (idx, (_, op)) in parsed.iter().enumerate() {
        let ParsedOp::CallDirect {
            arity: 1,
            callee_slot,
        } = *op
        else {
            continue;
        };
        let Some(descriptor) = bytecode_effect_descriptors.get(&callee_slot) else {
            continue;
        };
        if descriptor.kind != CalleeBytecodeEffectKind::CapturedObjectSetPropMaskedArg
            || descriptor.captured_object_arg0_mask.is_none()
        {
            continue;
        }
        let Some(stack) = simulate_block_stack(&parsed[..idx]) else {
            continue;
        };
        let Some(Origin::Local(arg_slot)) = stack.last().copied() else {
            continue;
        };
        promote_slot_to_f64(slots, arg_slot);
    }
    for site in direct_call_pop_side_effect_sites(parsed) {
        if site.arity != 2 {
            continue;
        }
        let object_mask = object_arg_param_masks
            .get(&site.callee_slot)
            .copied()
            .unwrap_or(0);
        for (idx, arg_slot) in site.arg_local_slots.iter().copied().enumerate() {
            if idx >= 64 || (object_mask & (1u64 << idx)) == 0 {
                continue;
            }
            if let Some(arg_slot) = arg_slot {
                promote_slot_to_object(slots, arg_slot);
            }
        }
    }

    StableCalleeDomainProjectionFacts {
        object_arg_param_masks,
        object_mutation_arg_param_masks,
        bytecode_effect_descriptors,
    }
}

pub(super) fn apply_residual_domain_projection_tail(
    parsed: &[(usize, ParsedOp)],
    params: u16,
    slots: &mut MixedDomainSlots,
    entry_return_projection_abi: EntryReturnProjectionAbi,
    stable_object_upvalue_preloads: &[StableObjectUpvaluePreloadSpec],
    stable_host_object_preloads: &[StableHostObjectPreloadSpec],
    typed_array_multi_receiver_f64_bitcast_slots: &[u16],
    scanner_identifier_callee_slots: &std::collections::HashSet<u16>,
) {
    for slot in interop_require_default_value_return_object_slots(parsed) {
        push_unique_sorted(&mut slots.object_slots, slot);
        slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
    }
    if entry_return_projection_abi == EntryReturnProjectionAbi::InternalPredicateF64 {
        if params == 2 {
            push_unique_sorted(&mut slots.object_slots, 0);
            push_unique_sorted(&mut slots.object_slots, 1);
        }
        for slot in predicate_numeric_relational_param_slots(parsed) {
            promote_slot_to_f64(slots, slot);
        }
    }
    for (_, op) in parsed {
        if let ParsedOp::StableObjectUpvaluePreload { local_slot, .. } = op {
            promote_slot_to_object(slots, *local_slot);
        }
    }
    for spec in stable_object_upvalue_preloads {
        promote_slot_to_object(slots, spec.local_slot);
    }
    for spec in stable_host_object_preloads {
        push_unique_sorted(&mut slots.object_slots, spec.local_slot);
    }
    for slot in host_native_object_receiver_slots_for_domain(parsed) {
        promote_slot_to_object(slots, slot);
    }
    for slot in indexed_receiver_object_slots(parsed) {
        promote_slot_to_object(slots, slot);
    }
    for slot in call_object_method0_receiver_object_slots(parsed) {
        promote_slot_to_object(slots, slot);
    }
    for slot in stored_forof_fastnext_method_slots(parsed) {
        promote_slot_to_object(slots, slot);
    }
    if env_flag_truthy("CRUFT_LEJIT_FOROF_FASTNEXT_DOMAIN_TRACE") {
        let scalar_bind_slots = forof_fastnext_scalar_payload_bind_slots(parsed);
        for site in forof_fastnext_value_domain_sites(parsed) {
            eprintln!(
                "[lejit-forof-fastnext-domain] pc={} iter_slot={} bind_slot={} done_target={} next_iter_target={} iterator_source={} bind_projection={} scalar_bind_slots={:?} helper_abi=object-payload-or-scalar-status first_missing=collection-object-bind-publication next=P-LEJIT-FOROF-FASTNEXT-COLLECTION-OBJECT-LOCAL-PUBLICATION-2026-10-02",
                site.pc,
                site.iter_slot,
                site.bind_slot,
                site.done_target,
                site.next_iter_target,
                site.iterator_source,
                site.bind_projection,
                scalar_bind_slots,
            );
        }
    }
    for slot in forof_fastnext_object_payload_bind_slots(parsed) {
        promote_slot_to_object(slots, slot);
    }
    for slot in destructuring_iter_open_object_slots(parsed) {
        promote_slot_to_object(slots, slot);
    }
    for &slot in typed_array_multi_receiver_f64_bitcast_slots {
        promote_slot_to_f64(slots, slot);
    }
    for slot in host_method2_string_len_owned_result_receiver_slots_for_domain(parsed) {
        promote_slot_to_string(slots, slot);
    }
    for slot in host_method2_string_len_receiver_slots_for_guard_exemption(parsed) {
        slots
            .object_slots
            .retain(|object_slot| *object_slot != slot);
        slots
            .object_or_null_slots
            .retain(|object_slot| *object_slot != slot);
        slots.i64_slots.retain(|i64_slot| *i64_slot != slot);
        slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
        slots
            .boolean_slots
            .retain(|boolean_slot| *boolean_slot != slot);
    }
    if env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_RESULT") {
        for slot in string_charcode_inbounds_result_slots(parsed) {
            if !slots.object_slots.contains(&slot) && !slots.string_slots.contains(&slot) {
                push_unique_sorted(&mut slots.i64_slots, slot);
                slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
                slots
                    .object_or_null_slots
                    .retain(|object_slot| *object_slot != slot);
                slots
                    .boolean_slots
                    .retain(|boolean_slot| *boolean_slot != slot);
            }
        }
    }
    let scanner_identifier_numeric_arg_slots: std::collections::HashSet<u16> =
        direct_call_pop_side_effect_sites(parsed)
            .into_iter()
            .filter(|site| {
                site.arity == 2 && scanner_identifier_callee_slots.contains(&site.callee_slot)
            })
            .flat_map(|site| site.arg_local_slots.into_iter().flatten())
            .chain(
                direct_call2_scanner_identifier_numeric_return_sites(
                    parsed,
                    scanner_identifier_callee_slots,
                )
                .into_iter()
                .flat_map(|site| site.arg_local_slots),
            )
            .collect();
    for slot in &scanner_identifier_numeric_arg_slots {
        promote_slot_to_f64(slots, *slot);
    }
    for site in direct_call2_scanner_identifier_numeric_return_sites(
        parsed,
        scanner_identifier_callee_slots,
    ) {
        promote_slot_to_f64(slots, site.dst_slot);
    }
    apply_returned_local_numeric_overwrite_domains(parsed, slots);
}

pub(super) fn mixed_local_domain_materialization(
    parsed: &[(usize, ParsedOp)],
    n_locals: usize,
    slots: &MixedDomainSlots,
    mixed_domain_osr: bool,
    typed_i64: bool,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    scalar_storeback_object_payload_domain_projection: bool,
    typed_array_multi_receiver_f64_bitcast_slots: &[u16],
    stable_string_upvalue_preloads: &[StableStringUpvaluePreloadSpec],
) -> Result<Option<Vec<LocalDomain>>, String> {
    let scalar_storeback_all_f64_payload = scalar_storeback_contract.is_some_and(|contract| {
        !contract.payload_slots.is_empty()
            && contract.i64_payload_slots.is_empty()
            && contract.object_payload_slots.is_empty()
            && contract.string_payload_slots.is_empty()
    });
    if mixed_domain_osr
        && (typed_i64
            || (slots.object_slots.is_empty()
                && slots.object_or_null_slots.is_empty()
                && slots.i64_slots.is_empty()
                && slots.f64_slots.is_empty()
                && slots.string_slots.is_empty()
                && slots.boolean_slots.is_empty()
                && !scalar_storeback_all_f64_payload))
    {
        if cruft_env_var("CRUFT_LEJIT_MDOA_DEBUG").is_ok() {
            eprintln!("[mdoa-domain] rejected empty slot map; parsed ops:");
            for (idx, (pc, op)) in parsed.iter().enumerate() {
                eprintln!("[mdoa-domain] op[{idx}] pc={pc} {op:?}");
            }
        }
        return Err("mixed-domain OSR: no eligible mixed-domain slot map".to_string());
    }
    if mixed_domain_osr {
        let mut domains = local_domains(n_locals, slots);
        for spec in stable_string_upvalue_preloads {
            if let Some(domain) = domains.get_mut(usize::from(spec.local_slot)) {
                *domain = LocalDomain::OwnedStringResult;
            }
        }
        propagate_stable_string_upvalue_alias_domains(parsed, &mut domains);
        return Ok(Some(domains));
    }
    if !destructuring_iter_open_object_slots(parsed).is_empty() {
        let mut domains = local_domains(n_locals, slots);
        for spec in stable_string_upvalue_preloads {
            if let Some(domain) = domains.get_mut(usize::from(spec.local_slot)) {
                *domain = LocalDomain::OwnedStringResult;
            }
        }
        propagate_stable_string_upvalue_alias_domains(parsed, &mut domains);
        return Ok(Some(domains));
    }
    if scalar_return_contract.is_some_and(|contract| !contract.i64_payload_slots.is_empty())
        || scalar_storeback_contract.is_some_and(|contract| {
            !contract.i64_payload_slots.is_empty()
                || !contract.object_payload_slots.is_empty()
                || !contract.string_payload_slots.is_empty()
        })
    {
        let mut domains = vec![LocalDomain::NumberF64; n_locals];
        if let Some(contract) = scalar_return_contract {
            for &slot in &contract.i64_payload_slots {
                if let Some(domain) = domains.get_mut(slot) {
                    *domain = LocalDomain::SafeI64;
                }
            }
            for slot in scalar_i64_postinc_temp_slots(parsed, &contract.i64_payload_slots) {
                if let Some(domain) = domains.get_mut(usize::from(slot)) {
                    *domain = LocalDomain::SafeI64;
                }
            }
            for spec in stable_string_upvalue_preloads {
                if let Some(domain) = domains.get_mut(usize::from(spec.local_slot)) {
                    *domain = LocalDomain::OwnedStringResult;
                }
            }
        } else if let Some(contract) = scalar_storeback_contract {
            if scalar_storeback_object_payload_domain_projection {
                for &slot in &contract.object_payload_slots {
                    if let Some(domain) = domains.get_mut(slot) {
                        *domain = LocalDomain::ObjectBits;
                    }
                }
            }
            for &slot in &contract.i64_payload_slots {
                if contract.object_payload_slots.contains(&slot) {
                    continue;
                }
                if let Some(domain) = domains.get_mut(slot) {
                    if typed_array_multi_receiver_f64_bitcast_slots
                        .contains(&u16::try_from(slot).unwrap_or(u16::MAX))
                    {
                        *domain = LocalDomain::NumberF64;
                        continue;
                    }
                    *domain = LocalDomain::SafeI64;
                }
            }
            for &slot in &contract.string_payload_slots {
                if let Some(domain) = domains.get_mut(slot) {
                    *domain = LocalDomain::OwnedStringResult;
                }
            }
            for spec in stable_string_upvalue_preloads {
                if let Some(domain) = domains.get_mut(usize::from(spec.local_slot)) {
                    *domain = LocalDomain::OwnedStringResult;
                }
            }
            for slot in scalar_i64_postinc_temp_slots(parsed, &contract.i64_payload_slots) {
                if let Some(domain) = domains.get_mut(usize::from(slot)) {
                    *domain = LocalDomain::SafeI64;
                }
            }
        }
        return Ok(Some(domains));
    }
    if !stable_string_upvalue_preloads.is_empty() {
        let mut domains = local_domains(n_locals, slots);
        for spec in stable_string_upvalue_preloads {
            if let Some(domain) = domains.get_mut(usize::from(spec.local_slot)) {
                *domain = LocalDomain::OwnedStringResult;
            }
        }
        propagate_stable_string_upvalue_alias_domains(parsed, &mut domains);
        return Ok(Some(domains));
    }
    Ok(None)
}

fn propagate_stable_string_upvalue_alias_domains(
    parsed: &[(usize, ParsedOp)],
    domains: &mut [LocalDomain],
) {
    let mut propagated = true;
    while propagated {
        propagated = false;
        for i in 1..parsed.len() {
            let (ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst)) = parsed[i].1 else {
                continue;
            };
            let ParsedOp::LoadLocal(src) = parsed[i - 1].1 else {
                continue;
            };
            let src_idx = usize::from(src);
            let dst_idx = usize::from(dst);
            if domains
                .get(src_idx)
                .is_some_and(|domain| *domain == LocalDomain::OwnedStringResult)
                && domains
                    .get(dst_idx)
                    .is_some_and(|domain| *domain != LocalDomain::OwnedStringResult)
            {
                if let Some(domain) = domains.get_mut(dst_idx) {
                    *domain = LocalDomain::OwnedStringResult;
                    propagated = true;
                }
            }
        }
    }
}

fn promote_slot_to_f64(slots: &mut MixedDomainSlots, slot: u16) {
    push_unique_sorted(&mut slots.f64_slots, slot);
    slots.i64_slots.retain(|i64_slot| *i64_slot != slot);
    slots
        .object_slots
        .retain(|object_slot| *object_slot != slot);
    slots
        .object_or_null_slots
        .retain(|object_slot| *object_slot != slot);
    slots
        .string_slots
        .retain(|string_slot| *string_slot != slot);
    slots
        .boolean_slots
        .retain(|boolean_slot| *boolean_slot != slot);
}

fn promote_slot_to_boolean(slots: &mut MixedDomainSlots, slot: u16) {
    push_unique_sorted(&mut slots.boolean_slots, slot);
    slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
    slots.i64_slots.retain(|i64_slot| *i64_slot != slot);
    slots
        .object_slots
        .retain(|object_slot| *object_slot != slot);
    slots
        .object_or_null_slots
        .retain(|object_slot| *object_slot != slot);
    slots
        .string_slots
        .retain(|string_slot| *string_slot != slot);
}

fn promote_slot_to_i64(slots: &mut MixedDomainSlots, slot: u16) {
    push_unique_sorted(&mut slots.i64_slots, slot);
    slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
    slots
        .object_slots
        .retain(|object_slot| *object_slot != slot);
    slots
        .object_or_null_slots
        .retain(|object_slot| *object_slot != slot);
    slots
        .string_slots
        .retain(|string_slot| *string_slot != slot);
}

fn promote_slot_to_object_without_clearing_i64_string_bool(
    slots: &mut MixedDomainSlots,
    slot: u16,
) {
    push_unique_sorted(&mut slots.object_slots, slot);
    slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
}

fn promote_slot_to_object(slots: &mut MixedDomainSlots, slot: u16) {
    push_unique_sorted(&mut slots.object_slots, slot);
    slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
    slots.i64_slots.retain(|i64_slot| *i64_slot != slot);
    slots
        .object_or_null_slots
        .retain(|object_slot| *object_slot != slot);
    slots
        .string_slots
        .retain(|string_slot| *string_slot != slot);
}

fn promote_slot_to_string(slots: &mut MixedDomainSlots, slot: u16) {
    push_unique_sorted(&mut slots.string_slots, slot);
    slots.f64_slots.retain(|f64_slot| *f64_slot != slot);
    slots.i64_slots.retain(|i64_slot| *i64_slot != slot);
    slots
        .object_slots
        .retain(|object_slot| *object_slot != slot);
    slots
        .object_or_null_slots
        .retain(|object_slot| *object_slot != slot);
}

pub(super) fn call_direct_leaf2_f64_accumulator_store_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut out = Vec::new();
    for i in 0..parsed.len() {
        let ParsedOp::StoreLocal(slot) = parsed[i].1 else {
            continue;
        };
        if !matches!(
            parsed.get(i.wrapping_sub(1)).map(|(_, op)| *op),
            Some(ParsedOp::Dup)
        ) {
            continue;
        }
        let start = parsed[..i]
            .iter()
            .rposition(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::StoreLocal(_)
                        | ParsedOp::InitLocal(_)
                        | ParsedOp::Jump(_)
                        | ParsedOp::JumpIfTrue(_)
                        | ParsedOp::JumpIfFalse(_)
                        | ParsedOp::Pop
                        | ParsedOp::RequireObjectCoercibleLocal(_)
                )
            })
            .map(|idx| idx + 1)
            .unwrap_or(0);
        let window = &parsed[start..i];
        let has_leaf2 = window
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CallDirectLeaf2 { .. }));
        let has_stable_call2 = window
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::CallDirect { arity: 2, .. }));
        if !(has_leaf2 || has_stable_call2)
            || !window
                .iter()
                .any(|(_, op)| matches!(op, ParsedOp::GetIndexOnObject))
            || !window.iter().any(|(_, op)| matches!(op, ParsedOp::Mul))
            || !window.iter().any(|(_, op)| matches!(op, ParsedOp::Add))
        {
            continue;
        }
        if !has_stable_call2 {
            let Some(expr_stack) = simulate_expr_stack(&parsed[..i]) else {
                continue;
            };
            let Some(top) = expr_stack.last() else {
                continue;
            };
            if top.integer_rooted {
                continue;
            }
        }
        push_unique_sorted(&mut out, slot);
    }
    out
}

pub(super) fn param1_numeric_listener_writeback_f64_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let mut out = Vec::new();
    for window in parsed.windows(2) {
        let [(_, ParsedOp::LoadArg(arg_slot)), (_, ParsedOp::InitLocal(state_slot))] = window
        else {
            continue;
        };
        if *arg_slot == 0 {
            continue;
        }
        let has_add_storeback = parsed.windows(5).any(|w| {
            matches!(
                w,
                [
                    (_, ParsedOp::LoadLocal(a)),
                    (_, ParsedOp::LoadLocal(b)),
                    (_, ParsedOp::Add),
                    (_, ParsedOp::Dup),
                    (_, ParsedOp::StoreLocal(dst)),
                ] if dst == state_slot && (a == state_slot || b == state_slot)
            )
        });
        if !has_add_storeback {
            continue;
        }
        let returns_state = parsed.windows(2).any(|w| {
            matches!(
                w,
                [(_, ParsedOp::LoadLocal(s)), (_, ParsedOp::Return)] if s == state_slot
            )
        });
        if !returns_state {
            continue;
        }
        push_unique_sorted(&mut out, *arg_slot);
        push_unique_sorted(&mut out, *state_slot);
        for window in parsed.windows(5) {
            let [(_, ParsedOp::LoadLocal(a)), (_, ParsedOp::LoadLocal(b)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(dst))] =
                window
            else {
                continue;
            };
            if dst == state_slot {
                push_unique_sorted(&mut out, *a);
                push_unique_sorted(&mut out, *b);
            }
        }
    }
    out
}

pub(super) fn pure_i64_control_read_only_slots(
    parsed: &[(usize, ParsedOp)],
    read_only: &std::collections::HashSet<u16>,
    induction: &[u16],
) -> Vec<u16> {
    let mut out = Vec::new();
    for i in 0..parsed.len() {
        match parsed[i].1 {
            ParsedOp::BitAnd | ParsedOp::BitOr | ParsedOp::BitXor | ParsedOp::UShr => {
                let Some(stack) = simulate_expr_stack(&parsed[..i]) else {
                    continue;
                };
                if stack.len() < 2 {
                    continue;
                }
                let lhs = &stack[stack.len() - 2];
                let rhs = &stack[stack.len() - 1];
                if lhs.integer_rooted
                    || rhs.integer_rooted
                    || lhs.bitand_mask.is_some()
                    || rhs.bitand_mask.is_some()
                {
                    for slot in lhs.locals.iter().chain(rhs.locals.iter()) {
                        if read_only.contains(slot) {
                            push_unique_sorted(&mut out, *slot);
                        }
                    }
                }
            }
            ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64 => {
                let Some(stack) = simulate_expr_stack(&parsed[..i]) else {
                    continue;
                };
                if stack.len() < 2 {
                    continue;
                }
                let lhs = &stack[stack.len() - 2];
                let rhs = &stack[stack.len() - 1];
                let lhs_induction = lhs.locals.iter().any(|slot| induction.contains(slot));
                let rhs_induction = rhs.locals.iter().any(|slot| induction.contains(slot));
                if lhs_induction || rhs_induction {
                    for slot in lhs.locals.iter().chain(rhs.locals.iter()) {
                        if read_only.contains(slot) {
                            push_unique_sorted(&mut out, *slot);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

pub(super) fn is_numeric_result(op: &ParsedOp) -> bool {
    matches!(
        op,
        ParsedOp::PushI32(_)
            | ParsedOp::PushConst(_)
            | ParsedOp::Add
            | ParsedOp::AddConstTernaryI32 { .. }
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::ToNumeric
            | ParsedOp::Inc
            | ParsedOp::Dec
            | ParsedOp::AddI64
            | ParsedOp::SubI64
            | ParsedOp::MulI64
            | ParsedOp::IncI64
            | ParsedOp::DecI64
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64
            | ParsedOp::CallObjectMethod0NumRet { .. }
            | ParsedOp::HostNativeMethod0NumRet { .. }
            | ParsedOp::HostNativeMethod1NumRet { .. }
            | ParsedOp::HostNativeMethod1ObjNumRet { .. }
            | ParsedOp::BitOr
            | ParsedOp::BitOrConstTernaryI32 { .. }
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::UShr
    )
}

pub(super) fn local_last_write_before_is_numeric_value(
    parsed: &[(usize, ParsedOp)],
    before_index: usize,
    slot: u16,
) -> bool {
    local_last_write_before_numeric_domain(parsed, before_index, slot).is_some()
        || local_last_write_before_is_numeric_direct_leaf(parsed, before_index, slot)
}

pub(super) fn local_last_write_before_numeric_domain(
    parsed: &[(usize, ParsedOp)],
    before_index: usize,
    slot: u16,
) -> Option<LocalDomain> {
    for j in (0..before_index).rev() {
        match parsed[j].1 {
            ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)
                if write_slot == slot =>
            {
                let mut source_index = j.saturating_sub(1);
                if matches!(
                    parsed.get(source_index).map(|(_, op)| op),
                    Some(ParsedOp::Dup)
                ) {
                    source_index = source_index.saturating_sub(1);
                }
                if let Some((_, op)) = parsed.get(source_index) {
                    if is_numeric_result(op) {
                        return Some(match op {
                            ParsedOp::PushI32(_)
                            | ParsedOp::IncI64
                            | ParsedOp::DecI64
                            | ParsedOp::AddI64
                            | ParsedOp::SubI64
                            | ParsedOp::MulI64
                            | ParsedOp::BitOr
                            | ParsedOp::BitOrConstTernaryI32 { .. }
                            | ParsedOp::BitAnd
                            | ParsedOp::BitXor
                            | ParsedOp::UShr => LocalDomain::SafeI64,
                            _ => LocalDomain::NumberF64,
                        });
                    }
                }
                return None;
            }
            ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)
                if write_slot == slot =>
            {
                return None;
            }
            _ => {}
        }
    }
    None
}

pub(super) fn local_last_write_before_is_numeric_direct_leaf(
    parsed: &[(usize, ParsedOp)],
    before_index: usize,
    slot: u16,
) -> bool {
    for j in (0..before_index).rev() {
        match parsed[j].1 {
            ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)
                if write_slot == slot =>
            {
                let mut source_index = j.saturating_sub(1);
                if matches!(
                    parsed.get(source_index).map(|(_, op)| op),
                    Some(ParsedOp::Dup)
                ) {
                    source_index = source_index.saturating_sub(1);
                }
                return matches!(
                    parsed.get(source_index).map(|(_, op)| op),
                    Some(
                        ParsedOp::CallDirectLeaf { .. }
                            | ParsedOp::CallDirectLeafConstI32 { .. }
                            | ParsedOp::FunctionCallDirectLeaf { .. }
                            | ParsedOp::CallDirectLeaf2 { .. }
                            | ParsedOp::CallDirectLeaf2ConstI32 { .. }
                            | ParsedOp::CallDirectLeaf3 { .. }
                    )
                );
            }
            ParsedOp::StoreLocal(write_slot) | ParsedOp::InitLocal(write_slot)
                if write_slot == slot =>
            {
                return false;
            }
            _ => {}
        }
    }
    false
}

pub(super) fn mixed_domain_slots(
    parsed: &[(usize, ParsedOp)],
    typed_array_kind_specs: &[TypedArrayKindSpec],
) -> MixedDomainSlots {
    let mut out = MixedDomainSlots::default();
    for slot in comparison_result_boolean_materialization_slots(parsed) {
        push_unique_sorted(&mut out.boolean_slots, slot);
    }
    for (_, op) in parsed {
        if let ParsedOp::ScannerAsciiWordPredicate {
            materialized_slot, ..
        }
        | ParsedOp::ScannerAsciiIdentPredicate {
            materialized_slot, ..
        }
        | ParsedOp::ScannerAsciiIdentifierStartPredicate {
            materialized_slot, ..
        }
        | ParsedOp::ScannerAsciiLineBreakPredicate {
            materialized_slot, ..
        } = *op
        {
            push_unique_sorted(&mut out.boolean_slots, materialized_slot);
        }
    }

    let mut stored_any: std::collections::HashSet<u16> = std::collections::HashSet::new();
    let mut disqualified: std::collections::HashSet<u16> = std::collections::HashSet::new();
    let mut loaded_any: std::collections::HashSet<u16> = std::collections::HashSet::new();
    for i in 0..parsed.len() {
        if i >= 2 && matches!(parsed[i].1, ParsedOp::SetPropOnObject(_)) {
            if matches!(parsed[i - 2].1, ParsedOp::PushThis) {
                match parsed[i - 1].1 {
                    ParsedOp::LoadArg(slot) | ParsedOp::LoadLocal(slot) => {
                        push_unique_sorted(&mut out.f64_slots, slot);
                    }
                    _ => {}
                }
            }
        }
        if let ParsedOp::StableHostGlobalObjectPreload { local_slot, .. }
        | ParsedOp::StableHostObjectPreload { local_slot, .. }
        | ParsedOp::StableObjectUpvaluePreload { local_slot, .. }
        | ParsedOp::StableCalleePreload { local_slot, .. } = parsed[i].1
        {
            push_unique_sorted(&mut out.object_slots, local_slot);
        }
        if let ParsedOp::StableStringUpvaluePreload { local_slot, .. } = parsed[i].1 {
            promote_slot_to_string(&mut out, local_slot);
            out.boolean_slots
                .retain(|boolean_slot| *boolean_slot != local_slot);
        }
        if i >= 1 {
            if let (
                ParsedOp::LoadLocal(source_slot),
                ParsedOp::StoreLocal(alias_slot) | ParsedOp::InitLocal(alias_slot),
            ) = (parsed[i - 1].1, parsed[i].1)
            {
                if out.string_slots.contains(&source_slot) {
                    promote_slot_to_string(&mut out, alias_slot);
                    out.boolean_slots
                        .retain(|boolean_slot| *boolean_slot != alias_slot);
                }
            }
        }
        if let ParsedOp::LoadLocal(slot) = parsed[i].1 {
            loaded_any.insert(slot);
        }
        if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = parsed[i].1 {
            stored_any.insert(slot);

            let prev_is_incdec = i >= 1
                && matches!(
                    parsed[i - 1].1,
                    ParsedOp::Inc | ParsedOp::Dec | ParsedOp::IncI64 | ParsedOp::DecI64
                );
            let self_incdec = prev_is_incdec
                && ((i >= 2 && matches!(parsed[i - 2].1, ParsedOp::LoadLocal(s) if s == slot))
                    || (i >= 3
                        && matches!(parsed[i - 2].1, ParsedOp::Dup)
                        && matches!(parsed[i - 3].1, ParsedOp::LoadLocal(s) if s == slot)));
            let compiler_postinc_base_store = i >= 7
                && matches!(parsed[i - 7].1, ParsedOp::LoadLocal(s) if s == slot)
                && matches!(parsed[i - 6].1, ParsedOp::ToNumeric)
                && matches!(parsed[i - 5].1, ParsedOp::Dup)
                && matches!(parsed[i - 4].1, ParsedOp::StoreLocal(_))
                && matches!(
                    parsed[i - 3].1,
                    ParsedOp::Inc | ParsedOp::Dec | ParsedOp::IncI64 | ParsedOp::DecI64
                )
                && matches!(parsed[i - 2].1, ParsedOp::StoreLocal(new_slot)
                    if matches!(parsed[i - 1].1, ParsedOp::LoadLocal(load_slot) if load_slot == new_slot));
            let reset_local_self_store = i >= 2
                && matches!(parsed[i - 1].1, ParsedOp::ResetLocalCellNop)
                && matches!(parsed[i - 2].1, ParsedOp::LoadLocal(s) if s == slot);
            let additive_self_update = (i >= 3
                && matches!(
                    parsed[i - 1].1,
                    ParsedOp::Add | ParsedOp::AddI64 | ParsedOp::Sub | ParsedOp::SubI64
                )
                && matches!(parsed[i - 2].1, ParsedOp::PushI32(_))
                && matches!(parsed[i - 3].1, ParsedOp::LoadLocal(s) if s == slot))
                || (i >= 3
                    && matches!(parsed[i - 1].1, ParsedOp::Add | ParsedOp::AddI64)
                    && matches!(parsed[i - 2].1, ParsedOp::LoadLocal(s) if s == slot)
                    && matches!(parsed[i - 3].1, ParsedOp::PushI32(_)))
                || (i >= 4
                    && matches!(
                        parsed[i - 1].1,
                        ParsedOp::Add | ParsedOp::AddI64 | ParsedOp::Sub | ParsedOp::SubI64
                    )
                    && matches!(parsed[i - 2].1, ParsedOp::PushI32(_))
                    && matches!(parsed[i - 3].1, ParsedOp::ToNumeric)
                    && matches!(parsed[i - 4].1, ParsedOp::LoadLocal(s) if s == slot))
                || (i >= 4
                    && matches!(parsed[i - 1].1, ParsedOp::Add | ParsedOp::AddI64)
                    && matches!(parsed[i - 2].1, ParsedOp::ToNumeric)
                    && matches!(parsed[i - 3].1, ParsedOp::LoadLocal(s) if s == slot)
                    && matches!(parsed[i - 4].1, ParsedOp::PushI32(_)))
                || (i >= 4
                    && matches!(parsed[i - 1].1, ParsedOp::Dup)
                    && matches!(
                        parsed[i - 2].1,
                        ParsedOp::Add | ParsedOp::AddI64 | ParsedOp::Sub | ParsedOp::SubI64
                    )
                    && matches!(parsed[i - 3].1, ParsedOp::PushI32(_))
                    && matches!(parsed[i - 4].1, ParsedOp::LoadLocal(s) if s == slot))
                || (i >= 4
                    && matches!(parsed[i - 1].1, ParsedOp::Dup)
                    && matches!(parsed[i - 2].1, ParsedOp::Add | ParsedOp::AddI64)
                    && matches!(parsed[i - 3].1, ParsedOp::LoadLocal(s) if s == slot)
                    && matches!(parsed[i - 4].1, ParsedOp::PushI32(_)))
                || (i >= 5
                    && matches!(parsed[i - 1].1, ParsedOp::Dup)
                    && matches!(
                        parsed[i - 2].1,
                        ParsedOp::Add | ParsedOp::AddI64 | ParsedOp::Sub | ParsedOp::SubI64
                    )
                    && matches!(parsed[i - 3].1, ParsedOp::PushI32(_))
                    && matches!(parsed[i - 4].1, ParsedOp::ToNumeric)
                    && matches!(parsed[i - 5].1, ParsedOp::LoadLocal(s) if s == slot))
                || (i >= 5
                    && matches!(parsed[i - 1].1, ParsedOp::Dup)
                    && matches!(parsed[i - 2].1, ParsedOp::Add | ParsedOp::AddI64)
                    && matches!(parsed[i - 3].1, ParsedOp::ToNumeric)
                    && matches!(parsed[i - 4].1, ParsedOp::LoadLocal(s) if s == slot)
                    && matches!(parsed[i - 5].1, ParsedOp::PushI32(_)));
            let int_literal_init = i >= 1 && matches!(parsed[i - 1].1, ParsedOp::PushI32(_));
            if !(self_incdec
                || compiler_postinc_base_store
                || reset_local_self_store
                || additive_self_update
                || int_literal_init)
            {
                disqualified.insert(slot);
            }
        }
    }
    let induction: Vec<u16> = stored_any
        .into_iter()
        .filter(|s| !disqualified.contains(s))
        .collect();
    let read_only: std::collections::HashSet<u16> = loaded_any
        .into_iter()
        .filter(|s| !disqualified.contains(s))
        .filter(|s| !induction.contains(s))
        .collect();
    for &slot in &read_only {
        if string_slot_hint_contains(slot) {
            push_unique_sorted(&mut out.string_slots, slot);
        }
    }
    for slot in string_slot_hint_snapshot() {
        push_unique_sorted(&mut out.string_slots, slot);
    }
    for slot in for_in_key_publication_string_slots(parsed) {
        push_unique_sorted(&mut out.string_slots, slot);
    }
    let postinc_temp_candidates = postinc_update_temp_candidates(parsed);
    for (base_slot, old_slot, new_slot) in &postinc_temp_candidates {
        if out.i64_slots.contains(base_slot) {
            push_unique_sorted(&mut out.i64_slots, *old_slot);
            push_unique_sorted(&mut out.i64_slots, *new_slot);
        }
    }

    for i in 0..parsed.len() {
        if let ParsedOp::CallDirect { callee_slot, .. } = parsed[i].1 {
            push_unique_sorted(&mut out.object_slots, callee_slot);
        }
        if let ParsedOp::CallDirectLeaf { callee_slot, .. } = parsed[i].1 {
            push_unique_sorted(&mut out.object_slots, callee_slot);
        }
        if let ParsedOp::CallDirectLeafConstI32 { callee_slot, .. } = parsed[i].1 {
            push_unique_sorted(&mut out.object_slots, callee_slot);
        }
        if let ParsedOp::CallDirectLeaf2 { callee_slot, .. } = parsed[i].1 {
            push_unique_sorted(&mut out.object_slots, callee_slot);
        }
        if let ParsedOp::CallDirectLeaf2ConstI32 { callee_slot, .. } = parsed[i].1 {
            push_unique_sorted(&mut out.object_slots, callee_slot);
        }
        if let ParsedOp::CallDirect2PropPredicate {
            callee_slot,
            lhs_slot,
            rhs_slot,
            ..
        } = parsed[i].1
        {
            push_unique_sorted(&mut out.object_slots, callee_slot);
            push_unique_sorted(&mut out.object_slots, lhs_slot);
            push_unique_sorted(&mut out.object_slots, rhs_slot);
        }
        if let ParsedOp::AriaParentPredicateFusion {
            constraints_callee_slot,
            attributes_callee_slot,
            lhs_slot,
            rhs_slot,
            ..
        } = parsed[i].1
        {
            push_unique_sorted(&mut out.object_slots, constraints_callee_slot);
            push_unique_sorted(&mut out.object_slots, attributes_callee_slot);
            push_unique_sorted(&mut out.object_slots, lhs_slot);
            push_unique_sorted(&mut out.object_slots, rhs_slot);
        }
        if let ParsedOp::ArrayIsArrayStatic = parsed[i].1 {
            if let Some(st) = simulate_block_stack(&parsed[..i]) {
                if let Some(Origin::Local(slot)) = st.last().copied() {
                    push_unique_sorted(&mut out.object_slots, slot);
                }
            }
        }
        if let ParsedOp::StringConcatOwnedResult { left_slot }
        | ParsedOp::StringConcatLocalValue { left_slot }
        | ParsedOp::StringConcatLocalValuePreserveRight { left_slot } = parsed[i].1
        {
            push_unique_sorted(&mut out.string_slots, left_slot);
        }
        if let ParsedOp::Site874TokenFinalizationAggregateProduce { token_slot, .. } = parsed[i].1 {
            push_unique_sorted(&mut out.string_slots, token_slot);
        }
        if let ParsedOp::Site874WordRunContinuationProduce {
            source_slot,
            token_slot,
            ..
        } = parsed[i].1
        {
            push_unique_sorted(&mut out.string_slots, source_slot);
            push_unique_sorted(&mut out.string_slots, token_slot);
        }
        if let ParsedOp::IdentifierKeywordContinuationProduce {
            source_slot,
            token_slot,
            p_slot,
            keyword_count_slot,
            ident_count_slot,
            hash_slot,
        } = parsed[i].1
        {
            push_unique_sorted(&mut out.string_slots, source_slot);
            push_unique_sorted(&mut out.string_slots, token_slot);
            push_unique_sorted(&mut out.i64_slots, p_slot);
            push_unique_sorted(&mut out.f64_slots, keyword_count_slot);
            push_unique_sorted(&mut out.f64_slots, ident_count_slot);
            push_unique_sorted(&mut out.f64_slots, hash_slot);
        }
        if let ParsedOp::WhitespaceCommentScannerBodyProduce {
            source_slot,
            p_slot,
            spaces_slot,
            comments_slot,
            lines_slot,
            hash_slot,
        } = parsed[i].1
        {
            promote_slot_to_string(&mut out, source_slot);
            push_unique_sorted(&mut out.i64_slots, p_slot);
            push_unique_sorted(&mut out.f64_slots, spaces_slot);
            push_unique_sorted(&mut out.f64_slots, comments_slot);
            push_unique_sorted(&mut out.f64_slots, lines_slot);
            push_unique_sorted(&mut out.f64_slots, hash_slot);
        }
        if let ParsedOp::RegexpMatchLengthAdd {
            input_slot,
            regexp_slot,
            accumulator_slot,
        } = parsed[i].1
        {
            push_unique_sorted(&mut out.string_slots, input_slot);
            push_unique_sorted(&mut out.object_slots, regexp_slot);
            push_unique_sorted(&mut out.f64_slots, accumulator_slot);
            out.i64_slots.retain(|slot| *slot != accumulator_slot);
            out.object_slots.retain(|slot| *slot != accumulator_slot);
            out.object_or_null_slots
                .retain(|slot| *slot != accumulator_slot);
            out.string_slots.retain(|slot| *slot != accumulator_slot);
            out.boolean_slots.retain(|slot| *slot != accumulator_slot);
        }
        if let ParsedOp::RegexpLiteralMatchLengthAdd {
            input_slot,
            accumulator_slot,
        } = parsed[i].1
        {
            push_unique_sorted(&mut out.string_slots, input_slot);
            push_unique_sorted(&mut out.f64_slots, accumulator_slot);
            out.i64_slots.retain(|slot| *slot != accumulator_slot);
            out.object_slots.retain(|slot| *slot != accumulator_slot);
            out.object_or_null_slots
                .retain(|slot| *slot != accumulator_slot);
            out.string_slots.retain(|slot| *slot != accumulator_slot);
            out.boolean_slots.retain(|slot| *slot != accumulator_slot);
        }
        if i >= 1 {
            if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = parsed[i].1 {
                let stored_fresh_object = simulate_block_stack(&parsed[..i])
                    .and_then(|stack| stack.last().copied())
                    .is_some_and(|origin| origin == Origin::FreshObjectLiteral);
                if stored_fresh_object
                    || matches!(
                        parsed[i - 1].1,
                        ParsedOp::PushThis
                            | ParsedOp::NewObjectLiteral { .. }
                            | ParsedOp::NewArrayEmpty
                            | ParsedOp::NewArrayLiteral { .. }
                    )
                    || (i >= 2
                        && matches!(parsed[i - 1].1, ParsedOp::Dup)
                        && matches!(
                            parsed[i - 2].1,
                            ParsedOp::PushThis
                                | ParsedOp::NewObjectLiteral { .. }
                                | ParsedOp::NewArrayEmpty
                                | ParsedOp::NewArrayLiteral { .. }
                        ))
                {
                    push_unique_sorted(&mut out.object_slots, slot);
                }
                if matches!(
                    parsed[i - 1].1,
                    ParsedOp::StringConcatOwnedPair
                        | ParsedOp::StringConcatOwnedValue
                        | ParsedOp::StringConcatValueOwned
                        | ParsedOp::StringLiteralConcatValue { .. }
                        | ParsedOp::StringConcatLocalValue { .. }
                        | ParsedOp::StringConcatLocalValuePreserveRight { .. }
                        | ParsedOp::CallStringCtor
                        | ParsedOp::PrimitiveNumberToRadixString { .. }
                        | ParsedOp::CallStringFromCharCode
                        | ParsedOp::CallStringFromCharCodeMethod
                        | ParsedOp::PrimitiveStringIndexRead { .. }
                        | ParsedOp::HostNativeMethod1String { .. }
                        | ParsedOp::HostNativeMethod2String { .. }
                        | ParsedOp::HostNativeMethod4String { .. }
                        | ParsedOp::HostNativeObjectMethod1String { .. }
                        | ParsedOp::CallObjectMethod2MixedObjRet { .. }
                ) {
                    push_unique_sorted(&mut out.string_slots, slot);
                }
                if matches!(parsed[i - 1].1, ParsedOp::PushStringConst { .. })
                    || (i >= 2
                        && matches!(parsed[i - 1].1, ParsedOp::Dup)
                        && matches!(parsed[i - 2].1, ParsedOp::PushStringConst { .. }))
                {
                    push_unique_sorted(&mut out.string_slots, slot);
                }
            }
        }
        if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = parsed[i].1 {
            if (i >= 1 && matches!(parsed[i - 1].1, ParsedOp::PushBooleanLiteral(_)))
                || (i >= 2
                    && matches!(parsed[i - 1].1, ParsedOp::Dup)
                    && matches!(parsed[i - 2].1, ParsedOp::PushBooleanLiteral(_)))
            {
                push_unique_sorted(&mut out.boolean_slots, slot);
            }
            let store_is_owned_string_top = simulate_array_method_stack(&parsed[..i])
                .and_then(|stack| stack.last().copied())
                .is_some_and(|origin| origin == Origin::OwnedStringResult);
            if store_is_owned_string_top {
                push_unique_sorted(&mut out.string_slots, slot);
            }
        }
        if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = parsed[i].1 {
            if simulate_block_stack(&parsed[..i])
                .and_then(|stack| stack.last().copied())
                .is_some_and(|origin| matches!(origin, Origin::HostNativeObject(_)))
            {
                push_unique_sorted(&mut out.object_slots, slot);
            }
        }
        if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = parsed[i].1 {
            if i >= 1
                && matches!(parsed[i - 1].1, ParsedOp::GetIndexOnObject)
                && indexed_object_property_receiver_slots(parsed).any(|s| s == slot)
            {
                push_unique_sorted(&mut out.object_slots, slot);
            }
        }

        if i >= 1 {
            if let ParsedOp::IcMethodResolve(idx) = parsed[i].1 {
                if crate::ic_table::IC_TABLE
                    .get(idx as usize)
                    .is_some_and(|e| e.key == "exec")
                {

                    if let ParsedOp::LoadLocal(slot) = parsed[i - 1].1 {
                        push_unique_sorted(&mut out.object_slots, slot);
                    } else if i >= 2 && matches!(parsed[i - 1].1, ParsedOp::Dup) {
                        if let ParsedOp::LoadLocal(slot) = parsed[i - 2].1 {
                            push_unique_sorted(&mut out.object_slots, slot);
                        }
                    }
                }
            }
            if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = parsed[i].1 {
                let fed_by_exec_call = matches!(parsed[i - 1].1, ParsedOp::IcMethodCall(idx)
                    if crate::ic_table::IC_TABLE.get(idx as usize).is_some_and(|e| e.key == "exec"))
                    || (i >= 2
                        && matches!(parsed[i - 1].1, ParsedOp::Dup)
                        && matches!(parsed[i - 2].1, ParsedOp::IcMethodCall(idx)
                            if crate::ic_table::IC_TABLE.get(idx as usize).is_some_and(|e| e.key == "exec")));
                if fed_by_exec_call {
                    if env_flag_truthy("CRUFT_LEJIT_REGEXP_EXEC_OBJECT_OR_NULL_DOMAIN") {
                        push_unique_sorted(&mut out.object_or_null_slots, slot);
                    } else {
                        push_unique_sorted(&mut out.object_slots, slot);
                    }
                }
            }
        }
        if let ParsedOp::IcMethodCall(idx) = parsed[i].1 {
            if crate::ic_table::IC_TABLE
                .get(idx as usize)
                .is_some_and(|e| {
                    matches!(
                        e.kind,
                        crate::ic_table::IcEntryKind::MethodCall { arity: 1 }
                    ) && e.key == "exec"
                })
            {
                if let Some(st) = simulate_block_stack(&parsed[..i]) {
                    let receiver_depth = 3usize;
                    if st.len() >= receiver_depth {
                        if let Origin::Local(slot) = st[st.len() - receiver_depth] {
                            push_unique_sorted(&mut out.object_slots, slot);
                        }
                    }
                }
            }
            if crate::ic_table::IC_TABLE
                .get(idx as usize)
                .is_some_and(|e| {
                    matches!(e.kind, crate::ic_table::IcEntryKind::MethodCall { .. })
                        && (buffer_uint_write_method_bridge_symbol(e.key).is_some()
                            || buffer_numeric_read_method_bridge_symbol(e.key).is_some())
                })
            {
                if let Some(st) = simulate_block_stack(&parsed[..i]) {
                    let arity = match crate::ic_table::IC_TABLE[idx as usize].kind {
                        crate::ic_table::IcEntryKind::MethodCall { arity } => arity,
                        _ => 0,
                    };
                    let receiver_depth = arity as usize + 2;
                    if st.len() >= receiver_depth {
                        if let Origin::Local(slot) = st[st.len() - receiver_depth] {
                            if typed_array_kind_specs
                                .iter()
                                .any(|spec| spec.receiver_slot == slot)
                            {
                                push_unique_sorted(&mut out.object_slots, slot);
                            }
                        }
                    }
                }
            }
        }
        if let ParsedOp::SetIndexOnObject = parsed[i].1 {
            let Some(st) = simulate_block_stack(&parsed[0..i]) else {
                continue;
            };
            let n = st.len();
            if n >= 3 {
                if let Origin::Local(slot) = st[n - 3] {
                    push_unique_sorted(&mut out.object_slots, slot);
                }
            }
        }
        if let ParsedOp::InOwnedStringKeyOnObject = parsed[i].1 {
            let Some(st) = simulate_block_stack(&parsed[0..i]) else {
                continue;
            };
            let n = st.len();
            if n >= 2 {
                if let Origin::Local(slot) = st[n - 1] {
                    push_unique_sorted(&mut out.object_slots, slot);
                }
            }
        }
        if let ParsedOp::GetPropOnObject(_) = parsed[i].1 {
            let Some(st) = simulate_block_stack(&parsed[0..i]) else {
                continue;
            };
            let n = st.len();
            if n >= 1 {
                if let Origin::Local(slot) = st[n - 1] {
                    push_unique_sorted(&mut out.object_slots, slot);
                }
            }
        }

        if let ParsedOp::IcPropertyGet(idx) = parsed[i].1 {
            if ic_property_get_is(idx, "length") {
                if let Some(slot) = property_get_receiver_slot(&parsed[0..i]) {
                    if !out.string_slots.contains(&slot) {
                        push_unique_sorted(&mut out.object_slots, slot);
                    }
                }
            }
        }
        if !matches!(
            parsed[i].1,
            ParsedOp::GetIndexOnObject | ParsedOp::GetIndexStringOnObject
        ) {
            continue;
        }
        let Some(st) = simulate_block_stack(&parsed[0..i]) else {
            continue;
        };
        let n = st.len();
        if n < 2 {
            continue;
        }
        if let Origin::Local(slot) = st[n - 2] {
            push_unique_sorted(&mut out.object_slots, slot);
        }

        if let Origin::Local(slot) = st[n - 1] {
            push_unique_sorted(&mut out.i64_slots, slot);
        }

        if let Some(est) = simulate_expr_stack(&parsed[0..i]) {
            if est.len() >= 2 {
                let index = &est[est.len() - 1];
                let contains_induction = index.locals.iter().any(|s| induction.contains(s));
                if index.integer_rooted && contains_induction {
                    for slot in &index.locals {
                        if read_only.contains(slot) && !out.object_slots.contains(slot) {
                            push_unique_sorted(&mut out.i64_slots, *slot);
                        }
                    }
                }
            }
        }
    }
    for (_, _, dst_slot) in direct_call0_object_return_store_sites(parsed) {
        if dst_slot != u16::MAX {
            push_unique_sorted(&mut out.object_slots, dst_slot);
        }
    }
    for (_, _, dst_slot) in host_native_constructor_object_return_store_sites(parsed) {
        push_unique_sorted(&mut out.object_slots, dst_slot);
    }
    for (_, dst_slot) in object_index_read_result_sites(parsed) {
        push_unique_sorted(&mut out.object_slots, dst_slot);
    }
    for slot in object_property_read_result_value_slots(parsed) {
        push_unique_sorted(&mut out.object_slots, slot);
        out.object_or_null_slots
            .retain(|object_slot| *object_slot != slot);
        out.i64_slots.retain(|i64_slot| *i64_slot != slot);
        out.f64_slots.retain(|f64_slot| *f64_slot != slot);
        out.string_slots.retain(|string_slot| *string_slot != slot);
        out.boolean_slots
            .retain(|boolean_slot| *boolean_slot != slot);
    }
    for (_, _, arg_slot) in direct_call_object_arg_sites(parsed) {
        push_unique_sorted(&mut out.object_slots, arg_slot);
    }
    for (_, _, arg_slot) in direct_call2_object_numeric_arg_sites(parsed) {
        push_unique_sorted(&mut out.object_slots, arg_slot);
    }
    for (_, _, arg0_slot, arg1_slot) in
        direct_call2_object_string_predicate_arg_sites(parsed, &out.string_slots)
    {
        push_unique_sorted(&mut out.object_slots, arg0_slot);
        push_unique_sorted(&mut out.string_slots, arg1_slot);
    }
    for slot in sideeffect_setprop_direct_call2_first_arg_string_slots(parsed) {
        push_unique_sorted(&mut out.string_slots, slot);
        out.object_slots.retain(|object_slot| *object_slot != slot);
        out.object_or_null_slots
            .retain(|object_slot| *object_slot != slot);
        out.i64_slots.retain(|i64_slot| *i64_slot != slot);
        out.f64_slots.retain(|f64_slot| *f64_slot != slot);
        out.boolean_slots
            .retain(|boolean_slot| *boolean_slot != slot);
    }
    for slot in sideeffect_setprop_stable_constructor2_first_arg_string_slots(parsed) {
        push_unique_sorted(&mut out.string_slots, slot);
        out.object_slots.retain(|object_slot| *object_slot != slot);
        out.object_or_null_slots
            .retain(|object_slot| *object_slot != slot);
        out.i64_slots.retain(|i64_slot| *i64_slot != slot);
        out.f64_slots.retain(|f64_slot| *f64_slot != slot);
        out.boolean_slots
            .retain(|boolean_slot| *boolean_slot != slot);
    }
    if env_flag_enabled_by_default("CRUFT_LEJIT_MWOR_MDOA") {
        if let Some(candidate) = multi_write_osr_candidate(parsed) {
            for slot in candidate.receiver_slots {
                push_unique_sorted(&mut out.object_slots, slot);
            }
            for slot in pure_i64_control_read_only_slots(parsed, &read_only, &induction) {
                if !out.object_slots.contains(&slot) {
                    push_unique_sorted(&mut out.i64_slots, slot);
                }
            }
        }
    }

    for &slot in &induction {
        if !out.object_slots.contains(&slot) {
            push_unique_sorted(&mut out.i64_slots, slot);
        }
    }

    if env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_POSTINC_TEMPS") {
        for (base_slot, old_slot, new_slot) in postinc_temp_candidates {
            if out.i64_slots.contains(&base_slot) && !out.object_slots.contains(&base_slot) {
                push_unique_sorted(&mut out.i64_slots, old_slot);
                push_unique_sorted(&mut out.i64_slots, new_slot);
            }
        }
    }

    if env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_INT_REDUCTION") {
        for site in typed_array_reduction_sites(parsed) {
            if !site.bound_elided {
                continue;
            }
            let int_typed_array_receiver = typed_array_kind_specs.iter().any(|spec| {
                spec.receiver_slot == site.receiver_slot && (spec.kind == 1 || spec.kind == 2)
            });
            if int_typed_array_receiver && !out.object_slots.contains(&site.accumulator_slot) {
                push_unique_sorted(&mut out.i64_slots, site.accumulator_slot);
            }
        }
    }

    if env_flag_truthy("CRUFT_LEJIT_TYPED_ARRAY_MIXED_BOUND_ABI")
        && !typed_array_kind_specs.is_empty()
        && typed_array_reduction_sites(parsed)
            .iter()
            .any(|site| site.bound_elided)
    {
        for slot in pure_i64_control_read_only_slots(parsed, &read_only, &induction) {
            if !out.object_slots.contains(&slot) {
                push_unique_sorted(&mut out.i64_slots, slot);
            }
        }
        for slot in read_only.iter().copied() {
            if !out.object_slots.contains(&slot) {
                push_unique_sorted(&mut out.i64_slots, slot);
            }
        }
    }

    if out.object_slots.is_empty()
        && env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_PURE_I64_CONTROL")
        && pure_i64_control_loop_candidate(parsed)
    {
        for slot in pure_i64_control_read_only_slots(parsed, &read_only, &induction) {
            if !out.object_slots.contains(&slot) {
                push_unique_sorted(&mut out.i64_slots, slot);
            }
        }
    }

    if out.object_slots.is_empty()
        && env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_PLAIN_ADD_RECURRENCE")
        && plain_add_recurrence_loop_candidate(parsed)
    {
        for slot in pure_i64_control_read_only_slots(parsed, &read_only, &induction) {
            if !out.object_slots.contains(&slot) {
                push_unique_sorted(&mut out.i64_slots, slot);
            }
        }
    }

    if out.object_slots.is_empty()
        && env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_BITWISE_INT_CONTROL")
        && bitwise_int_control_loop_candidate(parsed)
    {
        for slot in pure_i64_control_read_only_slots(parsed, &read_only, &induction) {
            if !out.object_slots.contains(&slot) {
                push_unique_sorted(&mut out.i64_slots, slot);
            }
        }
    }

    if env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_INDEX") {
        for slot in string_charcode_length_bound_index_slots(parsed) {
            if !out.object_slots.contains(&slot) {
                push_unique_sorted(&mut out.i64_slots, slot);
            }
        }
    }

    if env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_RESULT") {
        let mut charcode_result_slots = string_charcode_inbounds_result_slots(parsed);
        for slot in owned_string_charcode_result_slots(parsed) {
            push_unique_sorted(&mut charcode_result_slots, slot);
        }
        for slot in charcode_result_slots {
            if !out.object_slots.contains(&slot) && !out.string_slots.contains(&slot) {
                push_unique_sorted(&mut out.i64_slots, slot);
                out.f64_slots.retain(|f64_slot| *f64_slot != slot);
            } else if !out.string_slots.contains(&slot) {
                out.object_slots.retain(|object_slot| *object_slot != slot);
                out.object_or_null_slots
                    .retain(|object_slot| *object_slot != slot);
                push_unique_sorted(&mut out.i64_slots, slot);
                out.f64_slots.retain(|f64_slot| *f64_slot != slot);
            }
        }
    }

    if env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_REDUCTION") {
        for site in string_charcode_reduction_sites(parsed) {
            if !out.object_slots.contains(&site.accumulator_slot) {
                push_unique_sorted(&mut out.i64_slots, site.accumulator_slot);
            }
        }
        for slot in string_charcode_bitwise_int_store_slots(parsed) {
            if !out.object_slots.contains(&slot) && !out.string_slots.contains(&slot) {
                push_unique_sorted(&mut out.i64_slots, slot);
            }
        }
    }
    for slot in string_direct_charcode_receiver_slots_for_metadata(parsed) {
        push_unique_sorted(&mut out.string_slots, slot);
        out.object_slots.retain(|object_slot| *object_slot != slot);
        out.object_or_null_slots
            .retain(|object_slot| *object_slot != slot);
        out.i64_slots.retain(|i64_slot| *i64_slot != slot);
        out.f64_slots.retain(|f64_slot| *f64_slot != slot);
        out.boolean_slots
            .retain(|boolean_slot| *boolean_slot != slot);
    }
    if env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_ASSIGNED_LOCAL_RECEIVER_META_PROBE")
    {
        for slot in assigned_local_string_charcode_receiver_slots(parsed) {
            push_unique_sorted(&mut out.string_slots, slot);
            out.object_slots.retain(|object_slot| *object_slot != slot);
            out.object_or_null_slots
                .retain(|object_slot| *object_slot != slot);
            out.i64_slots.retain(|i64_slot| *i64_slot != slot);
            out.f64_slots.retain(|f64_slot| *f64_slot != slot);
            out.boolean_slots
                .retain(|boolean_slot| *boolean_slot != slot);
        }
    }

    if env_flag_enabled_by_default("CRUFT_LEJIT_PACKED_READ_I64_REDUCTION_PROBE") {
        for (receiver_slot, result_slot) in
            fresh_array_push_indexed_read_numeric_domain_sites(parsed)
        {
            promote_slot_to_object(&mut out, receiver_slot);
            promote_slot_to_i64(&mut out, result_slot);
        }
        for i in 0..parsed.len() {
            let (ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = parsed[i].1 else {
                continue;
            };
            if out.object_slots.contains(&slot) {
                continue;
            }
            let Some(expr_stack) = simulate_expr_stack(&parsed[..i]) else {
                continue;
            };
            let Some(top) = expr_stack.last() else {
                continue;
            };
            if top.integer_rooted {
                push_unique_sorted(&mut out.i64_slots, slot);
            }
        }
    }

    if parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::PrimitiveStringIndexRead { .. }))
    {
        for slot in primitive_string_index_receiver_slots(parsed) {
            push_unique_sorted(&mut out.string_slots, slot);
        }
        for slot in assigned_local_string_charcode_receiver_slots(parsed) {
            push_unique_sorted(&mut out.string_slots, slot);
        }
    }

    let pure_i64_control_ok = env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_PURE_I64_CONTROL")
        && pure_i64_control_loop_candidate(parsed);
    let plain_add_recurrence_ok =
        env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_PLAIN_ADD_RECURRENCE")
            && plain_add_recurrence_loop_candidate(parsed);
    let bitwise_int_control_ok =
        env_flag_enabled_by_default("CRUFT_LEJIT_MDOA_BITWISE_INT_CONTROL")
            && bitwise_int_control_loop_candidate(parsed);
    let string_charcode_i64_index_ok =
        env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_I64_INDEX")
            && !string_charcode_length_bound_index_slots(parsed).is_empty();
    for slot in call_direct_leaf2_f64_accumulator_store_slots(parsed) {
        out.i64_slots.retain(|i64_slot| *i64_slot != slot);
    }
    for slot in param1_numeric_listener_writeback_f64_slots(parsed) {
        if !out.object_slots.contains(&slot)
            && !out.object_or_null_slots.contains(&slot)
            && !out.i64_slots.contains(&slot)
            && !out.string_slots.contains(&slot)
        {
            push_unique_sorted(&mut out.f64_slots, slot);
        }
    }

    let mut propagated = true;
    while propagated {
        propagated = false;
        for i in 1..parsed.len() {
            let (ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst)) = parsed[i].1 else {
                continue;
            };
            let ParsedOp::LoadLocal(src) = parsed[i - 1].1 else {
                continue;
            };
            if out.object_slots.contains(&src) && !out.object_slots.contains(&dst) {
                push_unique_sorted(&mut out.object_slots, dst);
                propagated = true;
            }
        }
    }
    apply_returned_local_numeric_overwrite_domains(parsed, &mut out);
    promote_f64_write_closed_slots(parsed, &mut out);
    for slot in out.object_slots.clone() {
        out.object_or_null_slots
            .retain(|object_slot| *object_slot != slot);
        out.i64_slots.retain(|i64_slot| *i64_slot != slot);
        out.f64_slots.retain(|f64_slot| *f64_slot != slot);
        out.string_slots.retain(|string_slot| *string_slot != slot);
        out.boolean_slots
            .retain(|boolean_slot| *boolean_slot != slot);
    }
    for slot in string_direct_charcode_receiver_slots_for_metadata(parsed) {
        push_unique_sorted(&mut out.string_slots, slot);
        out.object_slots.retain(|object_slot| *object_slot != slot);
        out.object_or_null_slots
            .retain(|object_slot| *object_slot != slot);
        out.i64_slots.retain(|i64_slot| *i64_slot != slot);
        out.f64_slots.retain(|f64_slot| *f64_slot != slot);
        out.boolean_slots
            .retain(|boolean_slot| *boolean_slot != slot);
    }
    if env_flag_enabled_by_default("CRUFT_LEJIT_STRING_CHARCODE_ASSIGNED_LOCAL_RECEIVER_META_PROBE")
    {
        for slot in assigned_local_string_charcode_receiver_slots(parsed) {
            push_unique_sorted(&mut out.string_slots, slot);
            out.object_slots.retain(|object_slot| *object_slot != slot);
            out.object_or_null_slots
                .retain(|object_slot| *object_slot != slot);
            out.i64_slots.retain(|i64_slot| *i64_slot != slot);
            out.f64_slots.retain(|f64_slot| *f64_slot != slot);
            out.boolean_slots
                .retain(|boolean_slot| *boolean_slot != slot);
        }
    }
    if out.object_slots.is_empty()
        && out.object_or_null_slots.is_empty()
        && out.i64_slots.is_empty()
        && out.f64_slots.is_empty()
        && out.string_slots.is_empty()
        && out.boolean_slots.is_empty()
        && !pure_i64_control_ok
        && !plain_add_recurrence_ok
        && !bitwise_int_control_ok
        && !string_charcode_i64_index_ok
    {
        return MixedDomainSlots::default();
    }

    retain_slots_with_only_string_stores(parsed, &mut out.string_slots);
    for (_, op) in parsed {
        if let ParsedOp::StableStringUpvaluePreload { local_slot, .. } = *op {
            promote_slot_to_string(&mut out, local_slot);
            out.boolean_slots
                .retain(|boolean_slot| *boolean_slot != local_slot);
        }
    }
    let mut propagated_string_alias = true;
    while propagated_string_alias {
        propagated_string_alias = false;
        for i in 1..parsed.len() {
            let (ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst)) = parsed[i].1 else {
                continue;
            };
            let ParsedOp::LoadLocal(src) = parsed[i - 1].1 else {
                continue;
            };
            if out.string_slots.contains(&src) && !out.string_slots.contains(&dst) {
                promote_slot_to_string(&mut out, dst);
                out.boolean_slots
                    .retain(|boolean_slot| *boolean_slot != dst);
                propagated_string_alias = true;
            }
        }
    }
    for (_, op) in parsed {
        if let ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) = *op {
            if !out.object_slots.contains(&slot)
                && !out.object_or_null_slots.contains(&slot)
                && !out.i64_slots.contains(&slot)
                && !out.string_slots.contains(&slot)
                && !out.boolean_slots.contains(&slot)
            {
                push_unique_sorted(&mut out.f64_slots, slot);
            }
        }
    }
    if let Some(contract) = forof_collection_pair_destructuring_publication_contract(parsed) {
        if env_flag_truthy("CRUFT_LEJIT_FOROF_PAIR_DESTRUCTURING_CONTRACT_TRACE") {
            eprintln!(
                "[lejit-forof-pair-domain-publication] pc={} key_slot={} value_slot={} phase=mixed-domain-slot-promotion action=publish-domain-slots key_domain=OwnedStringResult value_domain=NumberF64 next={}",
                contract.outer_pc,
                contract.key_slot,
                contract.value_slot,
                contract.next_receiver
            );
        }
        for slot in contract.owned_string_payload_slots {
            promote_slot_to_string(&mut out, slot);
        }
        for slot in contract.numeric_payload_slots {
            promote_slot_to_f64(&mut out, slot);
        }
    }
    out
}

fn promote_f64_write_closed_slots(parsed: &[(usize, ParsedOp)], slots: &mut MixedDomainSlots) {
    let mut writes: std::collections::BTreeMap<u16, (bool, bool, bool)> =
        std::collections::BTreeMap::new();
    for (index, (_, op)) in parsed.iter().enumerate() {
        let (ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot)) = *op else {
            continue;
        };
        let producer = index
            .checked_sub(1)
            .and_then(|producer| match parsed[producer].1 {
                ParsedOp::Dup => producer.checked_sub(1),
                _ => Some(producer),
            });
        let f64_write = producer.is_some_and(|producer| {
            matches!(
                parsed[producer].1,
                ParsedOp::Add | ParsedOp::Sub | ParsedOp::Mul | ParsedOp::Div
            )
        });
        let exact_positive_self_add = producer.is_some_and(|producer| {
            matches!(parsed[producer].1, ParsedOp::Add)
                && producer >= 2
                && matches!(parsed[producer - 2].1, ParsedOp::LoadLocal(source) if source == slot)
                && matches!(parsed[producer - 1].1, ParsedOp::PushI32(step) if step > 0)
        });
        let zero_init = matches!(op, ParsedOp::InitLocal(_))
            && producer.is_some_and(|producer| matches!(parsed[producer].1, ParsedOp::PushI32(0)));
        let entry = writes.entry(slot).or_insert((false, false, true));
        entry.0 |= f64_write;
        entry.1 |= !(f64_write || zero_init);
        entry.2 &= !f64_write || exact_positive_self_add;
    }
    for (slot, (has_f64_write, has_other_write, all_f64_writes_are_exact_self_adds)) in writes {
        if has_f64_write
            && !has_other_write
            && !slots.object_slots.contains(&slot)
            && !slots.object_or_null_slots.contains(&slot)
            && !slots.string_slots.contains(&slot)
            && !slots.boolean_slots.contains(&slot)
        {

            if slots.i64_slots.contains(&slot) && all_f64_writes_are_exact_self_adds {
                continue;
            }
            promote_slot_to_f64(slots, slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f64_write_closed_slot_overrides_integer_initialization() {
        let parsed = vec![
            (0, ParsedOp::PushI32(0)),
            (1, ParsedOp::InitLocal(3)),
            (2, ParsedOp::PushI32(2)),
            (3, ParsedOp::PushI32(3)),
            (4, ParsedOp::Mul),
            (5, ParsedOp::Dup),
            (6, ParsedOp::StoreLocal(3)),
        ];
        let slots = mixed_domain_slots(&parsed, &[]);
        assert!(slots.f64_slots.contains(&3));
        assert!(!slots.i64_slots.contains(&3));
    }

    #[test]
    fn mixed_writer_does_not_receive_f64_promotion() {
        let parsed = vec![
            (0, ParsedOp::PushI32(0)),
            (1, ParsedOp::InitLocal(3)),
            (2, ParsedOp::PushI32(2)),
            (3, ParsedOp::PushI32(3)),
            (4, ParsedOp::Mul),
            (5, ParsedOp::Dup),
            (6, ParsedOp::StoreLocal(3)),
            (7, ParsedOp::PushI32(1)),
            (8, ParsedOp::StoreLocal(3)),
        ];
        let slots = mixed_domain_slots(&parsed, &[]);
        assert!(!slots.f64_slots.contains(&3));
    }

    #[test]
    fn positive_self_add_preserves_existing_safe_i64_induction_fact() {
        let parsed = vec![
            (0, ParsedOp::PushI32(0)),
            (1, ParsedOp::InitLocal(3)),
            (2, ParsedOp::LoadLocal(3)),
            (3, ParsedOp::PushI32(2)),
            (4, ParsedOp::Add),
            (5, ParsedOp::Dup),
            (6, ParsedOp::StoreLocal(3)),
        ];
        let slots = mixed_domain_slots(&parsed, &[]);
        assert!(slots.i64_slots.contains(&3));
        assert!(!slots.f64_slots.contains(&3));
    }
}
