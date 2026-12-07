
#[path = "call_result_pop_fact.rs"]
mod call_result_pop_fact;

use super::bytecode_utils::consume_op;
use super::host_helpers::{
    entry_object_is_array_buffer_constructor, entry_object_is_buffer_constructor,
    entry_object_is_fast_buffer_constructor, entry_object_is_path_namespace,
};
use super::lejit_direct_call_continuation_live::{
    object_field_rmw_field_prop_idxs_publication_plan, ObjectFieldRmwPublicationPlan,
};
use super::lejit_direct_call_helpers::{
    callee_param_object_access_masks, captured_string_char_code_at_upvalue_index_slots_for_closure,
    captured_value_helper_call_writeback_unsupported_reason,
    captured_value_upvalue_helper_call_writeback_arity,
    direct_call_arity2_cache_constructor_store_shape, stable_callee_preload_facts,
};
use super::lejit_env::{
    lejit_captured_entry_hostglobal_kind_guard_probe_enabled, lejit_entry0_enabled,
    lejit_entry0_ignored_actuals_enabled, lejit_entry_this_constructor_field_store_execute_enabled,
    lejit_entry_trace_enabled, lejit_knucleotide_checksum_early_entry_threshold_enabled,
    lejit_knucleotide_countframes_early_entry_threshold_enabled,
    lejit_object_first_transaction_entry_probe_enabled,
    lejit_parser_state_this_payload_execute_enabled,
    lejit_self_recursive_stable_preload_entry_enabled,
    lejit_stable_string_return_preload_trace_enabled,
};
use super::lejit_osr_types::{
    DirectCalleeNumericWriteback, DirectCalleeValueWriteback, EntryNumericCapturedStateProbe,
    EntryStablePreloadGuard, EntryStablePreloadKind, EntryStablePreloadProbe, JitEntryVariantKey,
};
use super::lejit_telemetry::record_lejit_shared_entry_execution_census;
use super::lejit_value_domain::jit_compatible_arg;
use super::object_storage::{
    direct_objret_binary_tree_factory, direct_objret_closure_factory, DenseNumericArrayElementFact,
};
use super::osr_admission::{
    osr_remap_rewritten_jump_targets, proto_is_accessor_tearoff, proto_reads_dynamic_this,
};
use super::scanner_phase_witness::register_scanner_numeric_captured_state_pc_map_for_proto_key;
use super::Runtime;
use crate::value::{InternalKind, Value};
use rusty_js_bytecode::constants::{Constant, ConstantsPool};
use rusty_js_bytecode::op::{decode_i32, decode_u16, op_from_byte, Op};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EntryOrdinaryPackedReadDescriptor {
    pub(super) object_param_slot: u16,
    pub(super) object_id: rusty_js_gc::ObjectId,
    pub(super) object_content_epoch: u64,
    pub(super) packed_data: usize,
    pub(super) packed_len: usize,

    pub(super) packed_len_safe_i64: i64,
    pub(super) packed_i64_data: usize,
    pub(super) packed_i64_len: usize,
    pub(super) indexed_prototype_epoch: u64,
}

pub(super) fn standard_ordinary_packed_read_joint_entry_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    let Some(request) = compiled.ordinary_packed_read_entry_request else {
        return false;
    };
    if proto.params != 2
        || request.object_param_slot != 1
        || request.indexed_read_count != 2
        || compiled.deopt_sites.len() != 4
        || compiled.safe_int_overflow_deopt_domain_maps.len() != 2
    {
        return false;
    }
    let site135_count = compiled
        .deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { .. }
            )
        })
        .count();
    let overflow_count = compiled
        .deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::IntegerOverflow { .. }
            )
        })
        .count();
    site135_count == 2
        && overflow_count == 2
        && compiled.safe_int_overflow_deopt_domain_maps.iter().all(|map| {
            compiled.deopt_sites.iter().enumerate().any(|(site_id, site)| {
                map.site_id == site_id as u32
                    && matches!(site.reason, rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } if map.op_pc == op_pc)
                    && map.resume_pc == site.resume_pc
                    && (!map.safe_i64_local_slots.is_empty()
                        || !map.safe_i64_stack_indices.is_empty())
            })
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StructuralPackedSourceDescriptor {
    pub(super) local_slot: usize,
    pub(super) object_id: rusty_js_gc::ObjectId,
    pub(super) object_content_epoch: u64,
    pub(super) packed_data: usize,
    pub(super) packed_len: usize,
    pub(super) indexed_prototype_epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ArrayPushNumericSourceAdmissionDescriptor {
    pub(super) source_slot: usize,
    pub(super) source: DenseNumericArrayElementFact,
    pub(super) push_method_epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpectralRowStorePairArrayFacts {
    pub(super) read: DenseNumericArrayElementFact,
    pub(super) write: DenseNumericArrayElementFact,
}

pub(in crate::interp) fn spectral_row_store_pair_array_facts(
    rt: &Runtime,
    args: &[Value],
    read_object_param_slot: u16,
    write_object_param_slot: u16,
) -> Option<SpectralRowStorePairArrayFacts> {
    if read_object_param_slot == write_object_param_slot {
        return None;
    }
    let Value::Object(read_id) = args.get(usize::from(read_object_param_slot))? else {
        return None;
    };
    let Value::Object(write_id) = args.get(usize::from(write_object_param_slot))? else {
        return None;
    };

    if read_id == write_id {
        return None;
    }
    let read = rt.dense_numeric_array_element_fact(*read_id)?;
    let write = rt.dense_numeric_array_element_fact(*write_id)?;
    (read.len() == write.len()).then_some(SpectralRowStorePairArrayFacts { read, write })
}

pub(super) fn spectral_row_store_pair_array_facts_for_compiled(
    rt: &Runtime,
    compiled: &rusty_js_jit::CompiledFn,
    args: &[Value],
) -> Option<SpectralRowStorePairArrayFacts> {
    let request = compiled.spectral_row_store_entry_request.as_ref()?;
    spectral_row_store_pair_array_facts(
        rt,
        args,
        request.read_object_param_slot,
        request.write_object_param_slot,
    )
}

pub(super) fn spectral_row_store_pair_array_facts_valid(
    rt: &Runtime,
    facts: SpectralRowStorePairArrayFacts,
) -> bool {
    facts.read.is_valid_for(rt)
        && facts.write.is_valid_for(rt)
        && facts.read.receiver() != facts.write.receiver()
        && facts.read.len() == facts.write.len()
}

pub(super) fn spectral_row_store_pair_array_facts_match_args(
    facts: SpectralRowStorePairArrayFacts,
    args: &[Value],
    read_object_param_slot: u16,
    write_object_param_slot: u16,
) -> bool {
    matches!(
        (
            args.get(usize::from(read_object_param_slot)),
            args.get(usize::from(write_object_param_slot)),
        ),
        (Some(Value::Object(read)), Some(Value::Object(write)))
            if *read == facts.read.receiver() && *write == facts.write.receiver()
    )
}

pub(super) fn array_push_numeric_source_admission_descriptor(
    rt: &Runtime,
    locals: &[Value],
    source_slot: usize,
) -> Option<ArrayPushNumericSourceAdmissionDescriptor> {
    let Value::Object(source_id) = locals.get(source_slot)? else {
        return None;
    };
    let push_method_epoch = rt.array_push_method_mutation_epoch();
    if push_method_epoch != 0 {
        return None;
    }
    Some(ArrayPushNumericSourceAdmissionDescriptor {
        source_slot,
        source: rt.dense_numeric_array_element_fact(*source_id)?,
        push_method_epoch,
    })
}

pub(super) fn array_push_numeric_source_admission_descriptor_valid(
    rt: &Runtime,
    locals: &[Value],
    descriptor: ArrayPushNumericSourceAdmissionDescriptor,
) -> bool {
    matches!(locals.get(descriptor.source_slot), Some(Value::Object(id)) if *id == descriptor.source.receiver())
        && descriptor.push_method_epoch == 0
        && rt.array_push_method_mutation_epoch() == descriptor.push_method_epoch
        && descriptor.source.is_valid_for(rt)
}

pub(super) fn array_push_numeric_source_admission_for_compiled(
    rt: &Runtime,
    locals: &[Value],
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<(
    rusty_js_jit::translator::ArrayPushIcLoopCompositionRequest,
    ArrayPushNumericSourceAdmissionDescriptor,
)> {
    let request = compiled.array_push_ic_loop_composition_request?;
    let descriptor = array_push_numeric_source_admission_descriptor(
        rt,
        locals,
        usize::from(request.source_slot),
    )?;
    (request.source_slot != request.destination_slot
        && request.source_slot != request.induction_slot
        && (request.deopt_site_id as usize) < compiled.deopt_sites.len())
    .then_some((request, descriptor))
}

pub(super) fn structural_packed_source_descriptors(
    rt: &Runtime,
    locals: &[Value],
    source_slots: &[usize],
) -> Option<Vec<StructuralPackedSourceDescriptor>> {
    let mut descriptors = Vec::with_capacity(source_slots.len());
    for slot in source_slots {
        let Value::Object(object_id) = locals.get(*slot)? else {
            return None;
        };
        let object = rt.heap.get(*object_id)?;
        if !matches!(object.internal_kind, InternalKind::Array)
            || !object.array_dense
            || !object.array_packed
            || !object.array_packed_all_safe_i64
            || object.array_store_len() != object.dense_doubles.len()
            || rt.indexed_prototype_mutation_epoch() != 0
        {
            return None;
        }
        descriptors.push(StructuralPackedSourceDescriptor {
            local_slot: *slot,
            object_id: *object_id,
            object_content_epoch: rt.object_content_epoch(*object_id),
            packed_data: object.dense_doubles.as_ptr() as usize,
            packed_len: object.dense_doubles.len(),
            indexed_prototype_epoch: rt.indexed_prototype_mutation_epoch(),
        });
    }
    Some(descriptors)
}

pub(super) fn structural_packed_source_descriptors_revalidate(
    rt: &Runtime,
    locals: &[Value],
    expected: &[StructuralPackedSourceDescriptor],
) -> bool {
    let source_slots = expected
        .iter()
        .map(|descriptor| descriptor.local_slot)
        .collect::<Vec<_>>();
    structural_packed_source_descriptors(rt, locals, &source_slots)
        .is_some_and(|observed| observed == expected)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EntryOrdinaryArrayObjectFieldTransactionDescriptor {
    pub(super) request: rusty_js_jit::translator::OrdinaryArrayObjectFieldTransactionRequest,
    pub(super) object_id: rusty_js_gc::ObjectId,
    pub(super) object_content_epoch: u64,
    pub(super) array_len: usize,
    pub(super) element_shape_ptr: usize,
    pub(super) indexed_prototype_epoch: u64,
    pub(super) publication_plan: ObjectFieldRmwPublicationPlan,
}

pub(super) fn entry_ordinary_array_object_field_transaction_descriptor_for_compiled(
    rt: &Runtime,
    compiled: &rusty_js_jit::CompiledFn,
    args: &[Value],
    constants: &ConstantsPool,
) -> Option<EntryOrdinaryArrayObjectFieldTransactionDescriptor> {
    let request = compiled.ordinary_array_object_field_transaction_request?;
    let Value::Object(object_id) = args.get(usize::from(request.object_param_slot))? else {
        return None;
    };
    let Value::Number(numeric_arg) = args.get(usize::from(request.numeric_param_slot))? else {
        return None;
    };
    if !numeric_arg.is_finite() || rt.indexed_prototype_mutation_epoch() != 0 {
        return None;
    }
    let object = rt.heap.get(*object_id)?;
    if !matches!(object.internal_kind, InternalKind::Array)
        || !object.array_dense
        || !object.array_packed
        || object.array_store_len() == 0
    {
        return None;
    }
    let publication_plan = object_field_rmw_field_prop_idxs_publication_plan(
        rt,
        *object_id,
        constants,
        request.field_count,
        &request.field_prop_idxs,
    )
    .ok()?;
    let first_row = publication_plan.rows.first()?;
    if publication_plan.rows.len() != object.array_store_len()
        || first_row.shape_ptr == 0
        || publication_plan.rows.iter().any(|row| {
            row.shape_ptr != first_row.shape_ptr
                || !matches!(
                    rt.heap
                        .get(rusty_js_gc::ObjectId(row.object_id))
                        .map(|element| &element.internal_kind),
                    Some(InternalKind::Ordinary)
                )
        })
    {
        return None;
    }
    Some(EntryOrdinaryArrayObjectFieldTransactionDescriptor {
        request,
        object_id: *object_id,
        object_content_epoch: rt.object_content_epoch(*object_id),
        array_len: object.array_store_len(),
        element_shape_ptr: first_row.shape_ptr,
        indexed_prototype_epoch: rt.indexed_prototype_mutation_epoch(),
        publication_plan,
    })
}

pub(super) fn entry_ordinary_array_object_field_transaction_descriptor_valid(
    rt: &Runtime,
    descriptor: &EntryOrdinaryArrayObjectFieldTransactionDescriptor,
    compiled: &rusty_js_jit::CompiledFn,
    args: &[Value],
    constants: &ConstantsPool,
) -> bool {
    let Some(rebuilt) = entry_ordinary_array_object_field_transaction_descriptor_for_compiled(
        rt, compiled, args, constants,
    ) else {
        return false;
    };
    rebuilt.request == descriptor.request
        && rebuilt.object_id == descriptor.object_id
        && rebuilt.object_content_epoch == descriptor.object_content_epoch
        && rebuilt.array_len == descriptor.array_len
        && rebuilt.element_shape_ptr == descriptor.element_shape_ptr
        && rebuilt.indexed_prototype_epoch == descriptor.indexed_prototype_epoch
        && rebuilt.publication_plan == descriptor.publication_plan
}

pub(super) fn entry_ordinary_packed_read_descriptor_for_compiled(
    rt: &mut Runtime,
    compiled: &rusty_js_jit::CompiledFn,
    args: &[Value],
) -> Option<EntryOrdinaryPackedReadDescriptor> {
    entry_ordinary_packed_read_descriptor_for_request(
        rt,
        compiled.ordinary_packed_read_entry_request?,
        args,
    )
}

pub(super) fn entry_ordinary_packed_read_descriptor_lease_for_compiled(
    rt: &mut Runtime,
    proto_key: usize,
    compiled: &rusty_js_jit::CompiledFn,
    args: &[Value],
) -> Option<EntryOrdinaryPackedReadDescriptor> {
    entry_ordinary_packed_read_descriptor_lease_for_request(
        rt,
        proto_key,
        compiled.ordinary_packed_read_entry_request?,
        args,
    )
}

fn entry_ordinary_packed_read_descriptor_for_request(
    rt: &mut Runtime,
    request: rusty_js_jit::translator::OrdinaryPackedReadEntryRequest,
    args: &[Value],
) -> Option<EntryOrdinaryPackedReadDescriptor> {
    let Value::Object(object_id) = args.get(usize::from(request.object_param_slot))? else {
        return None;
    };
    let admissible = rt.heap.get(*object_id).is_some_and(|object| {
        matches!(object.internal_kind, InternalKind::Array)
            && object.array_dense
            && object.array_packed
            && object.array_packed_all_safe_i64
            && object.array_store_len() == object.dense_doubles.len()
    });
    if !admissible || rt.indexed_prototype_mutation_epoch() != 0 {
        return None;
    }
    let (packed_data, packed_len, packed_len_safe_i64, packed_i64_data, packed_i64_len) = {
        let object = rt.try_obj_mut(*object_id)?;
        let packed_data = object.dense_doubles.as_ptr() as usize;
        let packed_len = object.dense_doubles.len();

        const MAX_SAFE_INTEGER: usize = 9_007_199_254_740_991;
        let packed_len_safe_i64 = i64::try_from(packed_len)
            .ok()
            .filter(|_| packed_len <= MAX_SAFE_INTEGER)?;

        object.clear_packed_i64_sidecar();
        let sidecar = object.ensure_packed_i64_sidecar()?;
        (
            packed_data,
            packed_len,
            packed_len_safe_i64,
            sidecar.as_ptr() as usize,
            sidecar.len(),
        )
    };
    Some(EntryOrdinaryPackedReadDescriptor {
        object_param_slot: request.object_param_slot,
        object_id: *object_id,
        object_content_epoch: rt.object_content_epoch(*object_id),
        packed_data,
        packed_len,
        packed_len_safe_i64,
        packed_i64_data,
        packed_i64_len,
        indexed_prototype_epoch: rt.indexed_prototype_mutation_epoch(),
    })
}

fn entry_ordinary_packed_read_descriptor_lease_for_request(
    rt: &mut Runtime,
    proto_key: usize,
    request: rusty_js_jit::translator::OrdinaryPackedReadEntryRequest,
    args: &[Value],
) -> Option<EntryOrdinaryPackedReadDescriptor> {
    let Value::Object(object_id) = args.get(usize::from(request.object_param_slot))? else {
        return None;
    };
    let key = (proto_key, request.object_param_slot, *object_id);
    if let Some(descriptor) = rt
        .entry_ordinary_packed_read_leases
        .borrow()
        .get(&key)
        .copied()
        .filter(|descriptor| entry_ordinary_packed_read_descriptor_valid(rt, *descriptor, args))
    {
        return Some(descriptor);
    }
    let descriptor = entry_ordinary_packed_read_descriptor_for_request(rt, request, args)?;
    rt.entry_ordinary_packed_read_leases
        .borrow_mut()
        .insert(key, descriptor);
    Some(descriptor)
}

pub(super) fn entry_ordinary_packed_read_descriptor_valid(
    rt: &Runtime,
    descriptor: EntryOrdinaryPackedReadDescriptor,
    args: &[Value],
) -> bool {
    let Some(Value::Object(object_id)) = args.get(usize::from(descriptor.object_param_slot)) else {
        return false;
    };
    if *object_id != descriptor.object_id
        || rt.object_content_epoch(*object_id) != descriptor.object_content_epoch
        || rt.indexed_prototype_mutation_epoch() != descriptor.indexed_prototype_epoch
        || descriptor.indexed_prototype_epoch != 0
    {
        return false;
    }
    let Some(object) = rt.heap.get(*object_id) else {
        return false;
    };
    matches!(object.internal_kind, InternalKind::Array)
        && object.array_dense
        && object.array_packed
        && object.array_packed_all_safe_i64
        && object.array_store_len() == descriptor.packed_len
        && object.dense_doubles.len() == descriptor.packed_len
        && usize::try_from(descriptor.packed_len_safe_i64).ok() == Some(descriptor.packed_len)
        && descriptor.packed_len_safe_i64 <= 9_007_199_254_740_991_i64
        && object.dense_doubles.as_ptr() as usize == descriptor.packed_data
        && object.dense_i64_sidecar_valid
        && object.dense_i64_sidecar.as_deref().is_some_and(|sidecar| {
            sidecar.len() == descriptor.packed_i64_len
                && sidecar.as_ptr() as usize == descriptor.packed_i64_data
        })
}

pub(super) fn ordinary_packed_positive_step_range_descriptor_admitted(
    request: rusty_js_jit::translator::OrdinaryPackedPositiveStepRangeRequest,
    descriptor: EntryOrdinaryPackedReadDescriptor,
) -> bool {
    const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
    request.step > 0
        && request.packed_read.object_param_slot == descriptor.object_param_slot
        && request.bound_receiver_slot == descriptor.object_param_slot
        && descriptor.packed_len_safe_i64 >= 0
        && descriptor.packed_len_safe_i64 <= MAX_SAFE_INTEGER - i64::from(request.step)
}

pub(super) fn ordinary_packed_positive_step_range_variant_key_for_compiled(
    rt: &mut Runtime,
    proto_key: usize,
    compiled: &rusty_js_jit::CompiledFn,
    args: &[Value],
) -> Option<JitEntryVariantKey> {
    let request = compiled.ordinary_packed_positive_step_range_request?;
    let descriptor =
        entry_ordinary_packed_read_descriptor_lease_for_compiled(rt, proto_key, compiled, args)?;
    ordinary_packed_positive_step_range_variant_key_for_descriptor(request, descriptor)
}

pub(super) fn ordinary_packed_positive_step_range_variant_lease_or_compile(
    rt: &mut Runtime,
    proto_key: usize,
    proto: &std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    default_compiled: &rusty_js_jit::CompiledFn,
    args: &[Value],
) -> Option<std::rc::Rc<rusty_js_jit::CompiledFn>> {
    let key = ordinary_packed_positive_step_range_variant_key_for_compiled(
        rt,
        proto_key,
        default_compiled,
        args,
    )?;
    if let Some(existing) = rt
        .jit_cache
        .get(&proto_key)
        .and_then(|entry| entry.as_ref())
        .and_then(|entry| entry.variant_lease_for(proto, key))
    {
        return Some(existing);
    }
    let JitEntryVariantKey::OrdinaryPackedPositiveStepRange {
        packed_len_safe_i64,
        ..
    } = key
    else {
        return None;
    };
    let compiled = rusty_js_jit::translator::compile_ordinary_packed_positive_step_range_entry(
        proto,
        packed_len_safe_i64,
    )
    .ok()?;
    let entry = rt.jit_cache.get_mut(&proto_key)?.as_mut()?;
    if entry.install_variant(proto, key, compiled).is_err() {

        return entry.variant_lease_for(proto, key);
    }
    entry.variant_lease_for(proto, key)
}

fn ordinary_packed_positive_step_range_variant_key_for_descriptor(
    request: rusty_js_jit::translator::OrdinaryPackedPositiveStepRangeRequest,
    descriptor: EntryOrdinaryPackedReadDescriptor,
) -> Option<JitEntryVariantKey> {
    ordinary_packed_positive_step_range_descriptor_admitted(request, descriptor)
        .then(|| {
            JitEntryVariantKey::ordinary_packed_positive_step_range(
                request,
                descriptor.packed_len_safe_i64,
            )
        })
        .flatten()
}

pub(super) fn lejit_ts_binder_recursive_stable_callee_preload_denied(name: &str) -> bool {
    matches!(
        name,
        "bindParentToChildIgnoringJSDoc"
            | "forEachChildRecursively"
            | "gatherPossibleChildren"
            | "isArray"
    )
}

pub(super) fn entry_stable_preload_guards_valid(
    rt: &Runtime,
    closure_id: rusty_js_gc::ObjectId,
    guards: &[EntryStablePreloadGuard],
) -> bool {
    entry_stable_preload_guards_valid_with_args(rt, closure_id, guards, &[])
}

pub(super) fn entry_stable_preload_guards_valid_with_args(
    rt: &Runtime,
    closure_id: rusty_js_gc::ObjectId,
    guards: &[EntryStablePreloadGuard],
    args: &[Value],
) -> bool {
    let closure_object = rt.obj(closure_id);
    let InternalKind::Closure(closure) = &closure_object.internal_kind else {
        return false;
    };
    guards.iter().all(|guard| match *guard {
        EntryStablePreloadGuard::Callee {
            upvalue_slot,
            callee_id,
            callee_proto_key,
            ..
        } => {
            let Some(cell) = closure.logical_capture_cell(upvalue_slot) else {
                return false;
            };
            let Value::Object(id) = &*cell.borrow() else {
                return false;
            };
            if *id != callee_id {
                return false;
            }
            let object = rt.obj(*id);
            let InternalKind::Closure(callee) = &object.internal_kind else {
                return false;
            };
            !callee.proto.is_class_constructor
                && !callee.proto.is_async
                && !callee.proto.is_generator
                && !callee.jit_disabled.get()
                && std::rc::Rc::as_ptr(&callee.proto) as usize == callee_proto_key
        }
        EntryStablePreloadGuard::ArgumentCallee {
            arg_index,
            callee_id,
            callee_proto_key,
            ..
        } => {
            let Some(Value::Object(id)) = args.get(arg_index) else {
                return false;
            };
            if *id != callee_id {
                return false;
            }
            let object = rt.obj(*id);
            let InternalKind::Closure(callee) = &object.internal_kind else {
                return false;
            };
            !callee.proto.is_class_constructor
                && !callee.proto.is_async
                && !callee.proto.is_generator
                && !callee.jit_disabled.get()
                && std::rc::Rc::as_ptr(&callee.proto) as usize == callee_proto_key
        }
        EntryStablePreloadGuard::HostGlobal {
            upvalue_slot,
            object_id,
            object_kind,
            ..
        } => {
            if lejit_captured_entry_hostglobal_kind_guard_probe_enabled() {
                let object = rt.obj(object_id);
                return match object_kind {
                    rusty_js_jit::ic_table::HostGlobalObjectKind::Path => {
                        entry_object_is_path_namespace(object)
                    }
                    rusty_js_jit::ic_table::HostGlobalObjectKind::ArrayBuffer => {
                        entry_object_is_array_buffer_constructor(object)
                    }
                    rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer => {
                        entry_object_is_buffer_constructor(object)
                            || entry_object_is_fast_buffer_constructor(object)
                    }
                    _ => false,
                };
            }
            let Some(cell) = closure.logical_capture_cell(upvalue_slot) else {
                return false;
            };
            let Value::Object(id) = &*cell.borrow() else {
                return false;
            };
            if *id != object_id {
                return false;
            }
            let object = rt.obj(*id);
            match object_kind {
                rusty_js_jit::ic_table::HostGlobalObjectKind::Path => {
                    entry_object_is_path_namespace(object)
                }
                rusty_js_jit::ic_table::HostGlobalObjectKind::ArrayBuffer => {
                    entry_object_is_array_buffer_constructor(object)
                }
                rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer => {
                    entry_object_is_buffer_constructor(object)
                }
                _ => false,
            }
        }
        EntryStablePreloadGuard::ObjectUpvalue {
            upvalue_slot,
            object_id,
            ..
        } => {
            let Some(cell) = closure.logical_capture_cell(upvalue_slot) else {
                return false;
            };
            let Value::Object(id) = &*cell.borrow() else {
                return false;
            };
            *id == object_id
        }
    })
}

pub(super) fn entry_object_param_slots_valid(args: &[Value], slots: &[u16]) -> bool {
    slots
        .iter()
        .all(|slot| matches!(args.get(usize::from(*slot)), Some(Value::Object(_))))
}

pub(super) fn entry_object_param_slots_first_miss(
    args: &[Value],
    slots: &[u16],
) -> Option<&'static str> {
    slots.iter().find_map(|slot| {
        if matches!(args.get(usize::from(*slot)), Some(Value::Object(_))) {
            None
        } else {
            Some("entry-object-param-not-object")
        }
    })
}

pub(super) fn entry_stable_preload_first_guard_miss_reason_with_args(
    rt: &Runtime,
    closure_id: rusty_js_gc::ObjectId,
    guards: &[EntryStablePreloadGuard],
    args: &[Value],
) -> Option<&'static str> {
    let closure_object = rt.obj(closure_id);
    let InternalKind::Closure(closure) = &closure_object.internal_kind else {
        return Some("owner-not-closure");
    };
    for guard in guards {
        match *guard {
            EntryStablePreloadGuard::Callee {
                upvalue_slot,
                callee_id,
                callee_proto_key,
                ..
            } => {
                let Some(cell) = closure.logical_capture_cell(upvalue_slot) else {
                    return Some("callee-upvalue-slot-missing");
                };
                let Value::Object(id) = &*cell.borrow() else {
                    return Some("callee-upvalue-not-object");
                };
                if *id != callee_id {
                    return Some("callee-object-id-changed");
                }
                let object = rt.obj(*id);
                let InternalKind::Closure(callee) = &object.internal_kind else {
                    return Some("callee-object-not-closure");
                };
                if callee.proto.is_class_constructor {
                    return Some("callee-class-constructor");
                }
                if callee.proto.is_async {
                    return Some("callee-async");
                }
                if callee.proto.is_generator {
                    return Some("callee-generator");
                }
                if callee.jit_disabled.get() {
                    return Some("callee-jit-disabled");
                }
                if std::rc::Rc::as_ptr(&callee.proto) as usize != callee_proto_key {
                    return Some("callee-proto-key-changed");
                }
            }
            EntryStablePreloadGuard::ArgumentCallee {
                arg_index,
                callee_id,
                callee_proto_key,
                ..
            } => {
                let Some(Value::Object(id)) = args.get(arg_index) else {
                    return Some("argument-callee-not-object");
                };
                if *id != callee_id {
                    return Some("argument-callee-object-id-changed");
                }
                let object = rt.obj(*id);
                let InternalKind::Closure(callee) = &object.internal_kind else {
                    return Some("argument-callee-not-closure");
                };
                if callee.proto.is_class_constructor {
                    return Some("argument-callee-class-constructor");
                }
                if callee.proto.is_async {
                    return Some("argument-callee-async");
                }
                if callee.proto.is_generator {
                    return Some("argument-callee-generator");
                }
                if callee.jit_disabled.get() {
                    return Some("argument-callee-jit-disabled");
                }
                if std::rc::Rc::as_ptr(&callee.proto) as usize != callee_proto_key {
                    return Some("argument-callee-proto-key-changed");
                }
            }
            EntryStablePreloadGuard::HostGlobal {
                upvalue_slot,
                object_id,
                object_kind,
                ..
            } => {
                if lejit_captured_entry_hostglobal_kind_guard_probe_enabled() {
                    let object = rt.obj(object_id);
                    let valid_kind = match object_kind {
                        rusty_js_jit::ic_table::HostGlobalObjectKind::Path => {
                            entry_object_is_path_namespace(object)
                        }
                        rusty_js_jit::ic_table::HostGlobalObjectKind::ArrayBuffer => {
                            entry_object_is_array_buffer_constructor(object)
                        }
                        rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer => {
                            entry_object_is_buffer_constructor(object)
                                || entry_object_is_fast_buffer_constructor(object)
                        }
                        rusty_js_jit::ic_table::HostGlobalObjectKind::Number => {
                            matches!(rt.global_get("Number"), Value::Object(global_id) if global_id == object_id)
                        }
                        _ => false,
                    };
                    if !valid_kind {
                        return Some("host-global-kind-mismatch");
                    }
                    continue;
                }
                let Some(cell) = closure.logical_capture_cell(upvalue_slot) else {
                    return Some("host-global-upvalue-slot-missing");
                };
                let Value::Object(id) = &*cell.borrow() else {
                    return Some("host-global-upvalue-not-object");
                };
                if *id != object_id {
                    return Some("host-global-object-id-changed");
                }
                let object = rt.obj(*id);
                let valid_kind = match object_kind {
                    rusty_js_jit::ic_table::HostGlobalObjectKind::Path => {
                        entry_object_is_path_namespace(object)
                    }
                    rusty_js_jit::ic_table::HostGlobalObjectKind::ArrayBuffer => {
                        entry_object_is_array_buffer_constructor(object)
                    }
                    rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer => {
                        entry_object_is_buffer_constructor(object)
                    }
                    rusty_js_jit::ic_table::HostGlobalObjectKind::Number => {
                        matches!(rt.global_get("Number"), Value::Object(global_id) if global_id == *id)
                    }
                    _ => false,
                };
                if !valid_kind {
                    return Some("host-global-kind-mismatch");
                }
            }
            EntryStablePreloadGuard::ObjectUpvalue {
                upvalue_slot,
                object_id,
                ..
            } => {
                let Some(cell) = closure.logical_capture_cell(upvalue_slot) else {
                    return Some("object-upvalue-slot-missing");
                };
                let Value::Object(id) = &*cell.borrow() else {
                    return Some("object-upvalue-not-object");
                };
                if *id != object_id {
                    return Some("object-upvalue-id-changed");
                }
            }
        }
    }
    None
}

fn stable_object_upvalue_probe_census_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("CRUFT_LEJIT_STABLE_OBJECT_UPVALUE_PROBE_CENSUS").is_some()
    })
}

fn trace_stable_object_upvalue_probe_census(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    duplicate_upvalue_slots: &[u16],
    stable_object_upvalue_preloads: &[rusty_js_jit::StableObjectUpvaluePreloadSpec],
    guards: &[EntryStablePreloadGuard],
) {
    if !stable_object_upvalue_probe_census_enabled() {
        return;
    }

    if duplicate_upvalue_slots.is_empty() {
        return;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row == 1 || row.is_power_of_two() {
        let object_slots = stable_object_upvalue_preloads
            .iter()
            .filter_map(|spec| spec.upvalue_slot)
            .collect::<Vec<_>>();
        let object_guards = guards
            .iter()
            .filter(|guard| matches!(guard, EntryStablePreloadGuard::ObjectUpvalue { .. }))
            .count();
        eprintln!(
            "[lejit-stable-object-upvalue-probe-census] row={row} params={} bytecode_len={} duplicate_upvalue_slots={duplicate_upvalue_slots:?} object_preload_slots={object_slots:?} object_guards={object_guards}",
            proto.params,
            proto.bytecode.len(),
        );
    }
}

pub(super) fn entry_stable_preload_probe_for_closure(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
) -> Option<EntryStablePreloadProbe> {
    let mut proto = (**closure.proto).clone();
    let mut bytecode =
        Vec::with_capacity(proto.bytecode.len() + closure.logical_capture_cells().len() * 6);
    let mut locals = proto.locals.clone();
    let mut stable_callee_preloads = Vec::new();
    let mut stable_host_global_preloads = Vec::new();
    let mut stable_object_upvalue_preloads = Vec::new();
    let mut stable_string_upvalue_preloads = Vec::new();
    let mut guards = Vec::new();
    let mut pc = 0usize;
    let mut rewrote_any = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();
    let mut duplicate_upvalue_slots = Vec::new();

    let mut source_pc = 0usize;
    while source_pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut source_pc) else {
            return None;
        };
        if matches!(op, Op::LoadUpvalue) && source_pc + 2 <= proto.bytecode.len() {
            let slot = decode_u16(&proto.bytecode, source_pc);
            if matches!(
                proto
                    .bytecode
                    .get(source_pc + 2)
                    .and_then(|byte| op_from_byte(*byte)),
                Some(Op::Dup)
            ) {
                duplicate_upvalue_slots.push(slot);
            }
        }
        let operand_end = source_pc.saturating_add(op.operand_size());
        if operand_end > proto.bytecode.len() {
            return None;
        }
        source_pc = operand_end;
    }

    while pc < proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return None;
        };
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));
        if matches!(op, Op::LoadUpvalue) {
            if pc + op.operand_size() > proto.bytecode.len() {
                return None;
            }
            let upvalue_slot = usize::from(decode_u16(&proto.bytecode, pc));
            pc += 2;
            if let Some(cell) = closure.logical_capture_cell(upvalue_slot) {
                let value = cell.borrow();
                if matches!(&*value, Value::String(_)) {
                    let local_slot = u16::try_from(locals.len()).ok()?;
                    let upvalue_name = proto
                        .upvalues
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!("<entry.string-upvalue.{upvalue_slot}.{upvalue_name}>"),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    bytecode.push(Op::LoadUpvalue as u8);
                    bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                    bytecode.push(Op::InitLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    bytecode.push(Op::LoadLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    stable_string_upvalue_preloads
                        .push(rusty_js_jit::StableStringUpvaluePreloadSpec { local_slot });
                    rewrote_any = true;
                    continue;
                }
            }
            if let Some((local_slot, preload, guard)) =
                entry_stable_preload_fact_for_upvalue(rt, closure, upvalue_slot, &mut locals)
            {
                bytecode.push(Op::LoadUpvalue as u8);
                bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                bytecode.push(Op::InitLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                bytecode.push(Op::LoadLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                match preload {
                    EntryStablePreloadKind::Callee => {
                        let facts = stable_callee_preload_facts(rt, &guard)?;
                        if facts.params > u8::MAX as u16 {
                            return None;
                        }
                        if facts.string_return && lejit_stable_string_return_preload_trace_enabled()
                        {
                            eprintln!(
                                "[lejit-stable-string-return-preload] callee_id={} params={} bytecode_len={} source_url=shared-fact published=true",
                                facts.callee_id.0, facts.params, facts.bytecode_len
                            );
                        }
                        let params = facts.params as u8;
                        stable_callee_preloads.push(rusty_js_jit::StableCalleePreloadSpec {
                            callee_slot: local_slot,
                            callee_payload: match guard {
                                EntryStablePreloadGuard::Callee { callee_id, .. } => {
                                    i64::from(callee_id.0)
                                }
                                EntryStablePreloadGuard::ArgumentCallee { .. } => return None,
                                EntryStablePreloadGuard::HostGlobal { .. } => return None,
                                EntryStablePreloadGuard::ObjectUpvalue { .. } => return None,
                            },
                            object_return_nonnull_guard_factory: facts
                                .object_return_nonnull_guard_factory,
                            string_return_arity: facts.string_return.then_some(params),
                            numeric_return_arity: facts.numeric_return.then_some(params),
                            object_arg_param_mask: facts.object_arg_param_mask,
                            object_mutation_arg_param_mask: facts.object_mutation_arg_param_mask,
                            bytecode_effect_descriptor: facts.bytecode_effect_descriptor,
                            pure_primitive_boolean_predicate_effect: facts
                                .pure_primitive_boolean_predicate_effect,
                        });
                    }
                    EntryStablePreloadKind::HostGlobal(object_kind) => {
                        stable_host_global_preloads.push(
                            rusty_js_jit::StableHostGlobalObjectPreloadSpec {
                                local_slot,
                                object_payload: match guard {
                                    EntryStablePreloadGuard::HostGlobal { object_id, .. } => {
                                        i64::from(object_id.0)
                                    }
                                    EntryStablePreloadGuard::ArgumentCallee { .. } => return None,
                                    EntryStablePreloadGuard::Callee { .. } => return None,
                                    EntryStablePreloadGuard::ObjectUpvalue { .. } => return None,
                                },
                                object_kind,
                            },
                        );
                    }
                    EntryStablePreloadKind::ObjectUpvalue => {
                        let (
                            object_return_nonnull_guard_factory,
                            object_arg_param_mask,
                            object_mutation_arg_param_mask,
                            object_id,
                            upvalue_slot,
                        ) = match guard {
                            EntryStablePreloadGuard::ObjectUpvalue {
                                object_return_nonnull_guard_factory,
                                object_arg_param_mask,
                                object_mutation_arg_param_mask,
                                object_id,
                                upvalue_slot,
                                ..
                            } => (
                                object_return_nonnull_guard_factory,
                                object_arg_param_mask,
                                object_mutation_arg_param_mask,
                                object_id,
                                upvalue_slot,
                            ),
                            EntryStablePreloadGuard::ArgumentCallee { .. } => return None,
                            EntryStablePreloadGuard::Callee { .. }
                            | EntryStablePreloadGuard::HostGlobal { .. } => return None,
                        };
                        stable_object_upvalue_preloads.push(
                            rusty_js_jit::StableObjectUpvaluePreloadSpec {
                                upvalue_slot: Some(upvalue_slot as u16),
                                local_slot,
                                object_payload: i64::from(object_id.0),
                                numeric_return_arity: None,
                                object_return_nonnull_guard_factory,
                                object_arg_param_mask,
                                object_mutation_arg_param_mask,
                            },
                        );
                    }
                }
                guards.push(guard);
                rewrote_any = true;
                continue;
            }
            bytecode.extend_from_slice(&proto.bytecode[op_pc..pc]);
            continue;
        }
        let operand_end = pc.saturating_add(op.operand_size());
        if operand_end > proto.bytecode.len() {
            return None;
        }
        bytecode.extend_from_slice(&proto.bytecode[op_pc..operand_end]);
        if matches!(
            op,
            Op::Jump | Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfTrueKeep | Op::JumpIfFalseKeep
        ) {
            jump_sites.push((op_pc, new_pc));
        }
        pc = operand_end;
    }
    pc_map.push((proto.bytecode.len(), bytecode.len()));

    let this_payload_only_probe = proto_reads_dynamic_this(&proto)
        && stable_callee_preloads.is_empty()
        && stable_host_global_preloads.is_empty()
        && stable_object_upvalue_preloads.is_empty()
        && stable_string_upvalue_preloads.is_empty();
    if (!rewrote_any && !this_payload_only_probe)
        || (!this_payload_only_probe
            && stable_callee_preloads.is_empty()
            && stable_host_global_preloads.is_empty()
            && stable_object_upvalue_preloads.is_empty()
            && stable_string_upvalue_preloads.is_empty())
    {
        return None;
    }
    if !jump_sites.is_empty() {
        osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)?;
    }
    proto.bytecode = bytecode;
    proto.locals = locals;
    trace_stable_object_upvalue_probe_census(
        &proto,
        &duplicate_upvalue_slots,
        &stable_object_upvalue_preloads,
        &guards,
    );
    Some(EntryStablePreloadProbe {
        proto,
        stable_callee_preloads,
        stable_host_global_preloads,
        stable_object_upvalue_preloads,
        stable_string_upvalue_preloads,
        guards,
    })
}

pub(super) fn entry_stable_preload_capture_representation_key(
    closure: &crate::value::ClosureInternals,
) -> Vec<u64> {
    closure
        .logical_capture_cells()
        .iter()
        .map(|cell| match &*cell.borrow() {
            Value::Undefined => 0,
            Value::Null => 1,
            Value::Boolean(value) => 2 + u64::from(*value),
            Value::Number(value) if value.is_finite() => 4,
            Value::Number(_) => 5,
            Value::String(value) => 6 | ((std::rc::Rc::as_ptr(value) as usize as u64) << 3),
            Value::BigInt(value) => 7 | ((std::rc::Rc::as_ptr(value) as usize as u64) << 3),
            Value::Symbol(value) => 8 | ((std::rc::Rc::as_ptr(value) as usize as u64) << 3),
            Value::Object(value) => 9 | (u64::from(value.0) << 3),
        })
        .collect()
}

pub(super) fn entry_stable_preload_probe_miss_summary_for_closure(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
) -> String {
    let mut rows = Vec::new();
    for (slot, cell) in closure.logical_capture_cells().iter().enumerate() {
        let name = closure
            .proto
            .upvalues
            .get(slot)
            .map(|desc| desc.name.as_str())
            .unwrap_or("<unnamed>");
        let value = cell.borrow();
        let summary = match &*value {
            Value::Object(id) => {
                let object = rt.obj(*id);
                let object_kind = match &object.internal_kind {
                    InternalKind::Closure(callee) => format!(
                        "closure(params={},bytecode_len={},class={},async={},generator={},jit_disabled={})",
                        callee.proto.params,
                        callee.proto.bytecode.len(),
                        callee.proto.is_class_constructor,
                        callee.proto.is_async,
                        callee.proto.is_generator,
                        callee.jit_disabled.get()
                    ),
                    InternalKind::Array => "array".to_string(),
                    InternalKind::Ordinary => "ordinary-object".to_string(),
                    other => format!("{other:?}"),
                };
                let preload_kind =
                    if entry_stable_preload_fact_for_upvalue(rt, closure, slot, &mut Vec::new())
                        .is_some()
                    {
                        "preloadable"
                    } else {
                        "not-preloadable"
                    };
                format!("object:{object_kind}:{preload_kind}")
            }
            Value::Undefined => "undefined:not-preloadable".to_string(),
            Value::Null => "null:not-preloadable".to_string(),
            Value::Boolean(_) => "boolean:not-preloadable".to_string(),
            Value::Number(n) => format!("number(finite={}):numeric-probe-only", n.is_finite()),
            Value::String(_) => "string:stable-string-preload".to_string(),
            Value::BigInt(_) => "bigint:not-preloadable".to_string(),
            Value::Symbol(_) => "symbol:not-preloadable".to_string(),
        };
        rows.push(format!("{slot}:{name}:{summary}"));
    }
    if rows.is_empty() {
        "none".to_string()
    } else {
        rows.join("|")
    }
}

pub(super) fn entry_empty_stable_preload_probe_for_closure(
    closure: &crate::value::ClosureInternals,
) -> EntryStablePreloadProbe {
    EntryStablePreloadProbe {
        proto: (**closure.proto).clone(),
        stable_callee_preloads: Vec::new(),
        stable_host_global_preloads: Vec::new(),
        stable_object_upvalue_preloads: Vec::new(),
        stable_string_upvalue_preloads: Vec::new(),
        guards: Vec::new(),
    }
}

pub(super) fn entry_stable_preload_fact_for_upvalue(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
    upvalue_slot: usize,
    locals: &mut Vec<rusty_js_bytecode::compiler::LocalDescriptor>,
) -> Option<(u16, EntryStablePreloadKind, EntryStablePreloadGuard)> {
    let cell = closure.logical_capture_cell(upvalue_slot)?;
    let Value::Object(id) = &*cell.borrow() else {
        return None;
    };
    let object = rt.obj(*id);
    let local_slot = u16::try_from(locals.len()).ok()?;
    let (kind, guard) = match &object.internal_kind {
        InternalKind::Closure(callee)
            if !callee.proto.is_class_constructor
                && !callee.proto.is_async
                && !callee.proto.is_generator
                && (!callee.jit_disabled.get()
                    || std::rc::Rc::ptr_eq(&callee.proto, &closure.proto)) =>
        {
            (
                EntryStablePreloadKind::Callee,
                EntryStablePreloadGuard::Callee {
                    upvalue_slot,
                    local_slot,
                    callee_id: *id,
                    callee_proto_key: std::rc::Rc::as_ptr(&callee.proto) as usize,
                },
            )
        }
        _ if entry_object_is_path_namespace(object) => (
            EntryStablePreloadKind::HostGlobal(rusty_js_jit::ic_table::HostGlobalObjectKind::Path),
            EntryStablePreloadGuard::HostGlobal {
                upvalue_slot,
                local_slot,
                object_id: *id,
                object_kind: rusty_js_jit::ic_table::HostGlobalObjectKind::Path,
            },
        ),
        _ if entry_object_is_buffer_constructor(object) => (
            EntryStablePreloadKind::HostGlobal(
                rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer,
            ),
            EntryStablePreloadGuard::HostGlobal {
                upvalue_slot,
                local_slot,
                object_id: *id,
                object_kind: rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer,
            },
        ),
        _ if entry_object_is_fast_buffer_constructor(object) => (
            EntryStablePreloadKind::HostGlobal(
                rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer,
            ),
            EntryStablePreloadGuard::HostGlobal {
                upvalue_slot,
                local_slot,
                object_id: *id,
                object_kind: rusty_js_jit::ic_table::HostGlobalObjectKind::Buffer,
            },
        ),
        _ if matches!(rt.global_get("Number"), Value::Object(global_id) if global_id == *id) => (
            EntryStablePreloadKind::HostGlobal(
                rusty_js_jit::ic_table::HostGlobalObjectKind::Number,
            ),
            EntryStablePreloadGuard::HostGlobal {
                upvalue_slot,
                local_slot,
                object_id: *id,
                object_kind: rusty_js_jit::ic_table::HostGlobalObjectKind::Number,
            },
        ),
        _ => {
            let (
                object_return_nonnull_guard_factory,
                object_arg_param_mask,
                object_mutation_arg_param_mask,
            ) = match &object.internal_kind {
                InternalKind::Closure(callee) => {
                    let access_masks = callee_param_object_access_masks(&callee.proto);
                    (
                        !callee.jit_disabled.get()
                            && (direct_objret_closure_factory(&callee.proto)
                                || direct_objret_binary_tree_factory(&callee.proto)),
                        access_masks.use_mask,
                        access_masks.mutation_mask,
                    )
                }
                _ => (false, 0, 0),
            };
            (
                EntryStablePreloadKind::ObjectUpvalue,
                EntryStablePreloadGuard::ObjectUpvalue {
                    upvalue_slot,
                    local_slot,
                    object_id: *id,
                    object_return_nonnull_guard_factory,
                    object_arg_param_mask,
                    object_mutation_arg_param_mask,
                },
            )
        }
    };
    let name = closure
        .proto
        .upvalues
        .get(upvalue_slot)
        .map(|desc| desc.name.as_str())
        .unwrap_or("<unnamed>");
    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
        name: format!("<entry.upvalue.{upvalue_slot}.{name}>"),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: true,
    });
    Some((local_slot, kind, guard))
}

pub(super) fn entry_numeric_captured_state_probe_for_closure(
    closure: &crate::value::ClosureInternals,
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Result<EntryNumericCapturedStateProbe, &'static str> {
    entry_numeric_captured_state_probe_for_upvalues_and_bindings(
        source_proto,
        closure.logical_capture_cells(),
        closure.logical_capture_bindings(),
    )
}

pub(super) fn entry_numeric_captured_state_probe_for_upvalues(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    upvalues: &[crate::value::UpvalueCell],
) -> Result<EntryNumericCapturedStateProbe, &'static str> {
    entry_numeric_captured_state_probe_for_upvalues_inner(source_proto, upvalues, None, false)
}

pub(super) fn entry_numeric_captured_state_probe_for_upvalues_and_bindings(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    upvalues: &[crate::value::UpvalueCell],
    captured_bindings: &[crate::value::CapturedBinding],
) -> Result<EntryNumericCapturedStateProbe, &'static str> {
    entry_numeric_captured_state_probe_for_upvalues_inner(
        source_proto,
        upvalues,
        Some(captured_bindings),
        false,
    )
}

pub(super) fn entry_numeric_captured_state_payload_probe_for_upvalues(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    upvalues: &[crate::value::UpvalueCell],
) -> Result<EntryNumericCapturedStateProbe, &'static str> {
    entry_numeric_captured_state_probe_for_upvalues_inner(source_proto, upvalues, None, true)
}

fn captured_binding_cell_value(
    captured_bindings: Option<&[crate::value::CapturedBinding]>,
    upvalue_slot: usize,
) -> Option<Value> {
    let binding = captured_bindings?.get(upvalue_slot)?;
    match binding {
        crate::value::CapturedBinding::Cell(cell)
        | crate::value::CapturedBinding::EvalVarShadow { cell, .. }
        | crate::value::CapturedBinding::ImmutableSelfName { cell, .. } => {
            Some(cell.borrow().clone())
        }
        crate::value::CapturedBinding::GlobalObject { .. }
        | crate::value::CapturedBinding::ScriptGlobalVar { .. } => None,
    }
}

fn entry_numeric_captured_state_probe_for_upvalues_inner(
    source_proto: &rusty_js_bytecode::compiler::FunctionProto,
    upvalues: &[crate::value::UpvalueCell],
    captured_bindings: Option<&[crate::value::CapturedBinding]>,
    payload_backed_numeric_preloads: bool,
) -> Result<EntryNumericCapturedStateProbe, &'static str> {
    let mut proto = source_proto.clone();
    let mut bytecode = Vec::with_capacity(proto.bytecode.len() + upvalues.len() * 6);
    let mut locals = proto.locals.clone();
    let mut numeric_specs = Vec::new();
    let mut object_specs = Vec::new();
    let mut string_specs = Vec::new();
    let mut boolean_truthy_rewrites = 0usize;
    let mut numeric_writebacks = Vec::new();
    let mut numeric_writeback_non_cell_upvalues = Vec::new();
    let mut value_writebacks = Vec::new();
    let mut numeric_upvalue_locals: std::collections::HashMap<usize, u16> =
        std::collections::HashMap::new();
    let mut object_upvalue_locals: std::collections::HashMap<usize, u16> =
        std::collections::HashMap::new();
    let mut string_upvalue_locals: std::collections::HashMap<usize, u16> =
        std::collections::HashMap::new();
    let mut pc = 0usize;
    let mut rewrote_any = false;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();
    let mut truncate_after_return_before_pc: Option<usize> = None;

    while pc < proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return Err("malformed opcode");
        };
        let operand_end = pc
            .checked_add(op.operand_size())
            .ok_or("malformed operand length")?;
        if operand_end > proto.bytecode.len() {
            return Err("truncated operand");
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));

        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(&proto.bytecode, pc));
            let Some(cell) = upvalues.get(upvalue_slot) else {
                return Err("missing load upvalue cell");
            };
            let captured_binding_value =
                captured_binding_cell_value(captured_bindings, upvalue_slot);
            let owned_value;
            let value = if let Some(value) = captured_binding_value.as_ref() {
                value
            } else {
                owned_value = cell.borrow().clone();
                &owned_value
            };
            if let Value::Number(n) = value {
                if !n.is_finite() {
                    bytecode.extend_from_slice(&proto.bytecode[op_pc..operand_end]);
                    pc = operand_end;
                    continue;
                }
                let next_op = proto
                    .bytecode
                    .get(operand_end)
                    .and_then(|b| op_from_byte(*b));
                if matches!(next_op, Some(Op::InitLocal | Op::StoreLocal)) {
                    let store_pc = operand_end;
                    let local_operand_pc = store_pc + 1;
                    let local_operand_end = local_operand_pc
                        .checked_add(2)
                        .ok_or("malformed numeric upvalue preload local operand")?;
                    if local_operand_end > proto.bytecode.len() {
                        return Err("truncated numeric upvalue preload local operand");
                    }
                    let local_slot = decode_u16(&proto.bytecode, local_operand_pc);
                    let new_store_pc = bytecode.len() + 3;
                    pc_map.push((store_pc, new_store_pc));
                    if payload_backed_numeric_preloads {
                        bytecode.push(Op::LoadUpvalue as u8);
                        bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                    } else {
                        let const_idx = proto.constants.intern(Constant::Number(*n));
                        bytecode.push(Op::PushConst as u8);
                        bytecode.extend_from_slice(&const_idx.to_le_bytes());
                    }
                    bytecode.push(op as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    if !numeric_specs.iter().any(
                        |spec: &rusty_js_jit::StableNumericUpvaluePreloadSpec| {
                            spec.local_slot == local_slot
                        },
                    ) {
                        numeric_specs
                            .push(rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot });
                    }
                    numeric_upvalue_locals.insert(upvalue_slot, local_slot);
                    rewrote_any = true;
                    pc = local_operand_end;
                    continue;
                }
                let local_slot = if let Some(local_slot) =
                    numeric_upvalue_locals.get(&upvalue_slot).copied()
                {
                    local_slot
                } else {
                    let local_slot = u16::try_from(locals.len()).map_err(|_| "too many locals")?;
                    let upvalue_name = source_proto
                        .upvalues
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!("<entry.numeric-upvalue.{upvalue_slot}.{upvalue_name}>"),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    if payload_backed_numeric_preloads {
                        bytecode.push(Op::LoadUpvalue as u8);
                        bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                    } else {
                        let const_idx = proto.constants.intern(Constant::Number(*n));
                        bytecode.push(Op::PushConst as u8);
                        bytecode.extend_from_slice(&const_idx.to_le_bytes());
                    }
                    bytecode.push(Op::InitLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    numeric_specs
                        .push(rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot });
                    numeric_upvalue_locals.insert(upvalue_slot, local_slot);
                    local_slot
                };
                bytecode.push(Op::LoadLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                rewrote_any = true;
                pc = operand_end;
                continue;
            }
            if let Value::Object(object_id) = value {
                let local_slot = if let Some(local_slot) =
                    object_upvalue_locals.get(&upvalue_slot).copied()
                {
                    local_slot
                } else {
                    let local_slot = u16::try_from(locals.len()).map_err(|_| "too many locals")?;
                    let upvalue_name = source_proto
                        .upvalues
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!("<entry.object-upvalue.{upvalue_slot}.{upvalue_name}>"),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    bytecode.push(Op::LoadUpvalue as u8);
                    bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                    bytecode.push(Op::InitLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    object_specs.push(rusty_js_jit::StableObjectUpvaluePreloadSpec {
                        upvalue_slot: Some(upvalue_slot as u16),
                        local_slot,
                        object_payload: i64::from(object_id.0),
                        numeric_return_arity: None,
                        object_return_nonnull_guard_factory: false,
                        object_arg_param_mask: 0,
                        object_mutation_arg_param_mask: 0,
                    });
                    object_upvalue_locals.insert(upvalue_slot, local_slot);
                    local_slot
                };
                bytecode.push(Op::LoadLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                rewrote_any = true;
                pc = operand_end;
                continue;
            }
            if matches!(value, Value::String(_)) {
                let next_op = proto
                    .bytecode
                    .get(operand_end)
                    .and_then(|b| op_from_byte(*b));
                if matches!(next_op, Some(Op::PushConst | Op::PushLiteral))
                    && operand_end + 8 <= proto.bytecode.len()
                    && matches!(
                        proto
                            .bytecode
                            .get(operand_end + 3)
                            .and_then(|b| op_from_byte(*b)),
                        Some(Op::StrictEq)
                    )
                    && matches!(
                        proto
                            .bytecode
                            .get(operand_end + 4)
                            .and_then(|b| op_from_byte(*b)),
                        Some(Op::JumpIfFalse)
                    )
                {
                    let literal_idx = decode_u16(&proto.bytecode, operand_end + 1);
                    let literal = match next_op {
                        Some(Op::PushConst) => proto.constants.get(literal_idx),
                        Some(Op::PushLiteral) => {
                            proto.constants.get_literal(u32::from(literal_idx))
                        }
                        _ => None,
                    };
                    let captured_string = match value {
                        Value::String(s) => Some(s.as_str()),
                        _ => None,
                    };
                    let literal_string = match literal {
                        Some(Constant::String(s)) => Some(s.as_str()),
                        _ => None,
                    };
                    let false_target = (operand_end + 4)
                        .wrapping_add(5)
                        .wrapping_add_signed(decode_i32(&proto.bytecode, operand_end + 5) as isize);
                    if captured_string.is_some()
                        && captured_string == literal_string
                        && false_target <= proto.bytecode.len()
                    {
                        let mut scan_pc = operand_end + 9;
                        let mut true_arm_return_pc = None;
                        while scan_pc < false_target {
                            let return_pc = scan_pc;
                            let Some(scan_op) = consume_op(&proto.bytecode, &mut scan_pc) else {
                                break;
                            };
                            let scan_operand_end = scan_pc.saturating_add(scan_op.operand_size());
                            if scan_operand_end > false_target {
                                break;
                            }
                            if matches!(scan_op, Op::Return | Op::ReturnUndef) {
                                true_arm_return_pc = Some(return_pc);
                                break;
                            }
                            scan_pc = scan_operand_end;
                        }
                        if let Some(return_pc) = true_arm_return_pc {

                            pc = operand_end + 9;
                            truncate_after_return_before_pc = Some(false_target);
                            pc_map.push((return_pc, bytecode.len()));
                            rewrote_any = true;
                            continue;
                        }
                    }
                }
                let local_slot = if let Some(local_slot) =
                    string_upvalue_locals.get(&upvalue_slot).copied()
                {
                    local_slot
                } else {
                    let local_slot = u16::try_from(locals.len()).map_err(|_| "too many locals")?;
                    let upvalue_name = source_proto
                        .upvalues
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!("<entry.string-upvalue.{upvalue_slot}.{upvalue_name}>"),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    bytecode.push(Op::LoadUpvalue as u8);
                    bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                    bytecode.push(Op::InitLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    string_specs.push(rusty_js_jit::StableStringUpvaluePreloadSpec { local_slot });
                    string_upvalue_locals.insert(upvalue_slot, local_slot);
                    local_slot
                };
                bytecode.push(Op::LoadLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                rewrote_any = true;
                pc = operand_end;
                continue;
            }
            if let Value::Boolean(boolean_value) = value {
                let next_op = proto
                    .bytecode
                    .get(operand_end)
                    .and_then(|b| op_from_byte(*b));
                if matches!(next_op, Some(Op::JumpIfTrue | Op::JumpIfFalse)) {
                    bytecode.push(Op::PushI32 as u8);
                    bytecode.extend_from_slice(&(i32::from(*boolean_value)).to_le_bytes());
                    boolean_truthy_rewrites += 1;
                    rewrote_any = true;
                    pc = operand_end;
                    continue;
                }
            }
            if let Some(arity) = captured_value_upvalue_helper_call_writeback_arity(
                &proto.bytecode,
                op_pc,
                upvalue_slot,
            ) {
                if arity == 4 && matches!(*value, Value::Undefined) {
                    bytecode.push(Op::PushUndef as u8);
                    if !value_writebacks
                        .iter()
                        .any(|writeback: &DirectCalleeValueWriteback| {
                            writeback.upvalue_slot == upvalue_slot
                        })
                    {
                        value_writebacks.push(DirectCalleeValueWriteback { upvalue_slot });
                    }
                    rewrote_any = true;
                    pc = operand_end;
                    continue;
                }
                return Err(captured_value_helper_call_writeback_unsupported_reason(
                    arity,
                ));
            }
        }

        if matches!(op, Op::StoreUpvalue | Op::StoreUpvalueRaw) {
            let upvalue_slot = usize::from(decode_u16(&proto.bytecode, pc));
            let Some(cell) = upvalues.get(upvalue_slot) else {
                return Err("missing store upvalue cell");
            };
            let value = cell.borrow();
            if let Value::Number(n) = *value {
                if !n.is_finite() {
                    return Err("store numeric upvalue is nonfinite");
                }
                let local_slot = if let Some(local_slot) =
                    numeric_upvalue_locals.get(&upvalue_slot).copied()
                {
                    local_slot
                } else {
                    let local_slot = u16::try_from(locals.len()).map_err(|_| "too many locals")?;
                    let upvalue_name = source_proto
                        .upvalues
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!("<entry.numeric-upvalue.{upvalue_slot}.{upvalue_name}>"),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    numeric_specs
                        .push(rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot });
                    numeric_upvalue_locals.insert(upvalue_slot, local_slot);
                    local_slot
                };
                if !numeric_writebacks
                    .iter()
                    .any(|writeback: &DirectCalleeNumericWriteback| {
                        writeback.upvalue_slot == upvalue_slot
                    })
                {
                    if let Some(captured_bindings) = captured_bindings {
                        let binding_commit_supported = matches!(
                            captured_bindings.get(upvalue_slot),
                            Some(crate::value::CapturedBinding::Cell(_))
                                | Some(crate::value::CapturedBinding::GlobalObject { .. })
                                | Some(crate::value::CapturedBinding::ScriptGlobalVar { .. })
                                | Some(crate::value::CapturedBinding::EvalVarShadow { .. })
                        );
                        if !binding_commit_supported
                            && !numeric_writeback_non_cell_upvalues.contains(&upvalue_slot)
                        {
                            numeric_writeback_non_cell_upvalues.push(upvalue_slot);
                        }
                    }
                    numeric_writebacks.push(DirectCalleeNumericWriteback {
                        upvalue_slot,
                        local_slot,
                        value_bits: n.to_bits(),
                    });
                }
                bytecode.push(Op::StoreLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                rewrote_any = true;
                pc = operand_end;
                continue;
            }
        }

        bytecode.extend_from_slice(&proto.bytecode[op_pc..operand_end]);
        if matches!(
            op,
            Op::Jump | Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfTrueKeep | Op::JumpIfFalseKeep
        ) {
            jump_sites.push((op_pc, new_pc));
        }
        if let Some(false_target) = truncate_after_return_before_pc {
            if op_pc < false_target && matches!(op, Op::Return | Op::ReturnUndef) {
                pc = proto.bytecode.len();
                break;
            }
        }
        pc = operand_end;
    }
    pc_map.push((proto.bytecode.len(), bytecode.len()));

    if !rewrote_any {
        return Err("no finite numeric captured-state rewrites");
    }
    osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)
        .ok_or("jump target remap failed")?;
    proto.bytecode = bytecode;
    proto.locals = locals;
    register_scanner_numeric_captured_state_pc_map_for_proto_key(
        proto.bytecode.as_ptr() as usize,
        pc_map.clone(),
    );
    Ok(EntryNumericCapturedStateProbe {
        proto,
        numeric_specs,
        object_specs,
        string_specs,
        boolean_truthy_rewrites,
        numeric_writebacks,
        numeric_writeback_non_cell_upvalues,
        value_writebacks,
    })
}

pub(super) fn proto_accesses_private_method_call(proto: &rusty_js_bytecode::FunctionProto) -> bool {
    let bc = proto.bytecode.as_slice();
    let mut has_private_get = false;
    let mut has_method_call = false;
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            break;
        };
        match op {
            rusty_js_bytecode::Op::GetProp | rusty_js_bytecode::Op::GetPropOnObject => {
                if pc + 3 <= bc.len() {
                    let idx = decode_u16(bc, pc + 1);
                    if let Some(rusty_js_bytecode::Constant::String(s)) = proto.constants.get(idx) {
                        if s.starts_with('#') {
                            has_private_get = true;
                        }
                    }
                }
            }
            rusty_js_bytecode::Op::CallMethod
            | rusty_js_bytecode::Op::TailCallMethod
            | rusty_js_bytecode::Op::CallMethodIcCached => {
                has_method_call = true;
            }
            _ => {}
        }
        if has_private_get && has_method_call {
            return true;
        }
        pc += 1 + op.operand_size();
    }
    for c in proto.constants.entries() {
        if let rusty_js_bytecode::Constant::Function(nested) = c {
            if proto_accesses_private_method_call(nested) {
                return true;
            }
        }
    }
    false
}

pub(super) fn proto_has_side_effect_only_call_result_pop(
    proto: &rusty_js_bytecode::FunctionProto,
) -> bool {
    if proto.params == 0 && !proto.upvalues.is_empty() && proto.bytecode.len() <= 24 {
        return true;
    }
    if call_result_pop_fact::has_call_result_pop(&proto.bytecode) {
        return true;
    }
    for c in proto.constants.entries() {
        if let rusty_js_bytecode::Constant::Function(nested) = c {
            if proto_has_side_effect_only_call_result_pop(nested) {
                return true;
            }
        }
    }
    false
}

pub(super) fn proto_side_effect_only_call_result_pop_summary(
    proto: &rusty_js_bytecode::FunctionProto,
) -> String {
    let mut rows = Vec::new();
    if proto.params == 0 && !proto.upvalues.is_empty() && proto.bytecode.len() <= 24 {
        rows.push(format!(
            "tiny-captured-zero-arg params={} upvalues={} bytecode_len={}",
            proto.params,
            proto.upvalues.len(),
            proto.bytecode.len()
        ));
    }
    collect_side_effect_only_call_result_pop_summary(proto, "", &mut rows);
    if rows.is_empty() {
        "none".to_string()
    } else {
        rows.join(";")
    }
}

fn collect_side_effect_only_call_result_pop_summary(
    proto: &rusty_js_bytecode::FunctionProto,
    prefix: &str,
    rows: &mut Vec<String>,
) {
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            break;
        };
        let operand_end = pc + 1 + op.operand_size();
        if operand_end > bc.len() {
            break;
        }
        if matches!(
            op,
            Op::Call
                | Op::CallMethod
                | Op::CallMethodIcCached
                | Op::TailCall
                | Op::TailCallMethod
                | Op::New
        ) {
            let pop_scan_end = operand_end
                .saturating_add(2)
                .min(bc.len().saturating_sub(1));
            if pc + 1 <= pop_scan_end {
                for candidate_pc in pc + 1..=pop_scan_end {
                    if matches!(op_from_byte(bc[candidate_pc]), Some(Op::Pop)) {
                        let site = if prefix.is_empty() {
                            format!(
                                "site op={:?} pc={} operand_end={} pop_pc={} scan_end={}",
                                op, pc, operand_end, candidate_pc, pop_scan_end
                            )
                        } else {
                            format!(
                                "site nested={} op={:?} pc={} operand_end={} pop_pc={} scan_end={}",
                                prefix, op, pc, operand_end, candidate_pc, pop_scan_end
                            )
                        };
                        rows.push(site);
                    }
                }
            }
        }
        pc = operand_end;
    }
    for (idx, c) in proto.constants.entries().iter().enumerate() {
        if let rusty_js_bytecode::Constant::Function(nested) = c {
            let nested_prefix = if prefix.is_empty() {
                format!("const{}", idx)
            } else {
                format!("{}.const{}", prefix, idx)
            };
            if nested.params == 0 && !nested.upvalues.is_empty() && nested.bytecode.len() <= 24 {
                rows.push(format!(
                    "tiny-captured-zero-arg nested={} params={} upvalues={} bytecode_len={}",
                    nested_prefix,
                    nested.params,
                    nested.upvalues.len(),
                    nested.bytecode.len()
                ));
            }
            collect_side_effect_only_call_result_pop_summary(nested.as_ref(), &nested_prefix, rows);
        }
    }
}

pub(super) fn proto_is_self_recursive(proto: &rusty_js_bytecode::FunctionProto) -> bool {
    let name = proto.display_name.as_str();
    if name.is_empty() {
        return false;
    }
    let bc = proto.bytecode.as_slice();
    let mut refs_self = false;
    let mut has_call = false;
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            break;
        };
        match op {
            rusty_js_bytecode::Op::LoadGlobal | rusty_js_bytecode::Op::LoadGlobalOrUndef => {
                if pc + 3 <= bc.len() {
                    let idx = decode_u16(bc, pc + 1);
                    if let Some(rusty_js_bytecode::Constant::String(s)) = proto.constants.get(idx) {
                        if s == name {
                            refs_self = true;
                        }
                    }
                }
            }
            rusty_js_bytecode::Op::LoadUpvalue => {
                if pc + 3 <= bc.len() {
                    let idx = decode_u16(bc, pc + 1) as usize;
                    if proto.upvalues.get(idx).map(|u| u.name.as_str()) == Some(name) {
                        refs_self = true;
                    }
                }
            }
            rusty_js_bytecode::Op::Call => has_call = true,
            _ => {}
        }
        if refs_self && has_call {
            return true;
        }
        pc += 1 + op.operand_size();
    }
    false
}

pub(super) fn proto_is_wide_string_literal_classifier(
    proto: &rusty_js_bytecode::FunctionProto,
) -> bool {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || proto.bytecode.len() <= 256
    {
        return false;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut saw_numeric_discriminator = false;
    let mut string_literals = 0usize;
    let mut strict_eq = 0usize;
    while pc < bc.len() {
        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::LoadLocal | Op::StoreLocal => {
                if pc + 2 > bc.len() {
                    return false;
                }
                pc += 2;
            }
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                if pc + 1 > bc.len() {
                    return false;
                }
                pc += 2;
            }
            Op::PushI32 => {
                saw_numeric_discriminator = true;
                if pc + 4 > bc.len() {
                    return false;
                }
                pc += 4;
            }
            Op::PushLiteral => {
                if pc + 2 > bc.len() {
                    return false;
                }
                let idx = decode_u16(bc, pc);
                if matches!(
                    proto.constants.get_literal(u32::from(idx)),
                    Some(Constant::String(_))
                ) {
                    string_literals += 1;
                }
                pc += 2;
            }
            Op::PushLiteral32 => {
                if pc + 4 > bc.len() {
                    return false;
                }
                let idx = u32::from_le_bytes([bc[pc], bc[pc + 1], bc[pc + 2], bc[pc + 3]]);
                if matches!(proto.constants.get_literal(idx), Some(Constant::String(_))) {
                    string_literals += 1;
                }
                pc += 4;
            }
            Op::StrictEq => strict_eq += 1,
            Op::Jump | Op::JumpIfTrue | Op::JumpIfFalse => {
                if pc + 4 > bc.len() {
                    return false;
                }
                pc += 4;
            }
            Op::Return | Op::ReturnUndef => {}
            _ => return false,
        }
    }

    saw_numeric_discriminator && string_literals >= 8 && strict_eq >= 8
}

fn proto_writes_captured_state(proto: &rusty_js_bytecode::FunctionProto) -> bool {
    static INSTRUCTION_LENGTHS: std::sync::OnceLock<[u8; 256]> = std::sync::OnceLock::new();
    let lengths = INSTRUCTION_LENGTHS.get_or_init(|| {
        let mut lengths = [0; 256];
        for (byte, length) in lengths.iter_mut().enumerate() {
            if let Some(op) = op_from_byte(byte as u8) {
                *length = u8::try_from(1 + op.operand_size()).expect("opcode width fits in u8");
            }
        }
        lengths
    });
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bc.len() {
        let byte = bc[pc];
        let length = lengths[byte as usize];
        if length == 0 {
            break;
        }
        if byte == Op::StoreUpvalue as u8 || byte == Op::StoreUpvalueRaw as u8 {
            return true;
        }
        pc += usize::from(length);
    }
    false
}

pub(super) fn dynamic_this_field_increment_key(
    proto: &rusty_js_bytecode::FunctionProto,
) -> Option<String> {
    if proto.params != 0
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.is_empty()
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushThis)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushThis)) {
        return None;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::GetProp | Op::GetPropOnObject)
    ) {
        return None;
    }
    let read_idx = decode_u16(bc, pc);
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 1 {
        return None;
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        return None;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::SetProp | Op::SetPropStrict)
    ) {
        return None;
    }
    let write_idx = decode_u16(bc, pc);
    pc += 2;
    if read_idx != write_idx {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::ReturnUndef)) || pc != bc.len() {
        return None;
    }
    match proto.constants.get(read_idx) {
        Some(rusty_js_bytecode::Constant::String(key))
            if !key.starts_with("__")
                && !key.starts_with("@@")
                && Runtime::canonical_array_index_key(key).is_none() =>
        {
            Some(key.clone())
        }
        _ => None,
    }
}

pub(super) fn lejit_entry_params_eligible(params: u16, entry0_enabled: bool) -> bool {
    params == 1 || params == 2 || params == 3 || (params == 0 && entry0_enabled)
}

pub(super) fn lejit_entry_params_eligible_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    entry0_enabled: bool,
) -> bool {
    lejit_entry_params_eligible(proto.params, entry0_enabled)
        || lejit_arity4_object_factory_entry_candidate(proto)
        || lejit_entry_this_constructor_field_store_candidate(proto)
}

pub(super) fn lejit_entry0_enabled_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    lejit_entry0_enabled() || lejit_typescript_scanner_scan_zero_arg_entry_candidate(proto)
}

pub(super) fn lejit_entry0_switch_discriminator_refused(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    proto.params == 0
        && proto
            .locals
            .iter()
            .any(|local| local.name.starts_with("<switch.disc>"))
}

pub(super) fn lejit_stable_preload_zero_arg_entry0_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    stable_probe: &EntryStablePreloadProbe,
) -> bool {
    let contains_construct = proto
        .bytecode
        .iter()
        .any(|byte| matches!(op_from_byte(*byte), Some(Op::New)));
    proto.params == 0
        && !lejit_entry0_switch_discriminator_refused(proto)
        && proto.function_length == 0
        && proto.has_simple_parameters
        && proto.rest_param_slot.is_none()
        && proto.arguments_slot.is_none()
        && !proto.is_async
        && !proto.is_generator
        && !proto.is_class_constructor
        && !contains_construct
        && (proto_reads_dynamic_this(proto)
            || !stable_probe.stable_callee_preloads.is_empty()
            || !stable_probe.stable_host_global_preloads.is_empty()
            || !stable_probe.stable_object_upvalue_preloads.is_empty()
            || !stable_probe.stable_string_upvalue_preloads.is_empty())
}

pub(super) fn lejit_entry_parser_state_stable_this_payload_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    stable_probe: &EntryStablePreloadProbe,
) -> bool {
    lejit_entry_parser_state_this_payload_shape_candidate(proto, 1536, 3)
        && stable_probe.proto.bytecode.len() <= proto.bytecode.len().saturating_add(128)
        && stable_probe.stable_host_global_preloads.is_empty()
        && (!stable_probe.stable_callee_preloads.is_empty()
            || !stable_probe.stable_object_upvalue_preloads.is_empty()
            || !stable_probe.stable_string_upvalue_preloads.is_empty())
        && lejit_entry_parser_state_this_payload_shape_candidate(&stable_probe.proto, 1600, 3)
}

pub(super) fn lejit_effective_entry_threshold_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    default_threshold: u32,
) -> u32 {
    trace_spectral_indexed_void_wrapper_threshold_classification(proto);
    if lejit_typescript_scanner_scan_zero_arg_entry_candidate(proto) {
        default_threshold.min(256)
    } else if lejit_captured_indexed_void_wrapper_entry_candidate(proto) {
        default_threshold.min(16)
    } else if lejit_captured_side_effect_void_wrapper_entry_candidate(proto) {
        default_threshold.min(16)
    } else if lejit_plain_direct_object_field_rmw_entry_candidate(proto) {
        default_threshold.min(16)
    } else if lejit_entry_this_constructor_field_store_candidate(proto)
        || lejit_entry_this_initializer_with_defaults_candidate(proto)
    {
        default_threshold.min(16)
    } else if direct_call_arity2_cache_constructor_store_shape(proto) {
        default_threshold.min(16)
    } else if lejit_entry_parser_state_loop_body_low_count_candidate(proto) {
        default_threshold.min(3)
    } else if lejit_entry_parser_state_this_payload_candidate(proto) {
        default_threshold.min(16)
    } else if lejit_forof_object_checksum_entry_candidate(proto) {
        if lejit_knucleotide_checksum_early_entry_threshold_enabled() {
            default_threshold.min(1)
        } else {
            default_threshold.min(5)
        }
    } else if lejit_knucleotide_countframes_entry_candidate(proto)
        && lejit_knucleotide_countframes_early_entry_threshold_enabled()
    {
        default_threshold.min(1)
    } else if lejit_self_recursive_stable_preload_entry_enabled() && proto_is_self_recursive(proto)
    {
        default_threshold.min(1)
    } else {
        default_threshold
    }
}

fn lejit_knucleotide_countframes_entry_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    proto.display_name == "countFrames"
        && proto.params == 1
        && proto.bytecode.len() <= 256
        && proto.rest_param_slot.is_none()
        && proto.arguments_slot.is_none()
        && !proto.is_class_constructor
        && !proto.is_async
        && !proto.is_generator
        && !proto_reads_dynamic_this(proto)
}

fn lejit_plain_direct_object_field_rmw_entry_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.params == 0
        || proto.params > 3
    {
        return false;
    }
    let mut pc = 0usize;
    let mut get_prop_on_object_count = 0usize;
    let mut set_prop_on_object_count = 0usize;
    let mut arithmetic_count = 0usize;
    let mut backward_jump_count = 0usize;
    while pc < proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return false;
        };
        let operand_end = pc.saturating_add(op.operand_size());
        if operand_end > proto.bytecode.len() {
            return false;
        }
        match op {
            Op::GetProp | Op::GetPropOnObject => get_prop_on_object_count += 1,
            Op::SetProp | Op::SetPropStrict => set_prop_on_object_count += 1,
            Op::Add | Op::Sub | Op::Mul | Op::Div => arithmetic_count += 1,
            Op::Jump | Op::JumpIfFalse | Op::JumpIfTrue => {
                if op.operand_size() == 4 {
                    let disp = decode_i32(&proto.bytecode, pc);
                    if disp < 0 {
                        backward_jump_count += 1;
                    }
                }
            }
            _ => {}
        }
        pc = operand_end;
        if pc <= op_pc {
            return false;
        }
    }
    set_prop_on_object_count >= 2
        && get_prop_on_object_count >= set_prop_on_object_count
        && arithmetic_count >= set_prop_on_object_count
        && backward_jump_count > 0
}

fn trace_spectral_indexed_void_wrapper_threshold_classification(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) {
    if !lejit_entry_trace_enabled() || !matches!(proto.display_name.as_str(), "Au" | "Atu") {
        return;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row > 32 && !row.is_power_of_two() {
        return;
    }
    let mut pc = 0usize;
    let mut has_load_upvalue = false;
    let mut has_call2 = false;
    let mut has_getindex = false;
    let mut has_setindex = false;
    let mut has_return_undef = false;
    let mut has_return = false;
    let mut decode_ok = true;
    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            decode_ok = false;
            break;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => {
                decode_ok = false;
                break;
            }
        };
        match op {
            Op::LoadUpvalue => has_load_upvalue = true,
            Op::Call => {
                if proto.bytecode.get(pc).copied() == Some(2) {
                    has_call2 = true;
                }
            }
            Op::GetIndex => has_getindex = true,
            Op::SetIndex | Op::SetIndexStrict => has_setindex = true,
            Op::ReturnUndef => has_return_undef = true,
            Op::Return => has_return = true,
            _ => {}
        }
        pc = operand_end;
    }
    let candidate = proto.params == 2
        && proto.rest_param_slot.is_none()
        && proto.arguments_slot.is_none()
        && !proto.is_class_constructor
        && !proto.is_async
        && !proto.is_generator
        && proto.upvalues.len() >= 2
        && decode_ok
        && has_load_upvalue
        && has_call2
        && has_getindex
        && has_setindex
        && has_return_undef
        && !has_return;
    eprintln!(
        "[entry-jit-trace] spectral-indexed-void-wrapper-threshold-classifier row={} name={} params={} upvalues={} bytecode_len={} rest={} arguments={} class={} async={} generator={} decode_ok={} has_load_upvalue={} has_call2={} has_getindex={} has_setindex={} has_return_undef={} has_return={} candidate={}",
        row,
        proto.display_name,
        proto.params,
        proto.upvalues.len(),
        proto.bytecode.len(),
        proto.rest_param_slot.is_some(),
        proto.arguments_slot.is_some(),
        proto.is_class_constructor,
        proto.is_async,
        proto.is_generator,
        decode_ok,
        has_load_upvalue,
        has_call2,
        has_getindex,
        has_setindex,
        has_return_undef,
        has_return,
        candidate
    );
}

fn lejit_captured_indexed_void_wrapper_entry_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 2
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
    {
        return false;
    }
    if proto.upvalues.len() < 2 {
        return false;
    }

    let mut pc = 0usize;
    let mut has_load_upvalue = false;
    let mut has_call2 = false;
    let mut has_getindex = false;
    let mut has_setindex = false;
    let mut has_return_undef = false;
    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => return false,
        };
        match op {
            Op::LoadUpvalue => has_load_upvalue = true,
            Op::Call => {
                if proto.bytecode.get(pc).copied() == Some(2) {
                    has_call2 = true;
                }
            }
            Op::GetIndex => has_getindex = true,
            Op::SetIndex | Op::SetIndexStrict => has_setindex = true,
            Op::ReturnUndef => has_return_undef = true,
            Op::Return => return false,
            _ => {}
        }
        pc = operand_end;
    }
    has_load_upvalue && has_call2 && has_getindex && has_setindex && has_return_undef
}

fn lejit_captured_side_effect_void_wrapper_entry_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params == 0
        || proto.params > 3
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || proto.upvalues.is_empty()
    {
        return false;
    }

    let mut pc = 0usize;
    let mut has_load_upvalue = false;
    let mut has_statement_call = false;
    let mut has_return_undef = false;
    while pc < proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => return false,
        };
        match op {
            Op::LoadUpvalue => has_load_upvalue = true,
            Op::Call => {
                let argc = proto.bytecode.get(pc).copied().unwrap_or(0);
                let next_pc = operand_end;
                if argc == 2
                    && matches!(
                        proto.bytecode.get(next_pc).and_then(|b| op_from_byte(*b)),
                        Some(Op::Pop)
                    )
                {
                    has_statement_call = true;
                }
            }
            Op::ReturnUndef => has_return_undef = true,
            Op::Return => return false,
            _ => {}
        }
        pc = operand_end;
        if matches!(op, Op::Pop) && op_pc == 0 {
            return false;
        }
    }
    has_load_upvalue && has_statement_call && has_return_undef
}

pub(super) fn lejit_typescript_scanner_scan_zero_arg_entry_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    let execute_enabled = std::env::var("CRUFT_LEJIT_TYPESCRIPT_SCANNER_SCAN_ENTRY_EXECUTE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if !execute_enabled {
        return false;
    }
    proto.display_name == "scan"
        && proto.params == 0
        && proto.rest_param_slot.is_none()
        && proto.arguments_slot.is_none()
        && proto.bytecode.len() == 6035
        && proto.upvalues.iter().any(|upvalue| upvalue.name == "pos")
        && proto.upvalues.iter().any(|upvalue| upvalue.name == "text")
        && proto
            .upvalues
            .iter()
            .any(|upvalue| upvalue.name == "peekUnicodeEscape")
}

pub(super) fn lejit_typescript_scanner_parser_entry_family_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if std::env::var("CRUFT_LEJIT_TYPESCRIPT_SCANNER_PARSER_ENTRY_EXECUTE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return false;
    }
    matches!(
        (
            proto.display_name.as_str(),
            proto.params,
            proto.bytecode.len()
        ),
        ("getTokenText", 0, 17)
            | ("getIdentifierToken", 0, 128)
            | ("scanJSDocToken", 0, 708)
            | ("isWhiteSpaceSingleLine", 1, 191)
            | ("isIdentifierStart", 2, 118)
            | ("isIdentifierPart", 2, 148)
    ) && proto.rest_param_slot.is_none()
        && proto.arguments_slot.is_none()
        && !proto.is_class_constructor
        && !proto.is_async
        && !proto.is_generator
}

pub(super) fn lejit_entry0_ignored_actuals_compatible(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args_len: usize,
) -> bool {
    proto.params == 0
        && args_len > 0
        && proto.rest_param_slot.is_none()
        && proto.arguments_slot.is_none()
        && lejit_entry0_ignored_actuals_enabled()
}

pub(super) fn lejit_entry_arity_compatible(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args_len: usize,
    entry0_enabled: bool,
) -> bool {
    let ignored_actuals_entry0 = lejit_entry0_ignored_actuals_compatible(proto, args_len);
    if !ignored_actuals_entry0 && !lejit_entry_params_eligible_for_proto(proto, entry0_enabled) {
        return false;
    }
    let params = proto.params as usize;
    if args_len < params {
        return lejit_entry_this_initializer_with_defaults_candidate(proto)
            || lejit_constructor_result_index_store_optional_arg_candidate(proto, args_len);
    }
    args_len == params || (proto.rest_param_slot.is_none() && proto.arguments_slot.is_none())
}

pub(super) fn lejit_entry_args_compatible(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args: &[Value],
    entry0_enabled: bool,
) -> bool {
    let object_first_probe_candidate = lejit_object_first_transaction_entry_probe_enabled()
        && matches!(args.get(0), Some(Value::Object(_)))
        && matches!(args.get(1), Some(Value::Number(value)) if value.is_finite());
    let object_first_request = object_first_probe_candidate
        .then(|| rusty_js_jit::translator::ordinary_array_object_field_transaction_request(proto))
        .flatten();
    if object_first_probe_candidate
        && std::env::var_os("CRUFT_LEJIT_OBJECT_FIRST_TRANSACTION_TRACE").is_some()
    {
        let diagnostic = object_first_request.is_none().then(|| {
            rusty_js_jit::translator::ordinary_array_object_field_transaction_request_diagnostic(
                proto,
            )
        });
        eprintln!(
            "[lejit-object-first-transaction-admission] params={} bytecode_len={} request={} action={} diagnostic={}",
            proto.params,
            proto.bytecode.len(),
            object_first_request.is_some(),
            if object_first_request.is_some() { "admit-probe" } else { "refuse-static-request" },
            diagnostic.as_deref().unwrap_or("request=established"),
        );
    }
    if object_first_request.is_some() {

        return true;
    }
    if lejit_typescript_scanner_parser_entry_family_candidate(proto) {
        return false;
    }
    if proto_reads_dynamic_this(proto) && !lejit_entry_payload_this_candidate(proto) {

        return false;
    }
    if proto_is_self_recursive(proto) {

        return false;
    }
    if proto_writes_captured_state(proto) {

        return false;
    }
    lejit_entry_arity_compatible(proto, args.len(), entry0_enabled)
        && args
            .iter()
            .take(proto.params as usize)
            .enumerate()
            .all(|(index, arg)| {
                jit_compatible_arg(arg)
                    || lejit_predicate_leaf_result_abi_arg(proto, index, arg)
                    || lejit_assertion_leaf_undefined_or_throw_arg(proto, index, arg)
                    || lejit_object_field_numeric_rmw_f64_arg(proto, index, arg)
                    || lejit_constructor_result_index_store_arg(proto, index, arg)
                    || lejit_arity4_object_factory_arg(proto, index, arg)
                    || lejit_forof_object_checksum_arg(proto, index, arg)
                    || lejit_parser_state_this_payload_object_arg(proto, arg)
                    || lejit_entry_this_constructor_field_store_arg(proto, arg)
                    || lejit_entry_this_initializer_with_defaults_arg(proto, arg)
                    || lejit_ordinary_packed_read_entry_arg(proto, index, arg)
            })
}

fn lejit_ordinary_packed_read_entry_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    index: usize,
    arg: &Value,
) -> bool {
    if index != usize::from(rusty_js_jit::translator::ORDINARY_PACKED_READ_OBJECT_PARAM_SLOT)
        && !jit_compatible_arg(arg)
    {
        return false;
    }
    let Some(request) = rusty_js_jit::translator::ordinary_packed_read_entry_request(proto) else {
        return false;
    };
    if index == usize::from(request.object_param_slot) {
        matches!(arg, Value::Object(_))
    } else {
        jit_compatible_arg(arg)
    }
}

pub(super) fn lejit_entry_args_incompatible_profile_reason(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args: &[Value],
    entry0_enabled: bool,
) -> (u8, &'static str) {
    if lejit_typescript_scanner_parser_entry_family_candidate(proto) {
        return (89, "args-domain-typescript-scanner-parser-family");
    }
    if proto_is_self_recursive(proto) {
        return (90, "args-domain-self-recursive");
    }
    if proto_writes_captured_state(proto) {
        return (91, "args-domain-captured-state-write");
    }
    if !lejit_entry_arity_compatible(proto, args.len(), entry0_enabled) {
        return (92, "args-domain-arity-not-compatible");
    }
    for (index, arg) in args.iter().take(proto.params as usize).enumerate() {
        if jit_compatible_arg(arg)
            || lejit_predicate_leaf_result_abi_arg(proto, index, arg)
            || lejit_assertion_leaf_undefined_or_throw_arg(proto, index, arg)
            || lejit_object_field_numeric_rmw_f64_arg(proto, index, arg)
            || lejit_constructor_result_index_store_arg(proto, index, arg)
            || lejit_arity4_object_factory_arg(proto, index, arg)
            || lejit_forof_object_checksum_arg(proto, index, arg)
            || lejit_parser_state_this_payload_object_arg(proto, arg)
            || lejit_entry_this_constructor_field_store_arg(proto, arg)
            || lejit_entry_this_initializer_with_defaults_arg(proto, arg)
            || lejit_ordinary_packed_read_entry_arg(proto, index, arg)
        {
            continue;
        }
        return match arg {
            Value::Object(_) => (93, "args-domain-object"),
            Value::String(_) => (94, "args-domain-string"),
            Value::Number(_) => (95, "args-domain-number"),
            Value::Boolean(_) => (96, "args-domain-boolean"),
            Value::Undefined => (97, "args-domain-undefined"),
            Value::Null => (98, "args-domain-null"),
            _ => (99, "args-domain-other"),
        };
    }
    (100, "args-domain-unknown")
}

pub(super) fn lejit_entry_stable_preload_args_compatible(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args: &[Value],
    entry0_enabled: bool,
) -> bool {
    if proto_is_self_recursive(proto) || proto_writes_captured_state(proto) {
        return false;
    }
    if rusty_js_jit::predicate_result_abi_candidate(proto) {
        return lejit_entry_args_compatible(proto, args, entry0_enabled);
    }
    lejit_entry_arity_compatible(proto, args.len(), entry0_enabled)
        && args
            .iter()
            .take(proto.params as usize)
            .enumerate()
            .all(|(index, arg)| {
                matches!(arg, Value::Object(_))
                    || jit_compatible_arg(arg)
                    || lejit_object_field_numeric_rmw_f64_arg(proto, index, arg)
                    || lejit_constructor_result_index_store_arg(proto, index, arg)
                    || lejit_arity4_object_factory_arg(proto, index, arg)
                    || lejit_forof_object_checksum_arg(proto, index, arg)
                    || lejit_entry_this_constructor_field_store_arg(proto, arg)
                    || lejit_entry_this_initializer_with_defaults_arg(proto, arg)
            })
}

pub(super) fn lejit_self_recursive_stable_preload_execute_probe_args_compatible(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args: &[Value],
) -> bool {
    proto_is_self_recursive(proto)
        && !proto_writes_captured_state(proto)
        && proto.params == 1
        && args.len() == 1
        && proto.has_simple_parameters
        && proto.rest_param_slot.is_none()
        && proto.arguments_slot.is_none()
        && !proto.is_class_constructor
        && !proto.is_async
        && !proto.is_generator
        && !proto_is_accessor_tearoff(proto)
        && !proto_reads_dynamic_this(proto)
        && matches!(args.first(), Some(arg) if jit_compatible_arg(arg))
}

fn lejit_constructor_result_index_store_optional_arg_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args_len: usize,
) -> bool {
    args_len == 1
        && proto.params == 2
        && proto.rest_param_slot.is_none()
        && proto.arguments_slot.is_none()
        && direct_call_arity2_cache_constructor_store_shape(proto)
}

fn lejit_constructor_result_index_store_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    index: usize,
    arg: &Value,
) -> bool {
    direct_call_arity2_cache_constructor_store_shape(proto)
        && match index {
            0 => matches!(arg, Value::String(_)),
            1 => matches!(arg, Value::Object(_) | Value::Undefined),
            _ => false,
        }
}

fn lejit_entry_this_initializer_with_defaults_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    arg: &Value,
) -> bool {
    lejit_entry_this_initializer_with_defaults_candidate(proto)
        && (matches!(arg, Value::Number(n) if n.is_finite())
            || matches!(
                arg,
                Value::Boolean(_)
                    | Value::Null
                    | Value::Object(_)
                    | Value::String(_)
                    | Value::Undefined
            ))
}

fn lejit_entry_this_constructor_field_store_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    arg: &Value,
) -> bool {
    lejit_entry_this_constructor_field_store_candidate(proto)
        && (matches!(arg, Value::Number(n) if n.is_finite())
            || matches!(arg, Value::Object(_) | Value::String(_)))
}

fn lejit_arity4_object_factory_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    index: usize,
    arg: &Value,
) -> bool {
    let candidate = lejit_arity4_object_factory_entry_candidate(proto);
    candidate
        && index < 4
        && (matches!(arg, Value::Number(n) if n.is_finite()) || matches!(arg, Value::String(_)))
}

fn lejit_arity4_object_factory_entry_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 4
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
    {
        return false;
    }

    let mut pc = 0usize;
    let mut has_new_object = false;
    let mut set_prop_count = 0usize;
    let mut has_return = false;
    let mut has_throw = false;
    let mut decode_ok = true;
    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            decode_ok = false;
            break;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => {
                decode_ok = false;
                break;
            }
        };
        match op {
            Op::NewObject | Op::NewObjectWithCapacity => has_new_object = true,
            Op::SetProp | Op::SetPropStrict => set_prop_count += 1,
            Op::Return => has_return = true,
            Op::Throw => has_throw = true,
            _ => {}
        }
        pc = operand_end;
    }

    decode_ok && has_new_object && set_prop_count >= 3 && has_return && !has_throw
}

fn lejit_forof_object_checksum_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    index: usize,
    arg: &Value,
) -> bool {
    index == 0
        && matches!(arg, Value::Object(_))
        && lejit_forof_object_checksum_entry_candidate(proto)
}

fn lejit_parser_state_this_payload_object_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    arg: &Value,
) -> bool {
    lejit_entry_parser_state_this_payload_candidate(proto)
        && matches!(
            arg,
            Value::Boolean(_) | Value::Null | Value::Object(_) | Value::Undefined
        )
}

fn lejit_forof_object_checksum_entry_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || !proto.upvalues.is_empty()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || proto_reads_dynamic_this(proto)
    {
        return false;
    }

    let mut pc = 0usize;
    let mut has_forof_fastnext = false;
    let mut has_destructuring_open = false;
    let mut has_destructuring_close = false;
    let mut has_charcode_method = false;
    let mut has_return = false;
    let mut has_disallowed_write = false;
    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => return false,
        };
        match op {
            Op::ForOfFastNext => has_forof_fastnext = true,
            Op::LoadGlobal => {
                let idx = decode_u16(&proto.bytecode, pc);
                if let Some(Constant::String(name)) = proto.constants.get(idx) {
                    match name.as_str() {
                        "__destr_iter_open" => has_destructuring_open = true,
                        "__destr_iter_close" => has_destructuring_close = true,
                        _ => {}
                    }
                }
            }
            Op::CallMethod => has_charcode_method = true,
            Op::Return => has_return = true,
            Op::SetProp | Op::SetPropStrict | Op::SetIndex | Op::SetIndexStrict => {
                has_disallowed_write = true
            }
            _ => {}
        }
        pc = operand_end;
    }

    has_forof_fastnext
        && has_destructuring_open
        && has_destructuring_close
        && has_charcode_method
        && has_return
        && !has_disallowed_write
}

fn lejit_predicate_leaf_result_abi_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    index: usize,
    arg: &Value,
) -> bool {
    index < 2
        && (matches!(
            arg,
            Value::Number(n) if n.is_finite() && n.fract() == 0.0
        ) || matches!(arg, Value::Boolean(_) | Value::String(_)))
        && rusty_js_jit::predicate_result_abi_candidate(proto)
}

fn lejit_assertion_leaf_undefined_or_throw_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    index: usize,
    arg: &Value,
) -> bool {
    index < 2
        && (matches!(
            arg,
            Value::Number(n) if n.is_finite() && n.fract() == 0.0
        ) || matches!(arg, Value::Boolean(_) | Value::String(_)))
        && rusty_js_jit::assertion_leaf_undefined_or_throw_candidate(proto)
}

fn lejit_object_field_numeric_rmw_f64_arg(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    index: usize,
    arg: &Value,
) -> bool {
    index == 1
        && matches!(arg, Value::Number(n) if n.is_finite())
        && lejit_object_field_numeric_rmw_entry_candidate(proto)
}

fn lejit_object_field_numeric_rmw_entry_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 2
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
    {
        return false;
    }

    let mut pc = 0usize;
    let mut has_index_read = false;
    let mut has_property_write = false;
    let mut has_numeric_arithmetic = false;
    let mut has_math_sqrt_read = false;
    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => return false,
        };
        match op {
            Op::GetIndex => has_index_read = true,
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Mod => has_numeric_arithmetic = true,
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                let prop_idx = decode_u16(&proto.bytecode, pc);
                if let Some(name) = proto.constants.get(prop_idx).and_then(constant_string_name) {
                    if name.as_str() == "sqrt" {
                        has_math_sqrt_read = true;
                    }
                }
            }
            Op::SetProp | Op::SetPropStrict => {
                has_property_write = true;
            }
            _ => {}
        }
        pc = operand_end;
    }

    has_index_read && has_property_write && has_numeric_arithmetic && has_math_sqrt_read
}

fn constant_string_name(constant: &Constant) -> Option<String> {
    match constant {
        Constant::String(name) => Some(name.clone()),
        Constant::WtfString(units) => String::from_utf16(units).ok(),
        _ => None,
    }
}

pub(super) fn captured_add_store_args_compatible(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args: &[Value],
    entry0_enabled: bool,
) -> bool {
    if args.is_empty() {
        proto.params == 1 && proto.rest_param_slot.is_none() && proto.arguments_slot.is_none()
    } else {
        lejit_entry_args_compatible(proto, args, entry0_enabled)
    }
}

#[cfg(test)]
mod direct_entry_contract_tests {
    use super::*;
    use rusty_js_bytecode::op::{encode_op, encode_u16, Op};

    fn run_test_on_large_stack(f: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(f)
            .expect("spawn large-stack LeJIT entry-policy test runner")
            .join()
            .expect("large-stack LeJIT entry-policy test runner must not panic");
    }

    #[test]
    fn cjs_captured_path_namespace_publishes_host_global_preload_fact() {
        run_test_on_large_stack(|| {
            let mut rt = Runtime::new();
            rt.install_intrinsics();
            rt.install_host_hook(crate::module::HostHook::ResolveBuiltinModule(Box::new(
                |rt, specifier| {
                    if specifier != "node:path" {
                        return Ok(None);
                    }
                    let path = rt.alloc_object(crate::value::Object::new_ordinary());
                    for property in [
                        "parse",
                        "join",
                        "normalize",
                        "sep",
                        "delimiter",
                        "isAbsolute",
                    ] {
                        rt.object_set(path, property.into(), Value::Undefined);
                    }
                    Ok(Some(path))
                },
            )));
            let namespace = rt
                .evaluate_cjs_module(
                    "const path = require('path'); exports.isAbsolute = function(value) { return path.isAbsolute(value); };",
                    "file:///tmp/lejit-captured-path-preload.cjs",
                )
                .expect("CJS path fixture should evaluate");
            let Value::Object(closure_id) = rt.object_get(namespace, "isAbsolute") else {
                panic!("CJS namespace should expose the captured-path closure");
            };
            let InternalKind::Closure(closure) = &rt.obj(closure_id).internal_kind else {
                panic!("CJS export should remain a closure");
            };

            let probe = entry_stable_preload_probe_for_closure(&rt, closure)
                .expect("captured path namespace should admit a preload probe");
            assert!(probe.stable_host_global_preloads.iter().any(|preload| {
                preload.object_kind == rusty_js_jit::ic_table::HostGlobalObjectKind::Path
            }));
            assert!(probe.guards.iter().any(|guard| {
                matches!(
                    guard,
                    EntryStablePreloadGuard::HostGlobal {
                        object_kind: rusty_js_jit::ic_table::HostGlobalObjectKind::Path,
                        ..
                    }
                )
            }));
        });
    }

    fn entry_test_proto(params: u16) -> rusty_js_bytecode::compiler::FunctionProto {
        rusty_js_bytecode::compiler::FunctionProto {
            bytecode: Vec::new(),
            constants: rusty_js_bytecode::ConstantsPool::new(),
            params,
            display_name: "entry-test".to_string(),
            function_length: params,
            has_simple_parameters: true,
            locals: Vec::new(),
            catch_param_names: Vec::new(),
            upvalues: Vec::new(),
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: None,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: 0,
            is_generator: false,
            line_starts: std::rc::Rc::new(Vec::new()),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            construct_tags: Vec::new(),
            source_url: String::new(),
            source_text: None,
            diagnostic_source_text: None,
            is_async: false,
            strict: false,
            is_method: false,
            arguments_forbidden: false,
            is_class_constructor: false,
        }
    }

    fn encode_op_with_zero_operands(bytecode: &mut Vec<u8>, op: Op) {
        encode_op(bytecode, op);
        bytecode.resize(bytecode.len() + op.operand_size(), 0);
    }

    #[test]
    fn captured_write_scan_survives_observed_inline_cache_rewrites() {
        for (original, rewritten) in [
            (Op::GetProp, Op::GetArrayLengthDirect),
            (Op::GetProp, Op::GetPropSkipForMethod),
            (Op::CallMethod, Op::CallMethodIcCached),
        ] {
            assert_eq!(original.operand_size(), rewritten.operand_size());
            for store in [None, Some(Op::StoreUpvalue), Some(Op::StoreUpvalueRaw)] {
                let mut proto = entry_test_proto(0);
                encode_op_with_zero_operands(&mut proto.bytecode, original);
                if let Some(op) = store {
                    encode_op_with_zero_operands(&mut proto.bytecode, op);
                }
                encode_op(&mut proto.bytecode, Op::ReturnUndef);
                let expected = store.is_some();
                assert_eq!(proto_writes_captured_state(&proto), expected);
                proto.bytecode[0] = rewritten as u8;
                assert_eq!(proto_writes_captured_state(&proto), expected);
            }
        }
    }

    #[test]
    fn captured_write_scan_matches_original_decoder() {
        fn reference(bytecode: &[u8]) -> bool {
            let mut pc = 0;
            while pc < bytecode.len() {
                let Some(op) = op_from_byte(bytecode[pc]) else {
                    break;
                };
                if matches!(op, Op::StoreUpvalue | Op::StoreUpvalueRaw) {
                    return true;
                }
                pc += 1 + op.operand_size();
            }
            false
        }

        let mut proto = entry_test_proto(0);
        for byte in 0..=u8::MAX {
            for suffix in [vec![], vec![Op::StoreUpvalue as u8, 0, 0], vec![0; 8]] {
                proto.bytecode = vec![byte];
                proto.bytecode.extend_from_slice(&suffix);
                assert_eq!(
                    proto_writes_captured_state(&proto),
                    reference(&proto.bytecode),
                    "byte={byte}"
                );
            }
        }
        let mut state = 0x4d595df4d0f33173_u64;
        for len in 0..256 {
            proto.bytecode.clear();
            for _ in 0..len {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                proto.bytecode.push((state >> 32) as u8);
            }
            assert_eq!(
                proto_writes_captured_state(&proto),
                reference(&proto.bytecode),
                "len={len}"
            );
        }
    }

    fn entry_this_initializer_with_defaults_test_proto(
    ) -> rusty_js_bytecode::compiler::FunctionProto {
        let mut proto = entry_test_proto(2);
        proto.display_name = "entry-this-initializer-with-defaults-test".to_string();
        for slot in [0u16, 1, 0, 1] {
            encode_op(&mut proto.bytecode, Op::PushThis);
            encode_op(&mut proto.bytecode, Op::LoadLocal);
            encode_u16(&mut proto.bytecode, slot);
            encode_op(&mut proto.bytecode, Op::SetPropStrict);
            encode_u16(&mut proto.bytecode, slot);
            encode_op(&mut proto.bytecode, Op::Pop);
        }
        encode_op(&mut proto.bytecode, Op::ReturnUndef);
        proto
    }

    #[test]
    fn entry_arity_rejects_ignored_extra_args_by_default() {
        let proto0 = entry_test_proto(0);
        assert!(!lejit_entry0_ignored_actuals_compatible(&proto0, 1));
        assert!(!lejit_entry_arity_compatible(&proto0, 1, false));
        assert!(lejit_entry_args_compatible(
            &proto0,
            &[Value::Undefined],
            false
        ));
        assert!(!lejit_entry_arity_compatible(&proto0, 1, true));
        assert!(lejit_entry_args_compatible(
            &proto0,
            &[Value::Undefined],
            true
        ));

        let proto1 = entry_test_proto(1);
        assert!(lejit_entry_arity_compatible(&proto1, 2, true));
        assert!(lejit_entry_args_compatible(
            &proto1,
            &[Value::Number(1.0), Value::Undefined],
            true
        ));
    }

    #[test]
    fn entry_arity_rejects_observable_or_missing_args() {
        let mut proto = entry_test_proto(0);
        proto.arguments_slot = Some(0);
        assert!(!lejit_entry0_ignored_actuals_compatible(&proto, 1));
        assert!(!lejit_entry_arity_compatible(&proto, 1, true));

        let mut proto = entry_test_proto(0);
        proto.rest_param_slot = Some(0);
        assert!(!lejit_entry0_ignored_actuals_compatible(&proto, 1));
        assert!(!lejit_entry_arity_compatible(&proto, 1, true));

        let proto = entry_test_proto(1);
        assert!(!lejit_entry_arity_compatible(&proto, 0, true));
    }

    #[test]
    fn entry0_refuses_compiler_switch_discriminator_locals() {
        let mut proto = entry_test_proto(0);
        proto
            .locals
            .push(rusty_js_bytecode::compiler::LocalDescriptor {
                name: "<switch.disc>".to_string(),
                kind: rusty_js_ast::VariableKind::Let,
                depth: 0,
                top_level_lexical: false,
                script_global_var: false,
                pure_local_no_mirror: false,
            });

        assert!(lejit_entry0_switch_discriminator_refused(&proto));
    }

    #[test]
    fn entry_this_initializer_with_defaults_accepts_trailing_missing_args() {
        let proto = entry_this_initializer_with_defaults_test_proto();
        assert!(lejit_entry_arity_compatible(&proto, 1, true));
        assert!(lejit_entry_args_compatible(
            &proto,
            &[Value::String(std::rc::Rc::new("name".to_string().into()))],
            true
        ));

        let mut observable = proto.clone();
        observable.arguments_slot = Some(0);
        assert!(!lejit_entry_arity_compatible(&observable, 1, true));

        let mut rest = proto;
        rest.rest_param_slot = Some(0);
        assert!(!lejit_entry_arity_compatible(&rest, 1, true));
    }

    #[test]
    fn captured_add_store_shell_accepts_missing_arg0_only_when_unobservable() {
        let proto = entry_test_proto(1);
        assert!(!lejit_entry_arity_compatible(&proto, 0, true));
        assert!(captured_add_store_args_compatible(&proto, &[], true));

        let mut proto = entry_test_proto(1);
        proto.arguments_slot = Some(0);
        assert!(!captured_add_store_args_compatible(&proto, &[], true));

        let mut proto = entry_test_proto(1);
        proto.rest_param_slot = Some(0);
        assert!(!captured_add_store_args_compatible(&proto, &[], true));

        let proto = entry_test_proto(2);
        assert!(!captured_add_store_args_compatible(&proto, &[], true));
    }

    #[test]
    fn entry_args_check_only_declared_parameter_domain() {
        let proto = entry_test_proto(1);
        assert!(lejit_entry_args_compatible(
            &proto,
            &[Value::Number(1.0), Value::Undefined],
            true
        ));
        assert!(!lejit_entry_args_compatible(
            &proto,
            &[Value::Undefined, Value::Number(1.0)],
            true
        ));
    }

    #[test]
    fn entry_args_profile_reports_the_first_unadmitted_value_domain() {
        let proto = entry_test_proto(2);
        let object_arg = Value::Object(rusty_js_gc::ObjectId(1));
        assert_eq!(
            lejit_entry_args_incompatible_profile_reason(
                &proto,
                &[Value::Number(1.0), object_arg],
                true,
            ),
            (93, "args-domain-object")
        );
    }

    #[test]
    fn predicate_leaf_result_abi_accepts_boolean_and_string_actuals() {
        let mut proto = entry_test_proto(2);
        proto.bytecode.clear();
        encode_op(&mut proto.bytecode, Op::PushTrue);
        encode_op(&mut proto.bytecode, Op::Return);

        assert!(rusty_js_jit::predicate_leaf_result_abi_candidate(&proto));
        assert!(lejit_entry_args_compatible(
            &proto,
            &[Value::Number(65.0), Value::Boolean(false)],
            false
        ));
        assert!(lejit_entry_args_compatible(
            &proto,
            &[
                Value::String(std::rc::Rc::new("A".to_string().into())),
                Value::Boolean(false)
            ],
            false
        ));
    }

    #[test]
    fn predicate_and_assertion_argument_domain_gates_preserve_admission() {
        let mut predicate = entry_test_proto(2);
        encode_op(&mut predicate.bytecode, Op::PushTrue);
        encode_op(&mut predicate.bytecode, Op::Return);
        let mut assertion = entry_test_proto(2);
        encode_op(&mut assertion.bytecode, Op::StrictEq);
        encode_op(&mut assertion.bytecode, Op::Throw);
        encode_op(&mut assertion.bytecode, Op::ReturnUndef);
        assert!(rusty_js_jit::predicate_result_abi_candidate(&predicate));
        assert!(rusty_js_jit::assertion_leaf_undefined_or_throw_candidate(
            &assertion
        ));
        let accepted = [
            Value::Number(0.0),
            Value::Number(-4.0),
            Value::Boolean(false),
            Value::String(std::rc::Rc::new("value".to_string().into())),
        ];
        let rejected = [
            Value::Object(rusty_js_gc::ObjectId(1)),
            Value::Number(0.5),
            Value::Number(f64::NAN),
            Value::Number(f64::INFINITY),
            Value::Undefined,
            Value::Null,
        ];
        for value in &accepted {
            assert!(lejit_predicate_leaf_result_abi_arg(&predicate, 0, value));
            assert!(lejit_assertion_leaf_undefined_or_throw_arg(
                &assertion, 1, value
            ));
            assert!(!lejit_predicate_leaf_result_abi_arg(&predicate, 2, value));
            assert!(!lejit_assertion_leaf_undefined_or_throw_arg(
                &assertion, 2, value
            ));
        }
        for value in &rejected {
            assert!(!lejit_predicate_leaf_result_abi_arg(&predicate, 0, value));
            assert!(!lejit_assertion_leaf_undefined_or_throw_arg(
                &assertion, 1, value
            ));
        }
    }

    #[test]
    fn forof_checksum_shape_accepts_only_shape_specific_object_arg() {
        let object_arg = Value::Object(rusty_js_gc::ObjectId(1));

        let generic = entry_test_proto(1);
        assert!(!lejit_entry_args_compatible(
            &generic,
            std::slice::from_ref(&object_arg),
            true
        ));

        let mut checksum = entry_test_proto(1);
        let destr_iter_open = checksum
            .constants
            .intern(rusty_js_bytecode::Constant::String(
                "__destr_iter_open".to_string(),
            ));
        let destr_iter_close = checksum
            .constants
            .intern(rusty_js_bytecode::Constant::String(
                "__destr_iter_close".to_string(),
            ));
        encode_op(&mut checksum.bytecode, Op::LoadGlobal);
        encode_u16(&mut checksum.bytecode, destr_iter_open);
        encode_op_with_zero_operands(&mut checksum.bytecode, Op::ForOfFastNext);
        encode_op_with_zero_operands(&mut checksum.bytecode, Op::CallMethod);
        encode_op(&mut checksum.bytecode, Op::LoadGlobal);
        encode_u16(&mut checksum.bytecode, destr_iter_close);
        encode_op_with_zero_operands(&mut checksum.bytecode, Op::Return);
        assert!(lejit_entry_args_compatible(
            &checksum,
            std::slice::from_ref(&object_arg),
            true
        ));

        let mut writes = checksum;
        encode_op_with_zero_operands(&mut writes.bytecode, Op::SetIndex);
        assert!(!lejit_entry_args_compatible(
            &writes,
            std::slice::from_ref(&object_arg),
            true
        ));
    }

    #[test]
    fn parser_state_this_payload_shape_accepts_object_params_only_for_shape() {
        let object_arg = Value::Object(rusty_js_gc::ObjectId(1));
        let boolean_arg = Value::Boolean(false);
        let undefined_arg = Value::Undefined;
        let generic = entry_test_proto(2);
        assert!(!lejit_entry_args_compatible(
            &generic,
            &[object_arg.clone(), object_arg.clone()],
            true
        ));

        let mut parser_state = entry_test_proto(2);
        parser_state.display_name = "parseExprOps".to_string();
        let start_idx = parser_state
            .constants
            .intern(rusty_js_bytecode::Constant::String("start".to_string()));
        encode_op(&mut parser_state.bytecode, Op::PushThis);
        encode_op(&mut parser_state.bytecode, Op::GetProp);
        encode_u16(&mut parser_state.bytecode, start_idx);
        encode_op(&mut parser_state.bytecode, Op::LoadLocal);
        encode_u16(&mut parser_state.bytecode, 0);
        encode_op(&mut parser_state.bytecode, Op::StrictEq);
        encode_op(&mut parser_state.bytecode, Op::Return);

        assert!(lejit_entry_parser_state_this_payload_candidate(
            &parser_state
        ));
        assert!(lejit_entry_args_compatible(
            &parser_state,
            &[boolean_arg, object_arg.clone()],
            true
        ));
        assert!(lejit_entry_args_compatible(
            &parser_state,
            &[Value::Boolean(true), undefined_arg],
            true
        ));

        let mut throwing_parser_state = parser_state;
        encode_op(&mut throwing_parser_state.bytecode, Op::PushThis);
        encode_op(&mut throwing_parser_state.bytecode, Op::Dup);
        encode_op(&mut throwing_parser_state.bytecode, Op::GetProp);
        encode_u16(&mut throwing_parser_state.bytecode, start_idx);
        encode_op(&mut throwing_parser_state.bytecode, Op::CallMethod);
        throwing_parser_state.bytecode.push(0);
        encode_op(&mut throwing_parser_state.bytecode, Op::Throw);
        assert!(
            lejit_entry_parser_state_this_payload_candidate_reason(&throwing_parser_state).is_ok()
        );
    }

    #[test]
    fn ordinary_read_object_entry_is_request_scoped() {
        let mut proto = entry_test_proto(2);
        encode_op(&mut proto.bytecode, Op::LoadLocal);
        encode_u16(&mut proto.bytecode, 1);
        encode_op(&mut proto.bytecode, Op::LoadLocal);
        encode_u16(&mut proto.bytecode, 0);
        encode_op(&mut proto.bytecode, Op::GetIndex);
        encode_op(&mut proto.bytecode, Op::Return);

        let object = Value::Object(rusty_js_gc::ObjectId(1));
        assert!(lejit_entry_args_compatible(
            &proto,
            &[Value::Number(0.0), object.clone()],
            false
        ));
        assert!(!lejit_entry_args_compatible(
            &proto,
            &[Value::Number(0.0), Value::Undefined],
            false
        ));
        assert!(!lejit_entry_args_compatible(
            &proto,
            &[object, Value::Number(0.0)],
            false
        ));
    }

    #[test]
    fn ordinary_read_refuses_wrong_slot_without_parsing() {
        let mut proto = entry_test_proto(2);
        encode_op(&mut proto.bytecode, Op::LoadLocal);
        let object = Value::Object(rusty_js_gc::ObjectId(1));
        assert!(!lejit_ordinary_packed_read_entry_arg(&proto, 0, &object));
    }
}

#[cfg(test)]
mod ordinary_packed_read_descriptor_tests {
    use super::*;
    use rusty_js_bytecode::constants::{Constant, ConstantsPool};

    fn named_proto(
        constants: &ConstantsPool,
        name: &str,
    ) -> Option<std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>> {
        constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == name => Some(proto.clone()),
                Constant::Function(proto) => named_proto(&proto.constants, name),
                Constant::LazyFunction(lazy) => {
                    let proto = lazy.proto_result().ok()?;
                    (proto.display_name == name)
                        .then_some(proto.clone())
                        .or_else(|| named_proto(&proto.constants, name))
                }
                _ => None,
            })
    }

    #[test]
    fn rejects_a_packed_array_after_content_mutation() {
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.array_packed_all_safe_i64 = true;
        array.dense_doubles.extend([3.0, 5.0]);
        let object_id = rt.alloc_object(array);
        let request = rusty_js_jit::translator::OrdinaryPackedReadEntryRequest {
            object_param_slot: 1,
            indexed_read_count: 1,
        };
        let args = [Value::Number(0.0), Value::Object(object_id)];
        let descriptor = entry_ordinary_packed_read_descriptor_for_request(&mut rt, request, &args)
            .expect("packed ordinary-array request should materialize a descriptor");
        assert_eq!(descriptor.object_id, object_id);
        assert_eq!(descriptor.packed_len, 2);
        assert_eq!(descriptor.packed_len_safe_i64, 2);
        assert_eq!(descriptor.packed_i64_len, 2);
        assert_ne!(descriptor.packed_i64_data, 0);
        assert!(entry_ordinary_packed_read_descriptor_valid(
            &rt, descriptor, &args
        ));

        rt.obj_mut(object_id).dense_doubles.push(7.0);
        assert!(!entry_ordinary_packed_read_descriptor_valid(
            &rt, descriptor, &args
        ));
    }

    #[test]
    fn refuses_a_request_with_an_out_of_range_formal_slot() {
        let mut rt = Runtime::new();
        let request = rusty_js_jit::translator::OrdinaryPackedReadEntryRequest {
            object_param_slot: 1,
            indexed_read_count: 1,
        };
        assert!(entry_ordinary_packed_read_descriptor_for_request(
            &mut rt,
            request,
            &[Value::Number(0.0)],
        )
        .is_none());
    }

    #[test]
    fn positive_step_request_requires_the_leased_receiver_and_safe_bound() {
        let descriptor = EntryOrdinaryPackedReadDescriptor {
            object_param_slot: 1,
            object_id: rusty_js_gc::ObjectId(7),
            object_content_epoch: 0,
            packed_data: 1,
            packed_len: 8,
            packed_len_safe_i64: 8,
            packed_i64_data: 2,
            packed_i64_len: 8,
            indexed_prototype_epoch: 0,
        };
        let request = rusty_js_jit::translator::OrdinaryPackedPositiveStepRangeRequest {
            packed_read: rusty_js_jit::translator::OrdinaryPackedReadEntryRequest {
                object_param_slot: 1,
                indexed_read_count: 2,
            },
            induction_slot: 2,
            bound_receiver_slot: 1,
            bound_read_pc: 12,
            step: 2,
        };
        assert!(ordinary_packed_positive_step_range_descriptor_admitted(
            request, descriptor
        ));
        assert_eq!(
            ordinary_packed_positive_step_range_variant_key_for_descriptor(request, descriptor),
            Some(JitEntryVariantKey::OrdinaryPackedPositiveStepRange {
                object_param_slot: 1,
                induction_slot: 2,
                bound_read_pc: 12,
                step: 2,
                packed_len_safe_i64: 8,
            })
        );
        let wrong_receiver = rusty_js_jit::translator::OrdinaryPackedPositiveStepRangeRequest {
            bound_receiver_slot: 0,
            ..request
        };
        assert!(!ordinary_packed_positive_step_range_descriptor_admitted(
            wrong_receiver,
            descriptor
        ));
        assert!(
            ordinary_packed_positive_step_range_variant_key_for_descriptor(
                wrong_receiver,
                descriptor
            )
            .is_none()
        );
    }

    #[test]
    fn descriptor_lease_revalidates_before_reusing_dense_metadata() {
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.array_packed_all_safe_i64 = true;
        array.dense_doubles.extend([3.0, 5.0]);
        let object_id = rt.alloc_object(array);
        let request = rusty_js_jit::translator::OrdinaryPackedReadEntryRequest {
            object_param_slot: 1,
            indexed_read_count: 1,
        };
        let args = [Value::Number(0.0), Value::Object(object_id)];

        let first =
            entry_ordinary_packed_read_descriptor_lease_for_request(&mut rt, 17, request, &args)
                .expect("packed ordinary array should lease");
        let same =
            entry_ordinary_packed_read_descriptor_lease_for_request(&mut rt, 17, request, &args)
                .expect("unchanged array should reuse its lease");
        assert_eq!(first, same);

        rt.obj_mut(object_id).dense_doubles.push(7.0);
        let rebuilt =
            entry_ordinary_packed_read_descriptor_lease_for_request(&mut rt, 17, request, &args)
                .expect("mutation should rebuild, not reuse, the lease");
        assert_ne!(first, rebuilt);
        assert_eq!(rebuilt.packed_len, 3);
    }

    #[test]
    fn descriptor_validation_rejects_a_packed_array_after_content_mutation() {
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.array_packed_all_safe_i64 = true;
        array.dense_doubles.extend([3.0, 5.0]);
        let object_id = rt.alloc_object(array);
        let args = [Value::Number(0.0), Value::Object(object_id)];
        let descriptor = entry_ordinary_packed_read_descriptor_for_request(
            &mut rt,
            rusty_js_jit::translator::OrdinaryPackedReadEntryRequest {
                object_param_slot: 1,
                indexed_read_count: 1,
            },
            &args,
        )
        .expect("packed ordinary-array request should materialize a descriptor");
        assert!(entry_ordinary_packed_read_descriptor_valid(
            &rt, descriptor, &args
        ));

        rt.obj_mut(object_id).dense_doubles.push(7.0);
        assert!(!entry_ordinary_packed_read_descriptor_valid(
            &rt, descriptor, &args
        ));
    }

    #[test]
    fn range_variant_installs_once_and_reuses_its_descriptor_key() {
        let source = include_str!(
            "crates/rusty-js-runtime/fixtures/cruftbench/fixtures/web-tooling/acorn_micro_astral_indexed_range_loop/main.js"
        );
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            source,
            "file:///ordinary-packed-range-variant-test.js",
        )
        .expect("Astral fixture should compile");
        let proto = named_proto(&module.constants, "inRangePairSet")
            .expect("Astral fixture should contain the range loop");
        let default_compiled = rusty_js_jit::translator::compile_ordinary_packed_read_entry(&proto)
            .expect("ordinary entry should compile");
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.array_packed_all_safe_i64 = true;
        array.dense_doubles.extend([3.0, 5.0, 7.0, 11.0]);
        let object_id = rt.alloc_object(array);
        let args = [Value::Number(0.0), Value::Object(object_id)];
        let proto_key = std::rc::Rc::as_ptr(&proto) as usize;
        rt.jit_cache.insert(
            proto_key,
            Some(super::super::lejit_osr_types::JitCacheEntry::new(
                proto.clone(),
                rusty_js_jit::translator::compile_ordinary_packed_read_entry(&proto)
                    .expect("cache default should compile"),
            )),
        );

        let first = ordinary_packed_positive_step_range_variant_lease_or_compile(
            &mut rt,
            proto_key,
            &proto,
            &default_compiled,
            &args,
        )
        .expect("leased descriptor should authorize the specialized artifact");
        let second = ordinary_packed_positive_step_range_variant_lease_or_compile(
            &mut rt,
            proto_key,
            &proto,
            &default_compiled,
            &args,
        )
        .expect("unchanged descriptor should reuse the specialized artifact");

        assert_eq!(first.deopt_sites.len(), 2);
        assert!(std::rc::Rc::ptr_eq(&first, &second));
    }
}

pub(super) fn object_bool_flag_expected_names<'a>(
    proto: &'a rusty_js_bytecode::compiler::FunctionProto,
    compiled: Option<&rusty_js_jit::CompiledFn>,
) -> Vec<&'a str> {
    let mut names = Vec::new();
    if let Some(compiled) = compiled {
        for descriptor in &compiled.ic_site_descriptors {
            let Some(rusty_js_bytecode::constants::Constant::String(name)) =
                proto.constants.get(descriptor.prop_idx)
            else {
                continue;
            };
            if rusty_js_jit::entry_this_bool_slot_lane(name).is_some()
                && !names
                    .iter()
                    .any(|existing: &&str| *existing == name.as_str())
            {
                names.push(name.as_str());
            }
        }
    }
    for idx in 0..proto.constants.len().min(u16::MAX as usize + 1) {
        if let Some(rusty_js_bytecode::constants::Constant::String(name)) =
            proto.constants.get(idx as u16)
        {
            if rusty_js_jit::entry_this_bool_slot_lane(name).is_some()
                && !names
                    .iter()
                    .any(|existing: &&str| *existing == name.as_str())
            {
                names.push(name.as_str());
            }
        }
    }
    names
}

pub(super) fn object_bool_flag_shape_domain_published(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: Option<&rusty_js_jit::CompiledFn>,
    receiver_id: rusty_js_gc::ObjectId,
) -> bool {
    let Some(receiver) = rt.heap.get(receiver_id) else {
        return false;
    };
    let names = object_bool_flag_expected_names(proto, compiled);
    if names.is_empty() {
        return true;
    }
    names.iter().all(|name| {
        receiver
            .shape_ptr_and_slot_for(name)
            .and_then(|(_shape_ptr, slot)| receiver.shape_values.get(slot as usize))
            .is_some_and(|value| matches!(value, Value::Boolean(_)))
    })
}

pub(super) fn publish_entry_this_bool_slots(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: Option<&rusty_js_jit::CompiledFn>,
    receiver_id: rusty_js_gc::ObjectId,
    published: bool,
) {
    rusty_js_jit::clear_entry_this_bool_slots();
    if !published {
        return;
    }
    let Some(receiver) = rt.heap.get(receiver_id) else {
        return;
    };
    for name in object_bool_flag_expected_names(proto, compiled) {
        let Some(lane) = rusty_js_jit::entry_this_bool_slot_lane(name) else {
            continue;
        };
        let Some((_shape_ptr, slot)) = receiver.shape_ptr_and_slot_for(name) else {
            continue;
        };
        rusty_js_jit::set_entry_this_bool_slot(lane, slot);
    }
}

pub(super) fn object_bool_flag_receiver_shape_bits(
    rt: &Runtime,
    receiver_id: rusty_js_gc::ObjectId,
) -> usize {
    let Some(receiver) = rt.heap.get(receiver_id) else {
        return 0;
    };
    unsafe {
        *(&receiver.shape as *const Option<std::rc::Rc<rusty_js_shapes::Shape>> as *const usize)
    }
}

pub(super) fn lejit_entry_socketondata_this_payload_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    lejit_entry_socketondata_this_payload_candidate_reason(proto).is_ok()
}

pub(super) fn lejit_entry_payload_this_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    lejit_entry_socketondata_this_payload_candidate(proto)
        || lejit_entry_object_bool_flag_this_payload_candidate(proto)
        || lejit_entry_location_constructor_this_payload_candidate(proto)
        || lejit_entry_object_param_this_copy_constructor_payload_candidate(proto)
        || lejit_entry_this_method_then_captured_constructor_payload_candidate(proto)
        || lejit_entry_this_codepoint_callmethod1_payload_candidate(proto)
        || lejit_entry_this_constructor_field_store_candidate(proto)
        || lejit_entry_this_initializer_with_defaults_candidate(proto)
        || lejit_entry_parser_state_this_payload_candidate(proto)
}

fn lejit_entry_this_constructor_field_store_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if !lejit_entry_this_constructor_field_store_execute_enabled()
        || proto.params == 0
        || proto.params > 4
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || !proto.upvalues.is_empty()
    {
        return false;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut store_count = 0usize;
    let mut param_store_count = 0usize;
    let mut saw_return_undef = false;
    while pc < bc.len() {
        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::PushThis | Op::PushThisRaw => {}
            _ => return false,
        }

        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::LoadLocal | Op::LoadArg => {
                if pc + 2 > bc.len() {
                    return false;
                }
                let slot = decode_u16(bc, pc);
                pc += 2;
                if slot >= proto.params {
                    return false;
                }
                param_store_count += 1;
            }
            Op::PushI32 => {
                if pc + 4 > bc.len() {
                    return false;
                }
                pc += 4;
            }
            Op::PushUndef | Op::PushNull | Op::PushTrue | Op::PushFalse => {}
            Op::PushConst => {
                if pc + 2 > bc.len() {
                    return false;
                }
                let idx = decode_u16(bc, pc);
                pc += 2;
                let allowed_const = match proto.constants.get(idx) {
                    Some(Constant::String(_)) => true,
                    Some(Constant::Number(n)) => n.is_finite(),
                    _ => false,
                };
                if !allowed_const {
                    return false;
                }
            }
            _ => return false,
        }

        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::SetProp | Op::SetPropStrict => {
                if pc + 2 > bc.len() {
                    return false;
                }
                pc += 2;
            }
            _ => return false,
        }

        if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
            return false;
        }
        store_count += 1;

        if pc < bc.len() && matches!(op_from_byte(bc[pc]), Some(Op::ReturnUndef)) {
            let Some(Op::ReturnUndef) = consume_op(bc, &mut pc) else {
                return false;
            };
            saw_return_undef = pc == bc.len();
            break;
        }
    }

    saw_return_undef
        && store_count >= proto.params as usize
        && store_count <= 16
        && param_store_count == proto.params as usize
        && store_count >= 2
}

fn lejit_entry_this_initializer_with_defaults_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if !lejit_parser_state_this_payload_execute_enabled()
        || proto.params == 0
        || proto.params > 4
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || !proto.upvalues.is_empty()
        || proto.bytecode.len() > 256
    {
        return false;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut saw_this_receiver = false;
    let mut store_count = 0usize;
    let mut saw_return_undef = false;
    while pc < bc.len() {
        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::PushThis | Op::PushThisRaw => saw_this_receiver = true,
            Op::SetProp | Op::SetPropStrict => {
                if pc + 2 > bc.len() || !saw_this_receiver {
                    return false;
                }
                pc += 2;
                store_count += 1;
                saw_this_receiver = false;
            }
            Op::ReturnUndef => {
                saw_return_undef = pc == bc.len();
                break;
            }
            Op::LoadLocal
            | Op::LoadArg
            | Op::StoreLocal
            | Op::InitLocal
            | Op::GetProp
            | Op::GetPropOnObject
            | Op::PushLiteral => {
                if pc + 2 > bc.len() {
                    return false;
                }
                pc += 2;
            }
            Op::PushI32 | Op::JumpIfFalse | Op::JumpIfTrue | Op::JumpIfTrueKeep => {
                if pc + 4 > bc.len() {
                    return false;
                }
                pc += 4;
            }
            Op::NewObject
            | Op::Dup
            | Op::Pop
            | Op::Void
            | Op::StrictEq
            | Op::Not
            | Op::PushNull => {}
            _ => return false,
        }
    }

    saw_return_undef && store_count >= proto.params as usize && store_count >= 4
}

fn lejit_entry_parser_state_this_payload_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    lejit_entry_parser_state_this_payload_shape_candidate_reason(proto, 256, 1).is_ok()
}

fn lejit_entry_parser_state_this_payload_shape_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    max_bytecode_len: usize,
    max_upvalues: usize,
) -> bool {
    lejit_entry_parser_state_this_payload_shape_candidate_reason(
        proto,
        max_bytecode_len,
        max_upvalues,
    )
    .is_ok()
}

pub(super) fn lejit_entry_parser_state_this_payload_candidate_reason(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Result<(), String> {
    lejit_entry_parser_state_this_payload_shape_candidate_reason(proto, 256, 1)
}

pub(super) fn lejit_entry_parser_state_this_payload_extended_profile_reason(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Result<(), String> {
    lejit_entry_parser_state_this_payload_shape_candidate_reason(proto, 4096, 4)
}

pub(super) fn lejit_entry_parser_state_this_payload_full_topology_label(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<&'static str> {
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut last_op: Option<Op> = None;
    let mut saw_newarray = false;
    let mut saw_newarray_initindex = false;
    let mut saw_throw_after_call = false;
    let mut saw_throw_after_tailcall = false;
    let mut saw_throw_after_new = false;

    while pc < bc.len() {
        let op_pc = pc;
        let Some(op) = consume_op(bc, &mut pc) else {
            break;
        };
        let operand_size = op.operand_size();
        if pc + operand_size > bc.len() {
            break;
        }

        match op {
            Op::NewArray => {
                saw_newarray = true;
            }
            Op::InitIndex if matches!(last_op, Some(Op::NewArray)) => {
                saw_newarray_initindex = true;
            }
            Op::Throw => match last_op {
                Some(Op::Call | Op::CallMethod | Op::CallMethodIcCached) => {
                    saw_throw_after_call = true;
                }
                Some(Op::TailCall | Op::TailCallMethod) => {
                    saw_throw_after_tailcall = true;
                }
                Some(Op::New) => {
                    saw_throw_after_new = true;
                }
                _ => {}
            },
            _ => {}
        }

        pc += operand_size;
        if pc <= op_pc {
            break;
        }
        last_op = Some(op);
    }

    if saw_newarray_initindex && saw_throw_after_call {
        Some("parser-this-payload-full-newarray-initindex-and-throw-after-call")
    } else if saw_newarray && saw_throw_after_call {
        Some("parser-this-payload-full-newarray-and-throw-after-call")
    } else if saw_newarray_initindex && saw_throw_after_tailcall {
        Some("parser-this-payload-full-newarray-initindex-and-throw-after-tailcall")
    } else if saw_newarray && saw_throw_after_tailcall {
        Some("parser-this-payload-full-newarray-and-throw-after-tailcall")
    } else if saw_newarray_initindex && saw_throw_after_new {
        Some("parser-this-payload-full-newarray-initindex-and-throw-after-new")
    } else if saw_newarray && saw_throw_after_new {
        Some("parser-this-payload-full-newarray-and-throw-after-new")
    } else if saw_newarray_initindex {
        Some("parser-this-payload-full-newarray-initindex")
    } else if saw_newarray {
        Some("parser-this-payload-full-newarray")
    } else if saw_throw_after_call {
        Some("parser-this-payload-full-throw-after-call")
    } else if saw_throw_after_tailcall {
        Some("parser-this-payload-full-throw-after-tailcall")
    } else if saw_throw_after_new {
        Some("parser-this-payload-full-throw-after-new")
    } else {
        None
    }
}

fn parser_state_this_payload_unsupported_op_reason(bc: &[u8], op: Op, op_pc: usize) -> String {
    if matches!(op, Op::Throw) {
        let prev_op = op_pc
            .checked_sub(2)
            .and_then(|pc| bc.get(pc))
            .and_then(|b| op_from_byte(*b));
        if matches!(prev_op, Some(Op::CallMethod | Op::Call)) {
            return format!("unsupported-op:ThrowAfterCall@pc{op_pc}");
        }
        if matches!(prev_op, Some(Op::TailCallMethod | Op::TailCall)) {
            return format!("unsupported-op:ThrowAfterTailCall@pc{op_pc}");
        }
        let prev_op = op_pc
            .checked_sub(1)
            .and_then(|pc| bc.get(pc))
            .and_then(|b| op_from_byte(*b));
        if matches!(prev_op, Some(Op::New)) {
            return format!("unsupported-op:ThrowAfterNew@pc{op_pc}");
        }
        return format!("unsupported-op:ThrowOther@pc{op_pc}");
    }
    format!("unsupported-op:{op:?}@pc{op_pc}")
}

fn lejit_entry_parser_state_this_payload_shape_candidate_reason(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    max_bytecode_len: usize,
    max_upvalues: usize,
) -> Result<(), String> {
    if !lejit_parser_state_this_payload_execute_enabled() {
        return Err("execute-disabled".to_string());
    }
    if proto.params > 2 {
        return Err("params-gt-2".to_string());
    }
    if proto.rest_param_slot.is_some() {
        return Err("rest-param".to_string());
    }
    if proto.arguments_slot.is_some() {
        return Err("arguments-slot".to_string());
    }
    if proto.is_class_constructor {
        return Err("class-constructor".to_string());
    }
    if proto.is_async {
        return Err("async".to_string());
    }
    if proto.is_generator {
        return Err("generator".to_string());
    }
    if proto.upvalues.len() > max_upvalues {
        return Err("too-many-upvalues".to_string());
    }
    if proto.bytecode.len() > max_bytecode_len {
        return Err("bytecode-too-long".to_string());
    }

    let bc = proto.bytecode.as_slice();
    if let Some(label) = lejit_entry_parser_state_this_payload_full_topology_label(proto) {
        if label.contains("throw-after-tailcall") || label.contains("throw-after-new") {
            return Err("throw-deopt-resume-unproven".to_string());
        }
    }

    let mut pc = 0usize;
    let mut saw_this = false;
    let mut saw_this_property = false;
    let mut saw_return = false;

    while pc < bc.len() {
        let Some(op) = consume_op(bc, &mut pc) else {
            return Err("decode-op".to_string());
        };
        let op_pc = pc.saturating_sub(1);
        match op {
            Op::PushThis | Op::PushThisRaw => {
                saw_this = true;
            }
            Op::GetProp
            | Op::GetPropOnObject
            | Op::GetPropSkipForMethod
            | Op::SetProp
            | Op::SetPropStrict => {
                if pc + 2 > bc.len() {
                    return Err("truncated-property-operand".to_string());
                }
                pc += 2;
                if saw_this {
                    saw_this_property = true;
                }
            }
            Op::LoadLocal
            | Op::LoadArg
            | Op::LoadUpvalue
            | Op::StoreUpvalue
            | Op::StoreLocal
            | Op::InitLocal
            | Op::PushLiteral => {
                if pc + 2 > bc.len() {
                    return Err("truncated-u16-operand".to_string());
                }
                pc += 2;
            }
            Op::PushI32 => {
                if pc + 4 > bc.len() {
                    return Err("truncated-i32-operand".to_string());
                }
                pc += 4;
            }
            Op::CallMethod | Op::TailCallMethod => {
                if pc + 1 > bc.len() {
                    return Err("truncated-callmethod-operand".to_string());
                }
                pc += 1;
            }
            Op::CallMethodIcCached => {
                if pc + 1 > bc.len() {
                    return Err("truncated-callmethod-ic-operand".to_string());
                }
                pc += 1;
            }
            Op::Call | Op::TailCall => {
                if pc + 1 > bc.len() {
                    return Err("truncated-call-operand".to_string());
                }
                pc += 1;
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => {
                if pc + 4 > bc.len() {
                    return Err("truncated-jump-operand".to_string());
                }
                pc += 4;
            }
            Op::Return | Op::ReturnUndef => {
                saw_return = true;
            }
            Op::Throw => {}
            Op::Dup
            | Op::Pop
            | Op::Not
            | Op::Add
            | Op::Sub
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::Lt
            | Op::Le
            | Op::Gt
            | Op::Ge
            | Op::ToNumeric
            | Op::Neg
            | Op::Inc
            | Op::Dec
            | Op::PushNull
            | Op::PushUndef
            | Op::PushTrue
            | Op::PushFalse
            | Op::Void => {}
            _ => {
                return Err(parser_state_this_payload_unsupported_op_reason(
                    bc, op, op_pc,
                ))
            }
        }
    }

    if !saw_this {
        return Err("missing-this".to_string());
    }
    if !saw_this_property {
        return Err("missing-this-property".to_string());
    }
    if !saw_return {
        return Err("missing-return".to_string());
    }
    Ok(())
}

fn lejit_entry_parser_state_loop_body_low_count_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if !lejit_parser_state_this_payload_execute_enabled()
        || proto.params == 0
        || proto.params > 2
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_class_constructor
        || proto.is_async
        || proto.is_generator
        || !proto.upvalues.is_empty()
        || proto.bytecode.len() < 32
        || proto.bytecode.len() > 192
    {
        return false;
    }

    let mut pc = 0usize;
    let mut saw_this = false;
    let mut saw_this_property = false;
    let mut saw_return = false;
    let mut callmethod_count = 0usize;
    let mut direct_call_count = 0usize;
    let mut property_read_count = 0usize;
    let mut property_write_count = 0usize;
    let mut branch_count = 0usize;
    let mut local_count = 0usize;

    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => return false,
        };
        match op {
            Op::PushThis | Op::PushThisRaw => {
                saw_this = true;
            }
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod | Op::GetIndex => {
                property_read_count += 1;
                if saw_this {
                    saw_this_property = true;
                }
            }
            Op::SetProp | Op::SetPropStrict | Op::SetIndex | Op::SetIndexStrict => {
                property_write_count += 1;
                if saw_this {
                    saw_this_property = true;
                }
            }
            Op::CallMethod | Op::TailCallMethod | Op::CallMethodIcCached => {
                callmethod_count += 1;
            }
            Op::Call | Op::TailCall => {
                direct_call_count += 1;
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => {
                branch_count += 1;
            }
            Op::LoadLocal | Op::StoreLocal | Op::InitLocal | Op::LoadArg => {
                local_count += 1;
            }
            Op::LoadUpvalue | Op::StoreUpvalue | Op::StoreUpvalueRaw => {
                return false;
            }
            Op::Return | Op::ReturnUndef => {
                saw_return = true;
            }
            _ => {}
        }
        pc = operand_end;
    }

    saw_this
        && saw_this_property
        && saw_return
        && callmethod_count >= 1
        && direct_call_count == 0
        && property_read_count >= 3
        && property_write_count == 0
        && branch_count >= 2
        && local_count >= proto.params as usize
}

pub(super) fn lejit_entry_this_codepoint_callmethod1_payload_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 0
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || !proto.upvalues.is_empty()
        || proto.bytecode.len() != 94
    {
        return false;
    }

    let bc = proto.bytecode.as_slice();
    fn expect(bytecode: &[u8], pc: &mut usize, want: fn(Op) -> bool, operand_bytes: usize) -> bool {
        let Some(op) = consume_op(bytecode, pc) else {
            return false;
        };
        if !want(op) || *pc + operand_bytes > bytecode.len() {
            return false;
        }
        *pc += operand_bytes;
        true
    }
    fn expect_push_i32(bytecode: &[u8], pc: &mut usize, value: i32) -> bool {
        let Some(op) = consume_op(bytecode, pc) else {
            return false;
        };
        if !matches!(op, Op::PushI32)
            || *pc + 4 > bytecode.len()
            || decode_i32(bytecode, *pc) != value
        {
            return false;
        }
        *pc += 4;
        true
    }

    let mut pc = 0usize;
    expect(
        bc,
        &mut pc,
        |op| matches!(op, Op::PushThis | Op::PushThisRaw),
        0,
    ) && expect(
        bc,
        &mut pc,
        |op| matches!(op, Op::GetProp | Op::GetPropOnObject),
        2,
    ) && expect(bc, &mut pc, |op| matches!(op, Op::Dup), 0)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::GetProp | Op::GetPropOnObject),
            2,
        )
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::PushThis | Op::PushThisRaw),
            0,
        )
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::GetProp | Op::GetPropOnObject),
            2,
        )
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::CallMethod | Op::TailCallMethod),
            1,
        )
        && expect(bc, &mut pc, |op| matches!(op, Op::InitLocal), 2)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::LoadLocal | Op::LoadArg),
            2,
        )
        && expect_push_i32(bc, &mut pc, 55295)
        && expect(bc, &mut pc, |op| matches!(op, Op::Le), 0)
        && expect(bc, &mut pc, |op| matches!(op, Op::JumpIfTrueKeep), 4)
        && expect(bc, &mut pc, |op| matches!(op, Op::Pop), 0)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::LoadLocal | Op::LoadArg),
            2,
        )
        && expect_push_i32(bc, &mut pc, 57344)
        && expect(bc, &mut pc, |op| matches!(op, Op::Ge), 0)
        && expect(bc, &mut pc, |op| matches!(op, Op::JumpIfFalse), 4)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::LoadLocal | Op::LoadArg),
            2,
        )
        && expect(bc, &mut pc, |op| matches!(op, Op::Return), 0)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::PushThis | Op::PushThisRaw),
            0,
        )
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::GetProp | Op::GetPropOnObject),
            2,
        )
        && expect(bc, &mut pc, |op| matches!(op, Op::Dup), 0)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::GetProp | Op::GetPropOnObject),
            2,
        )
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::PushThis | Op::PushThisRaw),
            0,
        )
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::GetProp | Op::GetPropOnObject),
            2,
        )
        && expect_push_i32(bc, &mut pc, 1)
        && expect(bc, &mut pc, |op| matches!(op, Op::Add), 0)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::CallMethod | Op::TailCallMethod),
            1,
        )
        && expect(bc, &mut pc, |op| matches!(op, Op::InitLocal), 2)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::LoadLocal | Op::LoadArg),
            2,
        )
        && expect_push_i32(bc, &mut pc, 10)
        && expect(bc, &mut pc, |op| matches!(op, Op::Shl), 0)
        && expect(
            bc,
            &mut pc,
            |op| matches!(op, Op::LoadLocal | Op::LoadArg),
            2,
        )
        && expect(bc, &mut pc, |op| matches!(op, Op::Add), 0)
        && expect_push_i32(bc, &mut pc, 56613888)
        && expect(bc, &mut pc, |op| matches!(op, Op::Sub), 0)
        && expect(bc, &mut pc, |op| matches!(op, Op::Return), 0)
        && expect(bc, &mut pc, |op| matches!(op, Op::ReturnUndef), 0)
        && pc == bc.len()
}

fn lejit_entry_this_method_then_captured_constructor_payload_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 0
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.upvalues.len() != 1
        || proto.bytecode.len() > 32
    {
        return false;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;

    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::PushThis | Op::PushThisRaw)
    ) {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return false;
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::GetProp | Op::GetPropOnObject)
    ) {
        return false;
    }
    pc += 2;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::CallMethod | Op::TailCallMethod)
    ) {
        return false;
    }
    if bc.get(pc).copied() != Some(0) {
        return false;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return false;
    }
    if decode_u16(bc, pc) != 0 {
        return false;
    }
    pc += 2;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::PushThis | Op::PushThisRaw)
    ) {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::New)) {
        return false;
    }
    if bc.get(pc).copied() != Some(1) {
        return false;
    }
    pc += 1;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Return)) {
        return false;
    }
    if pc == bc.len() {
        return true;
    }
    matches!(consume_op(bc, &mut pc), Some(Op::ReturnUndef)) && pc == bc.len()
}

fn lejit_entry_object_param_this_copy_constructor_payload_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 192
    {
        return false;
    }

    if lejit_entry_single_object_param_this_write_only_constructor(proto) {
        return true;
    }
    if proto.locals.len() == 2 && proto.upvalues.len() == 1 && proto.bytecode.len() == 128 {
        return true;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    let mut direct_writes = 0usize;
    let mut nested_writes = 0usize;
    let mut array_pair_writes = 0usize;

    while pc < bc.len() {
        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::PushThis | Op::PushThisRaw => {
                let Some(next) = consume_op(bc, &mut pc) else {
                    return false;
                };
                match next {
                    Op::LoadLocal | Op::LoadArg => {
                        if decode_u16(bc, pc) != 0 {
                            return false;
                        }
                        pc += 2;
                        if !matches!(
                            consume_op(bc, &mut pc),
                            Some(Op::GetProp | Op::GetPropOnObject)
                        ) {
                            return false;
                        }
                        pc += 2;
                        if !matches!(
                            consume_op(bc, &mut pc),
                            Some(Op::SetProp | Op::SetPropStrict)
                        ) {
                            return false;
                        }
                        pc += 2;
                        if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
                            return false;
                        }
                        direct_writes += 1;
                    }
                    Op::LoadUpvalue => {
                        pc += 2;
                        for _ in 0..3 {
                            if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg))
                            {
                                return false;
                            }
                            if decode_u16(bc, pc) != 0 {
                                return false;
                            }
                            pc += 2;
                            if pc < bc.len() {
                                if let Some(Op::GetProp | Op::GetPropOnObject) =
                                    op_from_byte(bc[pc])
                                {
                                    pc += 1;
                                    pc += 2;
                                }
                            }
                        }
                        if !matches!(consume_op(bc, &mut pc), Some(Op::New)) {
                            return false;
                        }
                        pc += 2;
                        if !matches!(
                            consume_op(bc, &mut pc),
                            Some(Op::SetProp | Op::SetPropStrict)
                        ) {
                            return false;
                        }
                        pc += 2;
                        if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
                            return false;
                        }
                        nested_writes += 1;
                    }
                    Op::LoadLocal | Op::LoadArg => {
                        if decode_u16(bc, pc) != 0 {
                            return false;
                        }
                        pc += 2;
                        if !matches!(
                            consume_op(bc, &mut pc),
                            Some(Op::GetProp | Op::GetPropOnObject)
                        ) {
                            return false;
                        }
                        pc += 2;
                        if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
                            return false;
                        }
                        if decode_u16(bc, pc) != 0 {
                            return false;
                        }
                        pc += 2;
                        if !matches!(
                            consume_op(bc, &mut pc),
                            Some(Op::GetProp | Op::GetPropOnObject)
                        ) {
                            return false;
                        }
                        pc += 2;
                        let Some(
                            array_op @ (Op::NewArray | Op::NewObject | Op::NewObjectWithCapacity),
                        ) = consume_op(bc, &mut pc)
                        else {
                            return false;
                        };
                        pc += array_op.operand_size();
                        if !matches!(
                            consume_op(bc, &mut pc),
                            Some(Op::SetProp | Op::SetPropStrict)
                        ) {
                            return false;
                        }
                        pc += 2;
                        if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
                            return false;
                        }
                        array_pair_writes += 1;
                    }
                    _ => return false,
                }
            }
            Op::LoadLocal | Op::LoadArg => {
                if decode_u16(bc, pc) != 0 {
                    return false;
                }
                pc += 2;
                for _ in 0..3 {
                    if !matches!(
                        consume_op(bc, &mut pc),
                        Some(Op::GetProp | Op::GetPropOnObject)
                    ) {
                        return false;
                    }
                    pc += 2;
                }
                if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
                    return false;
                }
                pc += 4;
            }
            Op::ReturnUndef => {
                return pc == bc.len()
                    && direct_writes >= 2
                    && nested_writes <= 1
                    && array_pair_writes <= 1;
            }
            _ => return false,
        }
    }

    false
}

fn lejit_entry_single_object_param_this_write_only_constructor(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    let mut pc = 0usize;
    let mut this_writes = 0usize;
    let mut param_reads = 0usize;
    let mut materializations = 0usize;
    let bc = proto.bytecode.as_slice();

    while pc < bc.len() {
        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::PushThis | Op::PushThisRaw | Op::Pop | Op::Dup | Op::Not | Op::ReturnUndef => {}
            Op::LoadLocal | Op::LoadArg => {
                if decode_u16(bc, pc) != 0 {
                    return false;
                }
                pc += 2;
                param_reads += 1;
            }
            Op::GetProp | Op::GetPropOnObject => {
                pc += 2;
            }
            Op::SetProp | Op::SetPropStrict => {
                pc += 2;
                this_writes += 1;
            }
            Op::JumpIfFalse
            | Op::JumpIfTrue
            | Op::Jump
            | Op::JumpIfFalseKeep
            | Op::JumpIfTrueKeep => {
                pc += 4;
            }
            Op::LoadUpvalue => {
                pc += 2;
            }
            Op::New | Op::NewArray | Op::NewObject | Op::NewObjectWithCapacity => {
                pc += op.operand_size();
                materializations += 1;
            }
            _ => return false,
        }
    }

    this_writes >= 4 && param_reads >= this_writes && materializations <= 2
}

fn lejit_entry_location_constructor_this_payload_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 3
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 80
    {
        return false;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;

    for expected_slot in [1u16, 2u16] {
        if !matches!(
            consume_op(bc, &mut pc),
            Some(Op::PushThis | Op::PushThisRaw)
        ) {
            return false;
        }
        if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
            return false;
        }
        if decode_u16(bc, pc) != expected_slot {
            return false;
        }
        pc += 2;
        if !matches!(
            consume_op(bc, &mut pc),
            Some(Op::SetProp | Op::SetPropStrict)
        ) {
            return false;
        }
        pc += 2;
        if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
            return false;
        }
    }

    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return false;
    }
    if decode_u16(bc, pc) != 0 {
        return false;
    }
    pc += 2;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::GetProp | Op::GetPropOnObject)
    ) {
        return false;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushNull)) {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StrictNe)) {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return false;
    }
    pc += 4;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::PushThis | Op::PushThisRaw)
    ) {
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return false;
    }
    if decode_u16(bc, pc) != 0 {
        return false;
    }
    pc += 2;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::GetProp | Op::GetPropOnObject)
    ) {
        return false;
    }
    pc += 2;
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::SetProp | Op::SetPropStrict)
    ) {
        return false;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return false;
    }
    matches!(consume_op(bc, &mut pc), Some(Op::ReturnUndef)) && pc == bc.len()
}

fn lejit_entry_dynamic_this_string_charcode_probe_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 0
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 640
    {
        return false;
    }

    let mut saw_charcode = false;
    let mut saw_input = false;
    let mut saw_pos = false;
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::GetProp | Op::GetPropOnObject | Op::SetProp | Op::SetPropStrict => {
                let idx = decode_u16(bc, pc);
                match proto.constants.get(idx) {
                    Some(Constant::String(value)) if value == "charCodeAt" => saw_charcode = true,
                    Some(Constant::String(value)) if value == "input" => saw_input = true,
                    Some(Constant::String(value)) if value == "pos" => saw_pos = true,
                    _ => {}
                }
            }
            _ => {}
        }
        pc += op.operand_size();
    }
    saw_charcode && saw_input && saw_pos
}

fn lejit_entry_object_bool_flag_this_payload_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.bytecode.len() > 256
    {
        return false;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = consume_op(bc, &mut pc) else {
            return false;
        };
        match op {
            Op::PushThis | Op::PushThisRaw => {
                let Some(next) = consume_op(bc, &mut pc) else {
                    return false;
                };
                match next {
                    Op::GetProp | Op::GetPropOnObject => {
                        let idx = decode_u16(bc, pc);
                        pc += 2;
                        if matches!(
                            proto.constants.get(idx),
                            Some(rusty_js_bytecode::Constant::String(s)) if s == "_errored"
                        ) {
                            return true;
                        }
                    }
                    Op::PushTrue | Op::PushFalse => {
                        if !matches!(
                            consume_op(bc, &mut pc),
                            Some(Op::SetProp | Op::SetPropStrict)
                        ) {
                            return false;
                        }
                        pc += 2;
                        if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
                            return false;
                        }
                    }
                    Op::Dup => {
                        return false;
                    }
                    _ => return false,
                }
            }
            _ => {
                pc += op.operand_size();
            }
        }
    }
    false
}

pub(super) fn lejit_entry_socketondata_this_payload_candidate_reason(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Result<(), &'static str> {
    if proto.display_name != "socketOnData"
        || proto.params != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
    {
        return Err("header");
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushThis)) {
        return Err("missing-initial-pushthis");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) {
        return Err("missing-kwebsocket-loadupvalue");
    }
    let upvalue_idx = decode_u16(bc, pc) as usize;
    pc += 2;
    if proto.upvalues.get(upvalue_idx).map(|u| u.name.as_str()) != Some("kWebSocket") {
        return Err("upvalue-not-kwebsocket");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::GetIndex)) {
        return Err("missing-symbol-getindex");
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::GetProp | Op::GetPropOnObject)
    ) {
        return Err("missing-receiver-getprop");
    }
    let receiver_idx = decode_u16(bc, pc);
    pc += 2;
    if !matches!(
        proto.constants.get(receiver_idx),
        Some(rusty_js_bytecode::Constant::String(s)) if s == "_receiver"
    ) {
        return Err("prop-not-receiver");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return Err("missing-write-receiver-dup");
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::GetProp | Op::GetPropOnObject)
    ) {
        return Err("missing-write-getprop");
    }
    let write_idx = decode_u16(bc, pc);
    pc += 2;
    if !matches!(
        proto.constants.get(write_idx),
        Some(rusty_js_bytecode::Constant::String(s)) if s == "write"
    ) {
        return Err("prop-not-write");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadLocal | Op::LoadArg)) {
        return Err("missing-chunk-load");
    }
    let arg_slot = decode_u16(bc, pc);
    pc += 2;
    if arg_slot != 0 {
        return Err("chunk-slot-not-zero");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::CallMethod)) {
        return Err("missing-write-callmethod");
    }
    let Some(argc) = bc.get(pc).copied() else {
        return Err("truncated-write-argc");
    };
    pc += 1;
    if argc != 1 {
        return Err("write-argc-not-one");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Not)) {
        return Err("missing-write-negation");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return Err("missing-pause-branch");
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushThis)) {
        return Err("missing-pause-pushthis");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return Err("missing-pause-dup");
    }
    if !matches!(
        consume_op(bc, &mut pc),
        Some(Op::GetProp | Op::GetPropOnObject)
    ) {
        return Err("missing-pause-getprop");
    }
    let pause_idx = decode_u16(bc, pc);
    pc += 2;
    if !matches!(
        proto.constants.get(pause_idx),
        Some(rusty_js_bytecode::Constant::String(s)) if s == "pause"
    ) {
        return Err("prop-not-pause");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::CallMethod)) {
        return Err("missing-pause-callmethod");
    }
    let Some(argc) = bc.get(pc).copied() else {
        return Err("truncated-pause-argc");
    };
    pc += 1;
    if argc != 0 {
        return Err("pause-argc-not-zero");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return Err("missing-pause-pop");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::ReturnUndef)) {
        return Err("missing-return-undef");
    }
    if pc != bc.len() {
        return Err("trailing-bytecode");
    }
    Ok(())
}

pub(super) fn lejit_compile_entry_plain_function(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Result<rusty_js_jit::CompiledFn, String> {
    record_lejit_shared_entry_execution_census("compile-attempt");
    if lejit_object_first_transaction_entry_probe_enabled()
        && rusty_js_jit::translator::ordinary_array_object_field_transaction_request(proto)
            .is_some()
    {
        let result =
            rusty_js_jit::translator::compile_ordinary_array_object_field_transaction_entry(proto);
        record_lejit_shared_entry_execution_census(if result.is_ok() {
            "compile-success"
        } else {
            "compile-refused"
        });
        return result;
    }
    if proto_is_wide_string_literal_classifier(proto) {
        if lejit_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=wide-string-literal-classifier bytecode_len={} next=P-LEJIT-V8-WEBTOOLING-UGLIFY-WIDE-STRING-CLASSIFIER-ENTRY-LOWERING-2026-10-12",
                proto.display_name,
                proto.params,
                proto.bytecode.len(),
            );
        }
        let result = Err("wide string literal classifier entry lowering not derived".to_string());
        record_lejit_shared_entry_execution_census("compile-refused");
        result
    } else if lejit_entry_payload_this_candidate(proto) {
        let result =
            rusty_js_jit::compile_function_entry_typed_array_byte_mask_this_payload_policy(proto);
        record_lejit_shared_entry_execution_census(if result.is_ok() {
            "compile-success"
        } else {
            "compile-refused"
        });
        result
    } else if rusty_js_jit::predicate_result_abi_candidate(proto) {
        let result = rusty_js_jit::compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
            proto,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        );
        record_lejit_shared_entry_execution_census(if result.is_ok() {
            "compile-success"
        } else {
            "compile-refused"
        });
        result
    } else {
        let result = rusty_js_jit::compile_function(proto);
        record_lejit_shared_entry_execution_census(if result.is_ok() {
            "compile-success"
        } else {
            "compile-refused"
        });
        result
    }
}

pub(super) fn lejit_compile_entry_plain_function_for_args(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    args: &[Value],
) -> Result<rusty_js_jit::CompiledFn, String> {
    if lejit_object_first_transaction_entry_probe_enabled()
        && rusty_js_jit::translator::ordinary_array_object_field_transaction_request(proto)
            .is_some()
    {
        return rusty_js_jit::translator::compile_ordinary_array_object_field_transaction_entry(
            proto,
        );
    }
    if proto_is_wide_string_literal_classifier(proto) {
        if lejit_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=wide-string-literal-classifier-for-args bytecode_len={} next=P-LEJIT-V8-WEBTOOLING-UGLIFY-WIDE-STRING-CLASSIFIER-ENTRY-LOWERING-2026-10-12",
                proto.display_name,
                proto.params,
                proto.bytecode.len(),
            );
        }
        return Err("wide string literal classifier entry lowering not derived".to_string());
    }
    if rusty_js_jit::translator::ordinary_packed_read_entry_request(proto).is_some() {
        return rusty_js_jit::translator::compile_ordinary_packed_read_entry(proto);
    }
    if lejit_arity4_object_factory_entry_candidate(proto)
        || lejit_entry_this_constructor_field_store_candidate(proto)
        || lejit_entry_this_initializer_with_defaults_candidate(proto)
        || rusty_js_jit::predicate_result_abi_candidate(proto)
        || rusty_js_jit::assertion_leaf_undefined_or_throw_candidate(proto)
    {
        let string_slots = args
            .iter()
            .take(proto.params as usize)
            .enumerate()
            .filter_map(|(index, arg)| matches!(arg, Value::String(_)).then_some(index as u16))
            .collect::<Vec<_>>();
        if !string_slots.is_empty() {
            rusty_js_jit::set_string_slot_hint(&string_slots);
            let result = if lejit_entry_payload_this_candidate(proto) {
                rusty_js_jit::compile_function_entry_this_object_payload_policy(proto)
            } else if rusty_js_jit::predicate_result_abi_candidate(proto) {
                rusty_js_jit::compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
                    proto,
                    &[],
                    &[],
                    &[],
                    &[],
                    &[],
                    &[],
                )
            } else {
                rusty_js_jit::compile_function(proto)
            };
            rusty_js_jit::clear_string_slot_hint();
            if std::env::var("CRUFT_LEJIT_SETPROP_VALUE_TRACE").is_ok() {
                match &result {
                    Ok(compiled) => eprintln!(
                        "[entry-string-slot-hint-trace] requested={:?} published={:?}",
                        string_slots, compiled.mixed_domain_slots.string_slots
                    ),
                    Err(err) => eprintln!(
                        "[entry-string-slot-hint-trace] requested={:?} compile_error={}",
                        string_slots, err
                    ),
                }
            }
            return result;
        }
    }
    lejit_compile_entry_plain_function(proto)
}

pub(super) fn lejit_socketondata_symbol_index_spec(
    closure: &crate::value::ClosureInternals,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<rusty_js_jit::StableSymbolUpvalueIndexSpec> {
    if !lejit_entry_socketondata_this_payload_candidate(proto) {
        return None;
    }
    if proto.upvalues.first().map(|u| u.name.as_str()) != Some("kWebSocket") {
        return None;
    }
    let cell = closure.upvalues.first()?;
    let symbol = match &*cell.borrow() {
        Value::Symbol(symbol) => symbol.clone(),
        _ => return None,
    };
    Some(rusty_js_jit::StableSymbolUpvalueIndexSpec {
        upvalue_slot: 0,
        symbol_ptr: std::rc::Rc::as_ptr(&symbol) as i64,
    })
}

fn lejit_compile_entry_plain_function_with_symbol_index_spec(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    symbol_index_spec: Option<rusty_js_jit::StableSymbolUpvalueIndexSpec>,
) -> Result<rusty_js_jit::CompiledFn, String> {
    if let Some(spec) = symbol_index_spec {
        rusty_js_jit::compile_function_entry_typed_array_byte_mask_this_payload_symbol_index_policy(
            proto,
            &[spec],
        )
    } else {
        lejit_compile_entry_plain_function(proto)
    }
}

pub(super) fn lejit_compile_entry_plain_function_for_upvalues(
    upvalues: &[crate::value::UpvalueCell],
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    symbol_index_spec: Option<rusty_js_jit::StableSymbolUpvalueIndexSpec>,
) -> Result<rusty_js_jit::CompiledFn, String> {
    let _ = upvalues;
    lejit_compile_entry_plain_function_with_symbol_index_spec(proto, symbol_index_spec)
}

#[cfg(test)]
mod array_push_numeric_source_admission_tests {
    use super::*;

    #[test]
    fn array_push_numeric_source_admission_requires_current_representation_and_push() {
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.dense_elements = vec![Value::Number(1.0), Value::Number(2.0)];
        let id = rt.alloc_object(array);
        let locals = vec![Value::Object(id)];

        let descriptor = array_push_numeric_source_admission_descriptor(&rt, &locals, 0)
            .expect("dense numeric source with primordial push should admit");
        assert!(array_push_numeric_source_admission_descriptor_valid(
            &rt, &locals, descriptor
        ));

        rt.obj_mut(id).dense_elements[0] = Value::Boolean(true);
        assert!(!array_push_numeric_source_admission_descriptor_valid(
            &rt, &locals, descriptor
        ));

        rt.obj_mut(id).dense_elements[0] = Value::Number(1.0);
        rt.array_push_method_mutation_epoch = 1;
        assert!(
            !array_push_numeric_source_admission_descriptor_valid(&rt, &locals, descriptor),
            "a changed primordial-push epoch must invalidate the compiled-entry fact"
        );
    }
}

#[cfg(test)]
mod stable_callee_preload_guard_tests {
    use super::*;
    use crate::value::InternalKind;

    #[test]
    fn callee_guard_refuses_when_live_captured_cell_changes() {
        std::thread::Builder::new()
            .name("stable-callee-guard-cell-change".into())
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                let Value::Object(owner_id) = rt
                    .eval_source_globalish(
                        "(function(){ let callee = function(){ return 1; }; return function owner(){ return callee; }; })()"
                            .to_string(),
                    )
                    .expect("evaluate owner closure")
                else {
                    panic!("owner expression should return a closure");
                };
                let (cell, guard) = {
                    let owner = rt.obj(owner_id);
                    let InternalKind::Closure(closure) = &owner.internal_kind else {
                        panic!("owner should be a closure");
                    };
                    let mut locals = Vec::new();
                    let (_, _, guard) = entry_stable_preload_fact_for_upvalue(
                        &rt,
                        closure,
                        0,
                        &mut locals,
                    )
                    .expect("captured closure should publish a callee guard");
                    (closure.logical_capture_cell(0).expect("captured cell").clone(), guard)
                };
                assert!(entry_stable_preload_guards_valid(&rt, owner_id, &[guard]));

                let EntryStablePreloadGuard::Callee {
                    upvalue_slot,
                    local_slot,
                    callee_id,
                    callee_proto_key,
                } = guard
                else {
                    panic!("captured closure should publish a callee guard");
                };
                let stale_proto_guard = EntryStablePreloadGuard::Callee {
                    upvalue_slot,
                    local_slot,
                    callee_id,
                    callee_proto_key: callee_proto_key.wrapping_add(1),
                };
                assert!(!entry_stable_preload_guards_valid(
                    &rt,
                    owner_id,
                    &[stale_proto_guard]
                ));
                assert_eq!(
                    entry_stable_preload_first_guard_miss_reason_with_args(
                        &rt,
                        owner_id,
                        &[stale_proto_guard],
                        &[],
                    ),
                    Some("callee-proto-key-changed")
                );

                let Value::Object(replacement) = rt
                    .eval_source_globalish("(function(){ return 2; })".to_string())
                    .expect("evaluate replacement closure")
                else {
                    panic!("replacement expression should return a closure");
                };
                *cell.borrow_mut() = Value::Object(replacement);

                assert!(!entry_stable_preload_guards_valid(&rt, owner_id, &[guard]));
                assert_eq!(
                    entry_stable_preload_first_guard_miss_reason_with_args(
                        &rt,
                        owner_id,
                        &[guard],
                        &[],
                    ),
                    Some("callee-object-id-changed")
                );
            })
            .expect("spawn stable callee guard test")
            .join()
            .expect("stable callee guard test should not panic");
    }
}

#[cfg(test)]
mod spectral_row_store_pair_array_fact_tests {
    use super::*;

    fn numeric_array(rt: &mut Runtime, values: &[f64]) -> rusty_js_gc::ObjectId {
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.dense_elements = values.iter().copied().map(Value::Number).collect();
        rt.alloc_object(array)
    }

    #[test]
    fn pair_fact_requires_distinct_equal_length_dense_numeric_arrays() {
        let mut rt = Runtime::new();
        let read = numeric_array(&mut rt, &[1.0, 2.0]);
        let write = numeric_array(&mut rt, &[0.0, 0.0]);
        let facts = spectral_row_store_pair_array_facts(
            &rt,
            &[Value::Object(read), Value::Object(write)],
            0,
            1,
        )
        .expect("distinct equal-length numeric arrays should publish a pair fact");
        assert!(spectral_row_store_pair_array_facts_valid(&rt, facts));

        assert!(spectral_row_store_pair_array_facts(
            &rt,
            &[Value::Object(read), Value::Object(read)],
            0,
            1,
        )
        .is_none());

        let short = numeric_array(&mut rt, &[0.0]);
        assert!(spectral_row_store_pair_array_facts(
            &rt,
            &[Value::Object(read), Value::Object(short)],
            0,
            1,
        )
        .is_none());

        rt.obj_mut(write).dense_elements[0] = Value::Boolean(true);
        assert!(!spectral_row_store_pair_array_facts_valid(&rt, facts));
    }
}
