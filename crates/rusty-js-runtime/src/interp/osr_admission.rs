
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "dynamic_this_fact.rs"]
mod dynamic_this_fact;

use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};
use rusty_js_bytecode::{Constant, ConstantsPool};

use super::bytecode_utils::{
    compute_loop_region, consume_load_arg_or_local, consume_load_arg_or_local_zero, consume_op,
    consume_return_tail, instruction_pcs, jump_target_at, local_operand_at, op_at_pc,
    proto_const_string, runtime_ic_bytecode_hash,
};
use super::lejit_direct_call_helpers::{
    direct_call_arity2_leaf_for_proto, direct_leaf_policy_class, early_direct_leaf_outer_osr_hot,
    early_direct_leaf_packed_read_outer_osr_hot, early_direct_leaf_predicate_branch_outer_osr_hot,
    early_direct_loop_outer_osr_hot, generic_osr_direct_call_leaf_specs,
};
use super::lejit_env::{
    array_literal_concat_push_outer_osr_threshold, dense_lcg_call_push_outer_osr_threshold,
    direct_leaf_predicate_branch_outer_osr_threshold, early_numeric_control_outer_osr_enabled,
    early_packed_read_outer_osr_enabled, early_string_direct_outer_osr_enabled,
    early_typed_array_outer_osr_enabled, factory_object_push_outer_osr_threshold,
    host_native_outer_osr_threshold, lejit_generic_osr_dispatch_census_enabled,
    mandelbrot_scale10_generated_full_tail_early_site403_osr_threshold,
    mandelbrot_structural_full_tail_witness_osr_threshold, nbody_outer_osr_threshold,
    numeric_mod_push_outer_osr_threshold, osr_back_edge_threshold,
    osr_site135_compact_frame_token_suppress_probe, packed_read_push_copy_outer_osr_threshold,
    packed_read_reduce_outer_osr_threshold, poly_prop_upvalue_outer_osr_threshold,
    scaled_upvalue_bound_outer_osr_threshold,
};
use super::lejit_osr_memo_policy::callmethod_substr_mapset_runtime_payload_lane_shape_matches;
use super::lejit_osr_types::{
    osr_memo_has_any_compiled_packed_read_region, osr_memo_has_any_compiled_string_direct_region,
    osr_memo_has_compiled_packed_read_region_for_proto, DirectLeafPolicyClass,
    OsrStableNumericUpvaluePreload,
};
use super::lejit_telemetry::record_lejit_generic_osr_hot_reason_profile;
use super::object_property_ops::prototype_chain_may_resolve_index;
use super::site338_mandelbrot_helpers::{
    site338_neutral_top_level_mandelbrot_full_tail_coordinate,
    site338_neutral_top_level_mandelbrot_x_loop_coordinate,
};
use super::typed_array_buffer::{
    early_typed_array_byte_mask_exact_osr_hot, runtime_typed_array_meta_for_runtime,
};
use super::{
    cruft_env_var, direct_call_leaf_memo_specs, DirectCallLeafMemoSpec, Frame, OsrCompiled,
    OsrInvokeKind, OsrMemoKey, OsrMemoVariant, Runtime,
};
use crate::value::Value;
use crate::value::{InternalKind, ObjectRef};

#[derive(Clone, Copy, Default)]
pub(super) struct OsrEarlyStaticShapeFacts {
    mandelbrot_xloop: bool,
    mandelbrot_full_tail: bool,
    nbody_outer: bool,
    string_checksum: bool,
    packed_read_reduce: bool,
    lcg_string_index_push_ops: bool,
}

pub(super) fn stable_numeric_upvalue_preload_accepts_current_value(
    preload: &OsrStableNumericUpvaluePreload,
    n: f64,
) -> bool {
    n.is_finite() && (preload.writes_back || n.to_bits() == preload.value_bits)
}

pub(super) fn osr_overlay_stable_payloads(arr: &mut [f64], payloads: &[(usize, f64)]) {
    for (slot, payload) in payloads {
        if let Some(dst) = arr.get_mut(*slot) {
            *dst = *payload;
        }
    }
}

pub(super) fn osr_memo_has_compiled(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> bool {
    let direct_specs = direct_call_leaf_memo_specs(direct_call_leafs);
    memo.iter().any(|(key, compiled)| {
        osr_memo_key_matches_default_facts(
            key,
            bytecode_ptr,
            bytecode_len,
            bytecode_hash,
            site_pc,
            &direct_specs,
            typed_array_kind_specs,
        ) && compiled.is_some()
    })
}

fn osr_memo_has_compiled_default_region(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> bool {
    memo.iter().any(
        |(
            (
                ptr,
                len,
                hash,
                memo_site_pc,
                _memo_direct_specs,
                typed_specs,
                _stable_callee_effect_specs,
                livein_numeric_const_specs,
                local_object_identity_specs,
                variant,
            ),
            compiled,
        )| {
            *ptr == bytecode_ptr
                && *len == bytecode_len
                && *hash == bytecode_hash
                && *memo_site_pc == site_pc
                && typed_specs == typed_array_kind_specs
                && livein_numeric_const_specs.is_empty()
                && local_object_identity_specs.is_empty()
                && *variant == OsrMemoVariant::Default
                && compiled.is_some()
        },
    )
}

fn frame_has_string_accumulator_candidate(frame: &Frame<'_>) -> bool {
    frame
        .locals
        .iter()
        .any(|value| matches!(value, Value::String(_)))
}

fn osr_memo_has_compiled_string_accumulator_region(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> bool {
    memo.iter().any(
        |(
            (
                ptr,
                len,
                hash,
                memo_site_pc,
                _memo_direct_specs,
                typed_specs,
                _stable_callee_effect_specs,
                livein_numeric_const_specs,
                local_object_identity_specs,
                variant,
            ),
            compiled,
        )| {
            *ptr == bytecode_ptr
                && *len == bytecode_len
                && *hash == bytecode_hash
                && *memo_site_pc == site_pc
                && typed_specs == typed_array_kind_specs
                && livein_numeric_const_specs.is_empty()
                && local_object_identity_specs.is_empty()
                && *variant == OsrMemoVariant::StringAccumulator
                && compiled.is_some()
        },
    )
}

pub(super) fn osr_hot_reason(
    rt: &Runtime,
    frame: &Frame<'_>,
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    site_pc: usize,
    count: u32,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> Option<&'static str> {
    let profile_t0 = lejit_generic_osr_dispatch_census_enabled().then(std::time::Instant::now);
    let bytecode_len = frame.bytecode.len();
    let hash_t0 = profile_t0.as_ref().map(|_| std::time::Instant::now());
    let bytecode_hash = super::bytecode_utils::frame_bytecode_hash(frame);
    let bytecode_hash_ns = hash_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let static_facts = (count < osr_back_edge_threshold()).then(|| {
        osr_early_static_shape_facts(
            rt,
            frame,
            bytecode_ptr,
            bytecode_len,
            bytecode_hash,
            site_pc,
        )
    });
    if cruft_env_var("CRUFT_LEJIT_OSR_HOT_CANDIDATE_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static OSR_HOT_CANDIDATE_TRACE_ROWS: AtomicUsize = AtomicUsize::new(0);
        let row = OSR_HOT_CANDIDATE_TRACE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
        if row <= 64 || row.is_power_of_two() {
            let region = compute_loop_region(frame.bytecode, site_pc);
            let function_name = frame
                .executing_function
                .and_then(|id| match &rt.obj(id).internal_kind {
                    InternalKind::Closure(closure) => Some(closure.proto.display_name.as_str()),
                    _ => None,
                })
                .filter(|name| !name.is_empty())
                .unwrap_or("<anonymous>");
            eprintln!(
                "[lejit-osr-hot-candidate] row={row} name={function_name} site={site_pc} count={count} region={region:?} bytecode_len={bytecode_len} bytecode_hash={bytecode_hash:#x} direct_leafs={} typed_specs={} static_mandelbrot_xloop={} static_mandelbrot_full_tail={} static_nbody_outer={} static_string_checksum={}",
                direct_call_leafs.len(),
                typed_array_kind_specs.len(),
                static_facts.is_some_and(|facts| facts.mandelbrot_xloop),
                static_facts.is_some_and(|facts| facts.mandelbrot_full_tail),
                static_facts.is_some_and(|facts| facts.nbody_outer),
                static_facts.is_some_and(|facts| facts.string_checksum),
            );
        }
    }
    let reason = if count >= osr_back_edge_threshold() {
        Some("threshold")
    } else if count >= 1 && static_facts.is_some_and(|facts| facts.mandelbrot_xloop) {
        Some("early-mandelbrot-neutral-xloop")
    } else if static_facts.is_some_and(|facts| facts.mandelbrot_full_tail)
        && early_mandelbrot_neutral_generated_full_tail_osr_hot(count, frame, site_pc)
    {
        Some("early-mandelbrot-neutral-generated-full-tail")
    } else if static_facts.is_some_and(|facts| facts.nbody_outer)
        && early_nbody_outer_osr_hot(count, frame, site_pc)
    {
        Some("early-nbody")
    } else if early_typed_array_byte_mask_exact_osr_hot(count, frame.bytecode, site_pc) {
        Some("early-typed-array-byte-mask-exact")
    } else if early_array_literal_concat_push_outer_osr_hot(count, frame, site_pc) {
        Some("early-array-literal-concat-push")
    } else if static_facts.is_some_and(|facts| facts.string_checksum)
        && early_string_checksum_outer_osr_hot(count, frame, site_pc)
    {
        Some("early-string-checksum")
    } else if early_object_upvalue_method_predicate_osr_hot(count, rt, frame, site_pc) {
        Some("early-object-upvalue-method-predicate")
    } else if early_lcg_string_index_push_outer_osr_hot(count, frame, site_pc, static_facts) {
        Some("early-lcg-string-index-push")
    } else if early_dense_lcg_call_push_outer_osr_hot(count, frame, site_pc) {
        Some("early-dense-lcg-call-push")
    } else if early_numeric_mod_push_outer_osr_hot(count, frame, site_pc) {
        Some("early-numeric-mod-push")
    } else if early_packed_read_push_copy_outer_osr_hot(count, frame, site_pc) {
        Some("early-packed-read-push-copy")
    } else if early_packed_read_reduce_outer_osr_hot(count, frame, site_pc, static_facts) {
        Some("early-packed-read-reduce")
    } else if early_scaled_upvalue_bound_outer_osr_hot(count, frame, site_pc) {
        Some("early-scaled-upvalue-bound")
    } else if matches!(frame.osr_cache.get(&site_pc), Some(Some(_))) {
        Some("frame-cache-compiled")
    } else if early_direct_loop_outer_osr_hot(count, direct_call_leafs) {
        Some("early-direct-loop")
    } else if early_direct_leaf_outer_osr_hot(count, direct_call_leafs) {
        Some("early-direct-leaf")
    } else if early_direct_leaf_packed_read_outer_osr_hot(count, direct_call_leafs) {
        Some("early-direct-leaf-packed-read")
    } else if early_direct_leaf_predicate_branch_outer_osr_hot(count, direct_call_leafs) {
        Some("early-direct-leaf-predicate-branch")
    } else if early_host_native_outer_osr_hot(count, frame, site_pc) {
        Some("early-host-native")
    } else if osr_memo_has_compiled(
        memo,
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
        &generic_osr_direct_call_leaf_specs(direct_call_leafs),
        typed_array_kind_specs,
    ) {
        Some("memo-compiled")
    } else if osr_memo_has_outer_slice_direct_body(
        memo,
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
    ) {
        Some("outer-slice-direct-body-memo")
    } else if osr_memo_has_compiled_default_region(
        memo,
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
        typed_array_kind_specs,
    ) {
        Some("memo-compiled-stable-effects")
    } else if frame_has_string_accumulator_candidate(frame)
        && osr_memo_has_compiled_string_accumulator_region(
            memo,
            bytecode_ptr,
            bytecode_len,
            bytecode_hash,
            site_pc,
            typed_array_kind_specs,
        )
    {
        Some("memo-compiled-string-accumulator")
    } else if early_typed_array_outer_osr_hot(
        memo,
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
        typed_array_kind_specs,
    ) {
        Some("early-typed-array")
    } else if early_packed_read_outer_osr_hot(
        rt,
        frame,
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
    ) {
        Some("early-packed-read")
    } else if early_poly_prop_upvalue_outer_osr_hot(count, frame) {
        Some("early-poly-prop-upvalue")
    } else if early_factory_object_push_outer_osr_hot(count, frame) {
        Some("early-factory-object-push")
    } else if early_string_direct_outer_osr_hot(
        memo,
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
    ) {
        Some("early-string-direct")
    } else if early_numeric_control_outer_osr_hot(
        memo,
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
    ) {
        Some("early-numeric-control")
    } else {
        None
    };
    if let Some(t0) = profile_t0 {
        record_lejit_generic_osr_hot_reason_profile(bytecode_hash_ns, t0.elapsed().as_nanos());
    }
    reason
}

fn osr_early_static_shape_facts(
    rt: &Runtime,
    frame: &Frame<'_>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
) -> OsrEarlyStaticShapeFacts {
    let key = (bytecode_ptr, bytecode_len, bytecode_hash, site_pc);
    if let Some(facts) = rt.osr_early_static_shape_facts.borrow().get(&key).copied() {
        return facts;
    }
    let facts = compute_loop_region(frame.bytecode, site_pc)
        .map(|(entry_pc, end_pc)| OsrEarlyStaticShapeFacts {
            mandelbrot_xloop: site338_neutral_top_level_mandelbrot_x_loop_coordinate(
                frame.bytecode,
                entry_pc,
                end_pc,
                &frame.locals_names,
            )
            .is_some(),
            mandelbrot_full_tail: site338_neutral_top_level_mandelbrot_full_tail_coordinate(
                frame.bytecode,
                entry_pc,
                end_pc,
                &frame.locals_names,
            )
            .is_some()
                && !loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc),
            nbody_outer: nbody_advance_many_outer_backedge_shape(frame, site_pc),
            string_checksum: loop_region_has_string_checksum_shape(
                frame.bytecode,
                frame.constants,
                entry_pc,
                end_pc,
            ),
            packed_read_reduce: !loop_region_has_nested_backedge(
                frame.bytecode,
                entry_pc,
                end_pc,
                site_pc,
            ) && loop_region_has_packed_read_reduce_shape(
                frame.bytecode,
                entry_pc,
                end_pc,
            ),
            lcg_string_index_push_ops: !loop_region_has_nested_backedge(
                frame.bytecode,
                entry_pc,
                end_pc,
                site_pc,
            ) && loop_region_has_lcg_string_index_push_ops(
                frame.bytecode,
                entry_pc,
                end_pc,
            ),
        })
        .unwrap_or_default();
    rt.osr_early_static_shape_facts
        .borrow_mut()
        .insert(key, facts);
    facts
}

fn early_mandelbrot_neutral_xloop_osr_hot(count: u32, frame: &Frame<'_>, site_pc: usize) -> bool {
    if count < 1 {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    site338_neutral_top_level_mandelbrot_x_loop_coordinate(
        frame.bytecode,
        entry_pc,
        end_pc,
        &frame.locals_names,
    )
    .is_some()
}

pub(super) fn site135_proto_memo_admission_token_blocks(frame: &Frame<'_>, site_pc: usize) -> bool {
    site_pc == 135
        && osr_site135_compact_frame_token_suppress_probe()
        && matches!(frame.osr_cache.get(&site_pc), Some(None))
}

fn early_mandelbrot_neutral_generated_full_tail_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    let Some(threshold) = mandelbrot_scale10_generated_full_tail_early_site403_osr_threshold()
        .or_else(mandelbrot_structural_full_tail_witness_osr_threshold)
    else {
        return false;
    };
    if count < threshold {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    let matches_shape = site338_neutral_top_level_mandelbrot_full_tail_coordinate(
        frame.bytecode,
        entry_pc,
        end_pc,
        &frame.locals_names,
    )
    .is_some()
        && !loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc);
    if cruft_env_var("CRUFT_LEJIT_MANDELBROT_SCALE10_GENERATED_FULL_TAIL_EARLY_SITE403_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        eprintln!(
            "[mandelbrot-neutral-generated-full-tail-osr-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
        );
    }
    matches_shape
}

pub(super) fn site135_runtime_admission_token_blocks_slice(
    rt: &Runtime,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Option<String> {
    if site_pc != 135 || !osr_site135_compact_frame_token_suppress_probe() {
        return None;
    }
    let site_fragment = format!(":site={site_pc}:");
    let site_prefix = format!("site={site_pc}:");
    let slice_fragment = format!(":slice={source_entry_pc}..{source_end_pc}:");
    rt.osr_site135_admission_tokens
        .borrow()
        .iter()
        .find(|token| {
            (token.starts_with(&site_prefix) || token.contains(&site_fragment))
                && token.contains(&slice_fragment)
        })
        .cloned()
}

pub(super) fn osr_memo_has_outer_slice_direct_body(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
) -> bool {
    memo.iter().any(
        |(
            (
                ptr,
                len,
                hash,
                memo_site_pc,
                direct_specs,
                typed_specs,
                stable_callee_effect_specs,
                livein_numeric_const_specs,
                local_object_identity_specs,
                variant,
            ),
            compiled,
        )| {
            *ptr == bytecode_ptr
                && *len == bytecode_len
                && *hash == bytecode_hash
                && *memo_site_pc == site_pc
                && direct_specs.is_empty()
                && typed_specs.is_empty()
                && stable_callee_effect_specs.is_empty()
                && livein_numeric_const_specs.is_empty()
                && local_object_identity_specs.is_empty()
                && *variant == OsrMemoVariant::OuterSliceDirectBody
                && compiled.is_some()
        },
    )
}

pub(super) fn osr_memo_has_any_compiled_typed_array_region(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    before_site_pc: usize,
) -> bool {
    memo.iter().any(
        |(
            (
                ptr,
                len,
                hash,
                site_pc,
                _direct_specs,
                typed_specs,
                _stable_effect_specs,
                livein_numeric_const_specs,
                local_object_identity_specs,
                variant,
            ),
            compiled,
        )| {
            *ptr == bytecode_ptr
                && *len == bytecode_len
                && *hash == bytecode_hash
                && *site_pc < before_site_pc
                && !typed_specs.is_empty()
                && livein_numeric_const_specs.is_empty()
                && local_object_identity_specs.is_empty()
                && *variant == OsrMemoVariant::Default
                && compiled.is_some()
        },
    )
}

pub(super) fn early_typed_array_outer_osr_hot(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> bool {
    early_typed_array_outer_osr_enabled()
        && !typed_array_kind_specs.is_empty()
        && osr_memo_has_any_compiled_typed_array_region(
            memo,
            bytecode_ptr,
            bytecode_len,
            bytecode_hash,
            site_pc,
        )
}

fn frame_has_memoized_direct_packed_read_callee(rt: &Runtime, frame: &Frame<'_>) -> bool {
    for value in &frame.locals {
        let Value::Object(id) = value else {
            continue;
        };
        let object = rt.obj(*id);
        let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
            continue;
        };
        if closure.is_arrow
            || closure.proto.is_class_constructor
            || closure.proto.is_async
            || closure.proto.is_generator
            || closure.jit_disabled.get()
        {
            continue;
        }
        let Some(leaf) = direct_call_arity2_leaf_for_proto(&closure.proto) else {
            continue;
        };
        if direct_leaf_policy_class(leaf) != DirectLeafPolicyClass::PackedRead {
            continue;
        }
        if osr_memo_has_compiled_packed_read_region_for_proto(&rt.osr_memo, &closure.proto.bytecode)
        {
            return true;
        }
    }
    false
}

pub(super) fn early_packed_read_outer_osr_hot(
    rt: &Runtime,
    frame: &Frame<'_>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
) -> bool {
    early_packed_read_outer_osr_enabled()
        && (osr_memo_has_any_compiled_packed_read_region(
            &rt.osr_memo,
            bytecode_ptr,
            bytecode_len,
            bytecode_hash,
            site_pc,
        ) || frame_has_memoized_direct_packed_read_callee(rt, frame))
}

pub(super) fn early_string_direct_outer_osr_hot(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
) -> bool {
    early_string_direct_outer_osr_enabled()
        && osr_memo_has_any_compiled_string_direct_region(
            memo,
            bytecode_ptr,
            bytecode_len,
            bytecode_hash,
            site_pc,
        )
}

fn frame_has_stable_object_upvalue_indexed_property_shape(frame: &Frame<'_>) -> bool {
    let pcs = instruction_pcs(frame.bytecode, 0, frame.bytecode.len());
    let has_load_upvalue = pcs
        .iter()
        .any(|pc| matches!(op_at_pc(frame.bytecode, *pc), Some(Op::LoadUpvalue)));
    if !has_load_upvalue {
        return false;
    }
    pcs.windows(2).any(|window| {
        matches!(op_at_pc(frame.bytecode, window[0]), Some(Op::GetIndex))
            && matches!(
                op_at_pc(frame.bytecode, window[1]),
                Some(Op::GetProp | Op::GetPropOnObject)
            )
    })
}

pub(super) fn early_poly_prop_upvalue_outer_osr_hot(count: u32, frame: &Frame<'_>) -> bool {
    let Some(threshold) = poly_prop_upvalue_outer_osr_threshold() else {
        return false;
    };
    count >= threshold && frame_has_stable_object_upvalue_indexed_property_shape(frame)
}

fn frame_has_factory_object_array_push_shape(frame: &Frame<'_>) -> bool {
    if !constant_pool_has_string(frame.constants, "push") {
        return false;
    }
    let pcs = instruction_pcs(frame.bytecode, 0, frame.bytecode.len());
    let has_load_upvalue = pcs
        .iter()
        .any(|pc| matches!(op_at_pc(frame.bytecode, *pc), Some(Op::LoadUpvalue)));
    if !has_load_upvalue {
        return false;
    }
    pcs.windows(2).any(|window| {
        matches!(op_at_pc(frame.bytecode, window[0]), Some(Op::Call))
            && matches!(op_at_pc(frame.bytecode, window[1]), Some(Op::CallMethod))
    })
}

pub(super) fn early_factory_object_push_outer_osr_hot(count: u32, frame: &Frame<'_>) -> bool {
    let Some(threshold) = factory_object_push_outer_osr_threshold() else {
        return false;
    };
    count >= threshold && frame_has_factory_object_array_push_shape(frame)
}

fn loop_region_has_literal_concat_push_shape(
    bytecode: &[u8],
    constants: &ConstantsPool,
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    if !constant_pool_has_string(constants, "push") {
        return false;
    }
    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    pcs.windows(9).any(|window| {
        matches!(op_at_pc(bytecode, window[0]), Some(Op::LoadLocal))
            && matches!(op_at_pc(bytecode, window[1]), Some(Op::Dup))
            && matches!(
                op_at_pc(bytecode, window[2]),
                Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod)
            )
            && matches!(
                op_at_pc(bytecode, window[3]),
                Some(Op::PushConst | Op::PushLiteral)
            )
            && matches!(
                op_at_pc(bytecode, window[4]),
                Some(Op::LoadLocal | Op::LoadArg)
            )
            && matches!(
                op_at_pc(bytecode, window[5]),
                Some(Op::LoadLocal | Op::LoadArg)
            )
            && matches!(op_at_pc(bytecode, window[6]), Some(Op::GetIndex))
            && matches!(op_at_pc(bytecode, window[7]), Some(Op::Add))
            && matches!(
                op_at_pc(bytecode, window[8]),
                Some(Op::CallMethod | Op::CallMethodIcCached)
            )
            && match op_at_pc(bytecode, window[8]) {
                Some(Op::CallMethod) => bytecode
                    .get(window[8] + 1)
                    .copied()
                    .map(|argc| argc == 1)
                    .unwrap_or(false),
                Some(Op::CallMethodIcCached) => true,
                _ => false,
            }
    })
}

fn loop_region_has_nested_backedge(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    site_pc: usize,
) -> bool {
    instruction_pcs(bytecode, entry_pc, end_pc)
        .into_iter()
        .any(|pc| {
            if pc == site_pc {
                return false;
            }
            let Some(op) = op_at_pc(bytecode, pc) else {
                return false;
            };
            if !matches!(
                op,
                Op::Jump
                    | Op::JumpIfTrue
                    | Op::JumpIfFalse
                    | Op::JumpIfTrueKeep
                    | Op::JumpIfFalseKeep
            ) || pc + 1 + op.operand_size() > bytecode.len()
            {
                return false;
            }
            let disp = decode_i32(bytecode, pc + 1);
            if disp >= 0 {
                return false;
            }
            let target = (pc + 1 + op.operand_size()) as i32 + disp;
            target >= entry_pc as i32 && target < pc as i32
        })
}

pub(super) fn early_array_literal_concat_push_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    let Some(threshold) = array_literal_concat_push_outer_osr_threshold() else {
        return false;
    };
    if count < threshold {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc) {
        return false;
    }
    let matches_shape = loop_region_has_literal_concat_push_shape(
        frame.bytecode,
        frame.constants,
        entry_pc,
        end_pc,
    );
    if cruft_env_var("CRUFT_LEJIT_ARRAY_LITERAL_CONCAT_PUSH_OSR_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        eprintln!(
            "[array-literal-concat-push-osr-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
        );
    }
    matches_shape
}

fn loop_region_has_string_checksum_shape(
    bytecode: &[u8],
    constants: &ConstantsPool,
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    if !constant_pool_has_string(constants, "charCodeAt")
        || !constant_pool_has_string(constants, "length")
    {
        return false;
    }
    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    let has_charcode_call = pcs.iter().any(|pc| {
        matches!(
            op_at_pc(bytecode, *pc),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        ) && match op_at_pc(bytecode, *pc) {
            Some(Op::CallMethod) => bytecode
                .get(*pc + 1)
                .copied()
                .map(|argc| argc == 1)
                .unwrap_or(false),
            Some(Op::CallMethodIcCached) => true,
            _ => false,
        }
    });
    let has_imul_call = constant_pool_has_string(constants, "imul")
        && pcs.iter().any(|pc| {
            matches!(
                op_at_pc(bytecode, *pc),
                Some(Op::CallMethod | Op::CallMethodIcCached)
            ) && match op_at_pc(bytecode, *pc) {
                Some(Op::CallMethod) => bytecode
                    .get(*pc + 1)
                    .copied()
                    .map(|argc| argc == 2)
                    .unwrap_or(false),
                Some(Op::CallMethodIcCached) => true,
                _ => false,
            }
        });
    let has_hash_multiply = pcs
        .iter()
        .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::Mul)))
        || has_imul_call;
    let has_hash_combine = pcs
        .iter()
        .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::Add | Op::BitXor)));
    has_charcode_call
        && has_hash_multiply
        && has_hash_combine
        && pcs
            .iter()
            .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::UShr)))
}

pub(super) fn early_string_checksum_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    if cruft_env_var("CRUFT_LEJIT_STRING_CHECKSUM_OSR_DISABLE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return false;
    }
    if count == 0 {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    let matches_shape =
        loop_region_has_string_checksum_shape(frame.bytecode, frame.constants, entry_pc, end_pc);
    if cruft_env_var("CRUFT_LEJIT_STRING_CHECKSUM_OSR_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= 2
    {
        eprintln!(
            "[string-checksum-osr-admission] site={site_pc} count={count} entry={entry_pc} end={end_pc} matches={matches_shape}"
        );
    }
    matches_shape
}

fn loop_region_has_object_upvalue_method_predicate_shape(
    rt: &Runtime,
    frame: &Frame<'_>,
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    if !constant_pool_has_string(frame.constants, "test")
        || !constant_pool_has_string(frame.constants, "fromCharCode")
    {
        return false;
    }
    let pcs = instruction_pcs(frame.bytecode, entry_pc, end_pc);
    let has_regexp_object_upvalue = pcs.iter().any(|pc| {
        if !matches!(op_at_pc(frame.bytecode, *pc), Some(Op::LoadUpvalue)) {
            return false;
        }
        let Some(upvalue_slot) = frame
            .bytecode
            .get(*pc + 1..*pc + 3)
            .map(|_| decode_u16(frame.bytecode, *pc + 1))
            .map(usize::from)
        else {
            return false;
        };
        frame
            .upvalues
            .get(upvalue_slot)
            .is_some_and(|cell| match *cell.borrow() {
                Value::Object(object_id) => {
                    matches!(rt.obj(object_id).internal_kind, InternalKind::RegExp(_))
                }
                _ => false,
            })
    });
    if !has_regexp_object_upvalue {
        return false;
    }
    pcs.iter().any(|pc| {
        matches!(
            op_at_pc(frame.bytecode, *pc),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        ) && match op_at_pc(frame.bytecode, *pc) {
            Some(Op::CallMethod) => frame
                .bytecode
                .get(*pc + 1)
                .copied()
                .map(|argc| argc == 1)
                .unwrap_or(false),
            Some(Op::CallMethodIcCached) => true,
            _ => false,
        }
    })
}

fn early_object_upvalue_method_predicate_osr_hot(
    count: u32,
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    let Some(threshold) = direct_leaf_predicate_branch_outer_osr_threshold() else {
        return false;
    };
    if count < threshold {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    let matches_shape =
        loop_region_has_object_upvalue_method_predicate_shape(rt, frame, entry_pc, end_pc);
    if cruft_env_var("CRUFT_LEJIT_OBJECT_UPVALUE_METHOD_PREDICATE_ADMISSION_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        eprintln!(
            "[object-upvalue-method-predicate-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
        );
    }
    matches_shape
}

fn loop_region_has_lcg_string_index_push_ops(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    let has_push_call = pcs.iter().any(|pc| {
        matches!(
            op_at_pc(bytecode, *pc),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        ) && match op_at_pc(bytecode, *pc) {
            Some(Op::CallMethod) => bytecode
                .get(*pc + 1)
                .copied()
                .map(|argc| argc == 1)
                .unwrap_or(false),
            Some(Op::CallMethodIcCached) => true,
            _ => false,
        }
    });
    has_push_call
        && pcs.iter().any(|pc| {
            matches!(op_at_pc(bytecode, *pc), Some(Op::Call))
                && bytecode.get(*pc + 1).copied() == Some(0)
        })
        && pcs
            .iter()
            .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::GetIndex)))
        && pcs
            .iter()
            .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::BitOr)))
        && pcs
            .iter()
            .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::Mul)))
}

pub(super) fn early_lcg_string_index_push_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
    static_facts: Option<OsrEarlyStaticShapeFacts>,
) -> bool {
    let Some(threshold) = numeric_mod_push_outer_osr_threshold() else {
        return false;
    };
    if count < threshold {
        return false;
    }
    let matches_shape = constant_pool_has_string(frame.constants, "push")
        && static_facts
            .map(|facts| facts.lcg_string_index_push_ops)
            .unwrap_or_else(|| {
                let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
                    return false;
                };
                !loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc)
                    && loop_region_has_lcg_string_index_push_ops(frame.bytecode, entry_pc, end_pc)
            });
    if cruft_env_var("CRUFT_LEJIT_LCG_STRING_INDEX_PUSH_OSR_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        if let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) {
            eprintln!(
                "[lcg-string-index-push-osr-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
            );
        }
    }
    matches_shape
}

fn loop_region_has_numeric_mod_push_shape(
    bytecode: &[u8],
    constants: &ConstantsPool,
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    if !constant_pool_has_string(constants, "push") {
        return false;
    }
    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    let has_push_call = pcs.iter().any(|pc| {
        matches!(
            op_at_pc(bytecode, *pc),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        ) && match op_at_pc(bytecode, *pc) {
            Some(Op::CallMethod) => bytecode
                .get(*pc + 1)
                .copied()
                .map(|argc| argc == 1)
                .unwrap_or(false),
            Some(Op::CallMethodIcCached) => true,
            _ => false,
        }
    });
    has_push_call
        && pcs
            .iter()
            .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::Mod)))
        && pcs
            .iter()
            .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::Mul)))
        && pcs
            .iter()
            .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::Add)))
}

pub(super) fn early_numeric_mod_push_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    let Some(threshold) = numeric_mod_push_outer_osr_threshold() else {
        return false;
    };
    if count < threshold {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc) {
        return false;
    }
    let matches_shape =
        loop_region_has_numeric_mod_push_shape(frame.bytecode, frame.constants, entry_pc, end_pc);
    if cruft_env_var("CRUFT_LEJIT_NUMERIC_MOD_PUSH_OSR_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        eprintln!(
            "[numeric-mod-push-osr-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
        );
    }
    matches_shape
}

pub(super) fn early_dense_lcg_call_push_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    let Some(threshold) = dense_lcg_call_push_outer_osr_threshold() else {
        return false;
    };
    if count < threshold {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc) {
        return false;
    }
    let matches_shape = loop_region_has_dense_lcg_call_push_shape(
        frame.bytecode,
        frame.constants,
        entry_pc,
        site_pc,
    );
    if cruft_env_var("CRUFT_LEJIT_DENSE_LCG_CALL_PUSH_OSR_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        eprintln!(
            "[dense-lcg-call-push-osr-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
        );
    }
    matches_shape
}

fn loop_region_has_dense_lcg_call_push_shape(
    bytecode: &[u8],
    constants: &ConstantsPool,
    entry_pc: usize,
    site_pc: usize,
) -> bool {
    if !constant_pool_has_string(constants, "push") {
        return false;
    }
    let pcs = instruction_pcs(bytecode, entry_pc, site_pc);
    if pcs.len() != 28 {
        return false;
    }
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };
    let get_prop_push = |pc: usize| {
        matches!(
            op_at_pc(bytecode, pc),
            Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod)
        ) && matches!(
            constants.get(decode_u16(bytecode, pc + 1)),
            Some(Constant::String(name)) if name == "push"
        )
    };
    matches!(op_at_pc(bytecode, pcs[0]), Some(Op::LoadLocal))
        && matches!(op_at_pc(bytecode, pcs[1]), Some(Op::LoadLocal))
        && matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        && matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        && matches!(op_at_pc(bytecode, pcs[4]), Some(Op::LoadLocal))
        && matches!(op_at_pc(bytecode, pcs[5]), Some(Op::Dup))
        && get_prop_push(pcs[6])
        && matches!(op_at_pc(bytecode, pcs[7]), Some(Op::LoadLocal))
        && matches!(op_at_pc(bytecode, pcs[8]), Some(Op::Call))
        && bytecode.get(pcs[8] + 1).copied() == Some(0)
        && push_i32_at(pcs[9]) == Some(1_000_000_000)
        && matches!(op_at_pc(bytecode, pcs[10]), Some(Op::Mul))
        && push_i32_at(pcs[11]) == Some(0)
        && matches!(op_at_pc(bytecode, pcs[12]), Some(Op::BitOr))
        && matches!(op_at_pc(bytecode, pcs[13]), Some(Op::CallMethod))
        && bytecode.get(pcs[13] + 1).copied() == Some(1)
        && matches!(op_at_pc(bytecode, pcs[14]), Some(Op::Pop))
        && matches!(op_at_pc(bytecode, pcs[16]), Some(Op::ResetLocalCell))
        && matches!(op_at_pc(bytecode, pcs[19]), Some(Op::ToNumeric))
        && matches!(op_at_pc(bytecode, pcs[20]), Some(Op::Dup))
        && matches!(op_at_pc(bytecode, pcs[22]), Some(Op::Inc))
        && matches!(op_at_pc(bytecode, pcs[27]), Some(Op::Pop))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StackLocalOrigin {
    Local(usize),
    PushMethod,
    Unknown,
}

pub(super) fn factory_object_push_receiver_payload_slots(
    bytecode: &[u8],
    constants: &ConstantsPool,
    entry_pc: usize,
    site_pc: usize,
) -> Vec<usize> {
    if loop_region_has_dense_lcg_call_push_shape(bytecode, constants, entry_pc, site_pc) {
        let pcs = instruction_pcs(bytecode, entry_pc, site_pc);
        return local_operand_at(bytecode, pcs[4], Op::LoadLocal)
            .map(|slot| vec![slot])
            .unwrap_or_default();
    }
    if !constant_pool_has_string(constants, "push") {
        return Vec::new();
    }
    let is_get_prop_push = |pc: usize| {
        matches!(
            op_at_pc(bytecode, pc),
            Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod)
        ) && matches!(
            constants.get(decode_u16(bytecode, pc + 1)),
            Some(Constant::String(name)) if name == "push"
        )
    };

    let mut stack = Vec::<StackLocalOrigin>::new();
    let mut receiver_slots = Vec::<usize>::new();
    for pc in instruction_pcs(bytecode, entry_pc, bytecode.len()) {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        match op {
            Op::LoadLocal => stack.push(
                local_operand_at(bytecode, pc, Op::LoadLocal)
                    .map(StackLocalOrigin::Local)
                    .unwrap_or(StackLocalOrigin::Unknown),
            ),
            Op::LoadArg
            | Op::LoadGlobal
            | Op::LoadGlobalOrUndef
            | Op::LoadUpvalue
            | Op::LoadWithName
            | Op::ResolveWithName
            | Op::LoadWithNameRef
            | Op::LoadWithNameOrLocal
            | Op::PushNull
            | Op::PushUndef
            | Op::PushTrue
            | Op::PushFalse
            | Op::PushTDZ
            | Op::PushThisRaw
            | Op::PushI32
            | Op::PushConst
            | Op::PushConst32
            | Op::PushLiteral
            | Op::PushLiteral32
            | Op::PushReturnFinallySentinel
            | Op::PushThis
            | Op::PushImportMeta
            | Op::PushNewTarget
            | Op::NewObject
            | Op::NewObjectWithCapacity
            | Op::NewArray
            | Op::MakeClosure
            | Op::MakeArrow
            | Op::GetSuperConstructor => stack.push(StackLocalOrigin::Unknown),
            Op::Dup => {
                if let Some(top) = stack.last().copied() {
                    stack.push(top);
                }
            }
            Op::Swap => {
                let len = stack.len();
                if len >= 2 {
                    stack.swap(len - 1, len - 2);
                }
            }
            Op::Pop
            | Op::StoreLocal
            | Op::StoreLocalHoistedFunc
            | Op::InitLocal
            | Op::StoreArg
            | Op::StoreGlobal
            | Op::StoreUpvalue
            | Op::DefineLocal
            | Op::StoreWithName
            | Op::EnterWith
            | Op::SetThis
            | Op::PropagateNewTarget
            | Op::Throw
            | Op::Await
            | Op::ModuleAwait
            | Op::Yield
            | Op::YieldDelegate
            | Op::AsyncYieldDelegate
            | Op::DeleteLocal
            | Op::DeleteUpvalue
            | Op::ExitWith
            | Op::IterInit
            | Op::IterNext
            | Op::IterClose
            | Op::SetThisTDZ => {
                stack.pop();
            }
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                stack.pop();
                stack.push(if is_get_prop_push(pc) {
                    StackLocalOrigin::PushMethod
                } else {
                    StackLocalOrigin::Unknown
                });
            }
            Op::CallMethod | Op::CallMethodIcCached | Op::TailCallMethod => {
                let argc = usize::from(bytecode.get(pc + 1).copied().unwrap_or(0));
                if stack.len() >= argc + 2 {
                    let method_index = stack.len() - argc - 1;
                    let receiver_index = method_index - 1;
                    if stack[method_index] == StackLocalOrigin::PushMethod {
                        if let StackLocalOrigin::Local(slot) = stack[receiver_index] {
                            receiver_slots.push(slot);
                        }
                    }
                }
                for _ in 0..argc + 2 {
                    stack.pop();
                }
                if !matches!(op, Op::TailCallMethod) {
                    stack.push(StackLocalOrigin::Unknown);
                }
            }
            Op::Call | Op::TailCall | Op::New | Op::DirectEval => {
                let argc = usize::from(bytecode.get(pc + 1).copied().unwrap_or(0));
                for _ in 0..argc + 1 {
                    stack.pop();
                }
                if !matches!(op, Op::TailCall) {
                    stack.push(StackLocalOrigin::Unknown);
                }
            }
            Op::DirectEvalApply => {
                stack.pop();
                stack.pop();
                stack.push(StackLocalOrigin::Unknown);
            }
            Op::SetProp | Op::SetPropStrict | Op::SetIndex | Op::SetIndexStrict => {
                stack.pop();
                stack.pop();
                stack.pop();
                stack.push(StackLocalOrigin::Unknown);
            }
            Op::InitProp | Op::InitPropStaticSlot | Op::InitIndex => {
                stack.pop();
                stack.pop();
                stack.push(StackLocalOrigin::Unknown);
            }
            Op::GetIndex | Op::DeleteIndex => {
                stack.pop();
                stack.pop();
                stack.push(StackLocalOrigin::Unknown);
            }
            Op::DeleteProp
            | Op::Typeof
            | Op::Void
            | Op::Delete
            | Op::ToString
            | Op::ToPropertyKey
            | Op::ToNumeric
            | Op::RequireObjectCoercible
            | Op::Neg
            | Op::Pos
            | Op::Inc
            | Op::Dec
            | Op::BitNot
            | Op::Not
            | Op::CheckConstructor
            | Op::CheckSuperclassConstructor
            | Op::SuperclassPrototype
            | Op::SetPrototype
            | Op::SetClassPrototype
            | Op::SetClassConstructorParent
            | Op::InstallBoundaryWrapper
            | Op::CaptureLocal
            | Op::CaptureUpvalue
            | Op::GetArrayLengthDirect => {
                stack.pop();
                stack.push(StackLocalOrigin::Unknown);
            }
            Op::Add
            | Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Mod
            | Op::Pow
            | Op::Lt
            | Op::Gt
            | Op::Le
            | Op::Ge
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::In
            | Op::Instanceof
            | Op::BitAnd
            | Op::BitOr
            | Op::BitXor
            | Op::Shl
            | Op::Shr
            | Op::UShr
            | Op::AddI64
            | Op::SubI64
            | Op::MulI64
            | Op::LtI64
            | Op::LeI64
            | Op::GtI64
            | Op::GeI64
            | Op::EqI64
            | Op::NeI64
            | Op::StoreWithNameRef
            | Op::StoreUpvalueRaw
            | Op::DeleteWithName
            | Op::ToNumberIndexCall => {
                stack.pop();
                stack.pop();
                stack.push(StackLocalOrigin::Unknown);
            }
            Op::IncI64 | Op::DecI64 => {
                stack.pop();
                stack.push(StackLocalOrigin::Unknown);
            }
            Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfNullish => {
                stack.pop();
            }
            Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::Jump
            | Op::TryEnter
            | Op::TryExit
            | Op::Return
            | Op::ReturnUndef
            | Op::ScriptGlobalBind
            | Op::ForOfFastNext
            | Op::Nop
            | Op::Debugger
            | Op::ResetLocalCell
            | Op::IncLocalNoResult
            | Op::DecLocalNoResult
            | Op::IncLocalNoResultJump
            | Op::DecLocalNoResultJump
            | Op::LocalI32PredicateJump
            | Op::LocalI32PredicateJumpKeep
            | Op::LocalI32MaskInit
            | Op::LocalChecksumChainStore
            | Op::LocalRelationalJump
            | Op::LocalI32AddStorePop
            | Op::LocalI32AddStorePopJump
            | Op::EnterPrivateHomeLocal
            | Op::ExitPrivateHome
            | Op::CallMethodThenInlineArrow => {}
        }
    }
    receiver_slots.sort_unstable();
    receiver_slots.dedup();
    receiver_slots
}

fn loop_region_has_packed_read_push_copy_shape(
    bytecode: &[u8],
    constants: &ConstantsPool,
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    if !constant_pool_has_string(constants, "push") {
        return false;
    }
    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    let has_length_bound = pcs.iter().any(|pc| {
        matches!(
            op_at_pc(bytecode, *pc),
            Some(Op::GetArrayLengthDirect | Op::GetProp | Op::GetPropOnObject)
        )
    });
    let has_index_read = pcs
        .iter()
        .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::GetIndex)));
    let has_push_call = pcs.iter().any(|pc| {
        matches!(
            op_at_pc(bytecode, *pc),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        ) && match op_at_pc(bytecode, *pc) {
            Some(Op::CallMethod) => bytecode
                .get(*pc + 1)
                .copied()
                .map(|argc| argc == 1)
                .unwrap_or(false),
            Some(Op::CallMethodIcCached) => true,
            _ => false,
        }
    });
    has_length_bound && has_index_read && has_push_call
}

pub(super) fn early_packed_read_push_copy_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    let Some(threshold) = packed_read_push_copy_outer_osr_threshold() else {
        return false;
    };
    if count < threshold {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc) {
        return false;
    }
    let matches_shape = loop_region_has_packed_read_push_copy_shape(
        frame.bytecode,
        frame.constants,
        entry_pc,
        end_pc,
    );
    if cruft_env_var("CRUFT_LEJIT_PACKED_READ_PUSH_COPY_OSR_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        eprintln!(
            "[packed-read-push-copy-osr-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
        );
    }
    matches_shape
}

fn loop_region_has_packed_read_reduce_shape(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    let has_property_length_bound = pcs.iter().any(|pc| {
        matches!(
            op_at_pc(bytecode, *pc),
            Some(Op::GetArrayLengthDirect | Op::GetProp | Op::GetPropOnObject)
        )
    });
    let has_counted_local_bound = pcs.windows(3).any(|window| {
        matches!(
            op_at_pc(bytecode, window[0]),
            Some(Op::LoadLocal | Op::LoadArg)
        ) && matches!(
            op_at_pc(bytecode, window[1]),
            Some(Op::LoadLocal | Op::LoadArg)
        ) && matches!(op_at_pc(bytecode, window[2]), Some(Op::Lt))
    });
    let has_index_read = pcs
        .iter()
        .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::GetIndex)));
    let has_reduction = pcs
        .iter()
        .any(|pc| matches!(op_at_pc(bytecode, *pc), Some(Op::Add | Op::BitOr)));
    let mutation_free = pcs.iter().all(|pc| {
        !matches!(
            op_at_pc(bytecode, *pc),
            Some(Op::SetProp | Op::SetPropStrict | Op::SetIndex | Op::SetIndexStrict)
        )
    });
    (has_property_length_bound || has_counted_local_bound)
        && has_index_read
        && has_reduction
        && mutation_free
}

pub(super) fn early_packed_read_reduce_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
    static_facts: Option<OsrEarlyStaticShapeFacts>,
) -> bool {
    let Some(threshold) = packed_read_reduce_outer_osr_threshold() else {
        return false;
    };
    if count <= threshold {
        return false;
    }
    let matches_shape = static_facts
        .map(|facts| facts.packed_read_reduce)
        .unwrap_or_else(|| {
            let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
                return false;
            };
            !loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc)
                && loop_region_has_packed_read_reduce_shape(frame.bytecode, entry_pc, end_pc)
        });
    if cruft_env_var("CRUFT_LEJIT_PACKED_READ_REDUCE_OSR_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        if let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) {
            eprintln!(
                "[packed-read-reduce-osr-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
            );
        }
    }
    matches_shape
}

fn loop_region_has_scaled_upvalue_bound_shape(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> bool {
    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    pcs.windows(5).any(|window| {
        matches!(
            op_at_pc(bytecode, window[0]),
            Some(Op::LoadLocal | Op::LoadArg)
        ) && matches!(op_at_pc(bytecode, window[1]), Some(Op::PushI32))
            && matches!(op_at_pc(bytecode, window[2]), Some(Op::LoadUpvalue))
            && matches!(op_at_pc(bytecode, window[3]), Some(Op::Mul))
            && matches!(op_at_pc(bytecode, window[4]), Some(Op::Lt))
    })
}

pub(super) fn early_scaled_upvalue_bound_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    let Some(threshold) = scaled_upvalue_bound_outer_osr_threshold() else {
        return false;
    };
    if count < threshold {
        return false;
    }
    let Some((entry_pc, end_pc)) = compute_loop_region(frame.bytecode, site_pc) else {
        return false;
    };
    if loop_region_has_nested_backedge(frame.bytecode, entry_pc, end_pc, site_pc) {
        return false;
    }
    let matches_shape =
        loop_region_has_scaled_upvalue_bound_shape(frame.bytecode, entry_pc, end_pc);
    if cruft_env_var("CRUFT_LEJIT_SCALED_UPVALUE_BOUND_OSR_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        && count <= threshold + 1
    {
        eprintln!(
            "[scaled-upvalue-bound-osr-admission] site={site_pc} count={count} threshold={threshold} entry={entry_pc} end={end_pc} matches={matches_shape}"
        );
    }
    matches_shape
}

fn osr_compiled_is_numeric_control_region(compiled: &OsrCompiled) -> bool {
    let func = &compiled.func;
    func.mixed_domain_osr
        && func.typed_array_kind_specs.is_empty()
        && func.getprop_receiver_slots.is_empty()
        && func.value_number_slots.is_empty()
        && func.packed_read_elision_slots.is_empty()
        && func.packed_read_all_safe_i64_slots.is_empty()
        && func.masked_accumulator_u30_guards.is_empty()
        && func.packed_read_bounded_index_sites.is_empty()
        && func
            .packed_read_masked_index_guard_candidate_sites
            .is_empty()
        && func.packed_read_masked_index_bound_requirements.is_empty()
        && func.packed_read_affine_index_sites.is_empty()
        && func.packed_read_affine_index_groups.is_empty()
        && func.packed_read_affine_loop_bound_proofs.is_empty()
        && func.multi_write_osr_candidate.is_none()
        && func.monomorphic_property_read_candidate.is_none()
        && func.committed_write_continuation_candidate.is_none()
        && func.committed_write_continuation_suffix_contract.is_none()
        && func.string_direct_charcode_receiver_slots.is_empty()
        && func.direct_call_packed_sum_receiver_slots.is_empty()
}

pub(super) fn osr_memo_has_any_compiled_numeric_control_region(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    before_site_pc: usize,
) -> bool {
    memo.iter().any(
        |(
            (
                ptr,
                len,
                hash,
                site_pc,
                _,
                _,
                _,
                livein_numeric_const_specs,
                local_object_identity_specs,
                variant,
            ),
            compiled,
        )| {
            *ptr == bytecode_ptr
                && *len == bytecode_len
                && *hash == bytecode_hash
                && *site_pc < before_site_pc
                && livein_numeric_const_specs.is_empty()
                && local_object_identity_specs.is_empty()
                && *variant == OsrMemoVariant::Default
                && compiled
                    .as_ref()
                    .map(|entry| osr_compiled_is_numeric_control_region(entry))
                    .unwrap_or(false)
        },
    )
}

pub(super) fn early_numeric_control_outer_osr_hot(
    memo: &HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
) -> bool {
    early_numeric_control_outer_osr_enabled()
        && osr_memo_has_any_compiled_numeric_control_region(
            memo,
            bytecode_ptr,
            bytecode_len,
            bytecode_hash,
            site_pc,
        )
}

pub(super) fn constant_pool_has_string(
    constants: &rusty_js_bytecode::ConstantsPool,
    needle: &str,
) -> bool {
    constants
        .entries()
        .iter()
        .any(|constant| matches!(constant, Constant::String(s) if s.as_str() == needle))
}

fn frame_has_host_native_speed_shape(frame: &Frame<'_>) -> bool {
    constant_pool_has_string(frame.constants, "writeUInt32BE")
        || (constant_pool_has_string(frame.constants, "parse")
            && constant_pool_has_string(frame.constants, "name"))
        || (constant_pool_has_string(frame.constants, "URLSearchParams")
            && constant_pool_has_string(frame.constants, "toString"))
}

fn frame_has_substr_map_increment_host_native_shape(frame: &Frame<'_>, site_pc: usize) -> bool {
    let bytecode = frame.bytecode;
    let Some(entry_pc) = jump_target_at(bytecode, site_pc, Op::Jump) else {
        return false;
    };
    let end_pc = site_pc + 5;
    if end_pc > bytecode.len() || entry_pc >= site_pc {
        return false;
    }
    callmethod_substr_mapset_runtime_payload_lane_shape_matches(bytecode, entry_pc, end_pc)
}

pub(super) fn early_host_native_outer_osr_hot(
    count: u32,
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    let Some(threshold) = host_native_outer_osr_threshold() else {
        return false;
    };
    count >= threshold
        && (frame_has_host_native_speed_shape(frame)
            || frame_has_substr_map_increment_host_native_shape(frame, site_pc))
}

pub(super) fn nbody_advance_many_outer_backedge_shape(frame: &Frame<'_>, site_pc: usize) -> bool {
    if !matches!(op_at_pc(frame.bytecode, site_pc), Some(Op::Jump))
        || site_pc + 5 > frame.bytecode.len()
    {
        return false;
    }
    let disp = decode_i32(frame.bytecode, site_pc + 1);
    if disp >= 0 {
        return false;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return false;
    }
    let entry_pc = target as usize;
    if entry_pc >= site_pc
        || loop_region_has_nested_backedge(frame.bytecode, entry_pc, site_pc, site_pc)
    {
        return false;
    }

    let mut saw_lt = false;
    let mut saw_exit = false;
    let mut saw_dt_literal = false;
    let mut saw_call2 = false;
    let mut pc = entry_pc;
    while pc < site_pc {
        let Some(op) = frame.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) else {
            return false;
        };
        if pc + 1 + op.operand_size() > frame.bytecode.len() {
            return false;
        }
        match op {
            Op::Lt => saw_lt = true,
            Op::JumpIfFalse => saw_exit = true,
            Op::LocalRelationalJump
                if frame.bytecode.get(pc + 5) == Some(&(Op::Lt as u8))
                    && frame.bytecode.get(pc + 6) == Some(&(Op::JumpIfFalse as u8)) =>
            {
                saw_lt = true;
                saw_exit = true;
            }
            Op::PushConst => {
                let idx = decode_u16(frame.bytecode, pc + 1);
                if matches!(frame.constants.get(idx), Some(Constant::Number(n)) if *n == 0.01) {
                    saw_dt_literal = true;
                }
            }
            Op::PushLiteral => {
                let idx = decode_u16(frame.bytecode, pc + 1);
                if matches!(frame.constants.get_literal(idx as u32), Some(Constant::Number(n)) if *n == 0.01)
                {
                    saw_dt_literal = true;
                }
            }
            Op::Call => {
                saw_call2 |= frame.bytecode.get(pc + 1).copied() == Some(2);
            }
            _ => {}
        }
        let Some(len) = instruction_len_at(frame.bytecode, pc) else {
            return false;
        };
        pc += len;
    }
    saw_lt && saw_exit && saw_dt_literal && saw_call2
}

pub(super) fn row_store_call_accumulate_outer_backedge_shape(
    frame: &Frame<'_>,
    site_pc: usize,
) -> bool {
    if !matches!(op_at_pc(frame.bytecode, site_pc), Some(Op::Jump))
        || site_pc + 5 > frame.bytecode.len()
    {
        return false;
    }
    let disp = decode_i32(frame.bytecode, site_pc + 1);
    if disp >= 0 {
        return false;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return false;
    }
    let entry_pc = target as usize;
    if entry_pc >= site_pc {
        return false;
    }

    let mut saw_outer_length = false;
    let mut saw_outer_exit = false;
    let mut saw_inner_backedge = false;
    let mut saw_dynamic_call2 = false;
    let mut saw_index_write = false;
    let mut pc = entry_pc;
    while pc < site_pc {
        let Some(op) = frame.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) else {
            return false;
        };
        if pc + 1 + op.operand_size() > frame.bytecode.len() {
            return false;
        }
        match op {
            Op::GetArrayLengthDirect => saw_outer_length = true,
            Op::JumpIfFalse => saw_outer_exit = true,
            Op::Call => {
                saw_dynamic_call2 |= frame.bytecode.get(pc + 1).copied() == Some(2);
            }
            Op::SetIndexStrict => saw_index_write = true,
            Op::Jump => {
                if pc != site_pc && pc + 5 <= frame.bytecode.len() {
                    saw_inner_backedge |= decode_i32(frame.bytecode, pc + 1) < 0;
                }
            }
            _ => {}
        }
        let Some(len) = instruction_len_at(frame.bytecode, pc) else {
            return false;
        };
        pc += len;
    }

    saw_outer_length && saw_outer_exit && saw_inner_backedge && saw_dynamic_call2 && saw_index_write
}

pub(super) fn early_nbody_outer_osr_hot(count: u32, frame: &Frame<'_>, site_pc: usize) -> bool {
    let Some(threshold) = nbody_outer_osr_threshold() else {
        return false;
    };
    count >= threshold && nbody_advance_many_outer_backedge_shape(frame, site_pc)
}

pub(super) fn enclosing_loop_regions_for_slice(
    bytecode: &[u8],
    slice_entry_pc: usize,
    slice_end_pc: usize,
    local_count: usize,
) -> Vec<(usize, usize, usize, Vec<usize>)> {
    let mut regions = Vec::new();
    let mut pc = 0;
    while pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            break;
        };
        let operand_size = op.operand_size();
        if pc + 1 + operand_size > bytecode.len() {
            break;
        }
        let is_jump = matches!(
            op,
            Op::Jump | Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfTrueKeep | Op::JumpIfFalseKeep
        );
        if is_jump {
            if let Some((entry_pc, end_pc)) = compute_loop_region(bytecode, pc) {
                if entry_pc <= slice_entry_pc && slice_end_pc <= end_pc && end_pc > slice_end_pc {
                    regions.push((
                        pc,
                        entry_pc,
                        end_pc,
                        super::bytecode_utils::post_loop_direct_load_local_slots(
                            bytecode,
                            end_pc,
                            local_count,
                        ),
                    ));
                }
            }
        }
        pc += 1 + operand_size;
    }
    regions
}

pub(super) fn post_slice_local_use_trace(
    bytecode: &[u8],
    start_pc: usize,
    slots: &[usize],
    max_events: usize,
) -> Vec<String> {
    let mut events = Vec::new();
    let mut pc = start_pc.min(bytecode.len());
    while pc < bytecode.len() && events.len() < max_events {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            break;
        };
        let operand_size = op.operand_size();
        if pc + 1 + operand_size > bytecode.len() {
            break;
        }
        match op {
            Op::LoadLocal
            | Op::LoadArg
            | Op::StoreLocal
            | Op::StoreArg
            | Op::StoreLocalHoistedFunc
            | Op::InitLocal
            | Op::DefineLocal
            | Op::ResetLocalCell => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                if slots.contains(&slot) {
                    events.push(format!("{pc}:{op:?}:{slot}"));
                }
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => {
                let disp = i32::from_le_bytes([
                    bytecode[pc + 1],
                    bytecode[pc + 2],
                    bytecode[pc + 3],
                    bytecode[pc + 4],
                ]);
                let target = (pc as i64 + 5 + i64::from(disp)).max(0);
                events.push(format!("{pc}:{op:?}:target={target}"));
            }
            _ => {}
        }
        pc += 1 + operand_size;
    }
    events
}

pub(super) fn slice_boundary_local_event_trace(
    bytecode: &[u8],
    slice_entry_pc: usize,
    slice_end_pc: usize,
    slots: &[usize],
    max_events: usize,
) -> Vec<String> {
    let mut events = Vec::new();
    let window_start = slice_entry_pc.saturating_sub(48);
    let window_end = (slice_end_pc + 48).min(bytecode.len());
    let mut pc = window_start;
    while pc < window_end && events.len() < max_events {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            break;
        };
        let operand_size = op.operand_size();
        if pc + 1 + operand_size > bytecode.len() {
            break;
        }
        let phase = if pc < slice_entry_pc {
            "pre"
        } else if pc < slice_end_pc {
            "slice"
        } else {
            "post"
        };
        match op {
            Op::LoadLocal
            | Op::StoreLocal
            | Op::StoreLocalHoistedFunc
            | Op::InitLocal
            | Op::DefineLocal
            | Op::ResetLocalCell => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                if slots.contains(&slot) {
                    events.push(format!("{phase}:{pc}:{op:?}:{slot}"));
                }
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => {
                let disp = i32::from_le_bytes([
                    bytecode[pc + 1],
                    bytecode[pc + 2],
                    bytecode[pc + 3],
                    bytecode[pc + 4],
                ]);
                let target = (pc as i64 + 5 + i64::from(disp)).max(0) as usize;
                let relation = if target < pc {
                    "back"
                } else if target > pc {
                    "forward"
                } else {
                    "self"
                };
                let crosses_slice =
                    target < slice_entry_pc || target >= slice_end_pc || pc >= slice_end_pc;
                events.push(format!(
                    "{phase}:{pc}:{op:?}:target={target}:{relation}:crosses_slice={crosses_slice}"
                ));
            }
            _ => {}
        }
        pc += 1 + operand_size;
    }
    events
}

pub(super) fn slice_local_flow_event_trace(
    bytecode: &[u8],
    slice_entry_pc: usize,
    slice_end_pc: usize,
    slots: &[usize],
    max_events: usize,
) -> Vec<String> {
    let mut events = Vec::new();
    let mut pc = slice_entry_pc.min(bytecode.len());
    while pc < slice_end_pc.min(bytecode.len()) && events.len() < max_events {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            break;
        };
        let operand_size = op.operand_size();
        if pc + 1 + operand_size > bytecode.len() {
            break;
        }
        match op {
            Op::LoadLocal
            | Op::StoreLocal
            | Op::StoreLocalHoistedFunc
            | Op::InitLocal
            | Op::DefineLocal
            | Op::ResetLocalCell => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                if slots.contains(&slot) {
                    events.push(format!("{pc}:{op:?}:{slot}"));
                }
            }
            Op::GetIndex
            | Op::SetIndex
            | Op::SetIndexStrict
            | Op::GetProp
            | Op::GetArrayLengthDirect
            | Op::GetPropOnObject
            | Op::GetPropSkipForMethod
            | Op::SetProp
            | Op::SetPropStrict
            | Op::Call
            | Op::TailCall
            | Op::CallMethod
            | Op::CallMethodIcCached => {
                events.push(format!("{pc}:{op:?}"));
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => {
                let disp = i32::from_le_bytes([
                    bytecode[pc + 1],
                    bytecode[pc + 2],
                    bytecode[pc + 3],
                    bytecode[pc + 4],
                ]);
                let target = (pc as i64 + 5 + i64::from(disp)).max(0) as usize;
                events.push(format!("{pc}:{op:?}:target={target}"));
            }
            _ => {}
        }
        pc += 1 + operand_size;
    }
    events
}

pub(super) fn first_write_before_read_slots(
    bytecode: &[u8],
    slice_entry_pc: usize,
    slice_end_pc: usize,
    slots: &[u16],
) -> Vec<u16> {
    let mut out = Vec::new();
    for &wanted in slots {
        let mut pc = slice_entry_pc.min(bytecode.len());
        let mut first_event: Option<Op> = None;
        while pc < slice_end_pc.min(bytecode.len()) {
            let Some(op) = op_from_byte(bytecode[pc]) else {
                break;
            };
            let operand_size = op.operand_size();
            if pc + 1 + operand_size > bytecode.len() {
                break;
            }
            if matches!(
                op,
                Op::LoadLocal
                    | Op::StoreLocal
                    | Op::StoreLocalHoistedFunc
                    | Op::InitLocal
                    | Op::DefineLocal
                    | Op::ResetLocalCell
            ) && decode_u16(bytecode, pc + 1) == wanted
            {
                first_event = Some(op);
                break;
            }
            pc += 1 + operand_size;
        }
        if matches!(
            first_event,
            Some(
                Op::StoreLocal
                    | Op::StoreLocalHoistedFunc
                    | Op::InitLocal
                    | Op::DefineLocal
                    | Op::ResetLocalCell
            )
        ) {
            out.push(wanted);
        }
    }
    out
}

pub(super) fn last_local_flow_event_before_slots(
    bytecode: &[u8],
    before_pc: usize,
    slots: &[u16],
) -> Vec<String> {
    let mut out = Vec::new();
    for &wanted in slots {
        let mut pc = 0;
        let mut last_event: Option<(usize, Op)> = None;
        while pc < before_pc.min(bytecode.len()) {
            let Some(op) = op_from_byte(bytecode[pc]) else {
                break;
            };
            let operand_size = op.operand_size();
            if pc + 1 + operand_size > bytecode.len() {
                break;
            }
            if matches!(
                op,
                Op::LoadLocal
                    | Op::StoreLocal
                    | Op::StoreLocalHoistedFunc
                    | Op::InitLocal
                    | Op::DefineLocal
                    | Op::ResetLocalCell
            ) && decode_u16(bytecode, pc + 1) == wanted
            {
                last_event = Some((pc, op));
            }
            pc += 1 + operand_size;
        }
        match last_event {
            Some((pc, op)) => out.push(format!("{wanted}:{pc}:{op:?}")),
            None => out.push(format!("{wanted}:none")),
        }
    }
    out
}

pub(super) fn osr_memo_key_matches_default_facts(
    key: &OsrMemoKey,
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
    direct_specs: &[DirectCallLeafMemoSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
) -> bool {
    let (
        ptr,
        len,
        hash,
        memo_site_pc,
        memo_direct_specs,
        typed_specs,
        stable_callee_effect_specs,
        livein_numeric_const_specs,
        local_object_identity_specs,
        variant,
    ) = key;
    *ptr == bytecode_ptr
        && *len == bytecode_len
        && *hash == bytecode_hash
        && *memo_site_pc == site_pc
        && memo_direct_specs == direct_specs
        && typed_specs == typed_array_kind_specs
        && stable_callee_effect_specs.is_empty()
        && livein_numeric_const_specs.is_empty()
        && local_object_identity_specs.is_empty()
        && *variant == OsrMemoVariant::Default
}

pub(super) fn osr_gate_trace_enabled() -> bool {
    use std::sync::OnceLock;
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cruft_env_var("CRUFT_LEJIT_OSR_GATE_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn osr_cache_state(frame: &Frame<'_>, site_pc: usize) -> String {
    match frame.osr_cache.get(&site_pc) {
        Some(Some(entry)) => match &entry.invoke_kind {
            OsrInvokeKind::FrameArray => "compiled:frame-array".to_string(),
            OsrInvokeKind::ScalarSingleReturn { .. } => "compiled:scalar-single-return".to_string(),
            OsrInvokeKind::PackedArrayScalarReturn { .. } => {
                "compiled:packed-array-scalar-return".to_string()
            }
            OsrInvokeKind::TypedArrayScalarReturn { .. } => {
                "compiled:typed-array-scalar-return".to_string()
            }
            OsrInvokeKind::GenericMixedScalarReturn { .. } => {
                "compiled:generic-mixed-scalar-return".to_string()
            }
        },
        Some(None) => "bailed".to_string(),
        None => "absent".to_string(),
    }
}

pub(super) fn proto_reads_dynamic_this(proto: &rusty_js_bytecode::FunctionProto) -> bool {
    dynamic_this_fact::reads_dynamic_this(&proto.bytecode)
}

pub(super) fn proto_is_accessor_tearoff(proto: &rusty_js_bytecode::FunctionProto) -> bool {
    proto.display_name.starts_with("get$") || proto.display_name.starts_with("set$")
}

pub(super) fn conditional_add_store_contract_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Result<&'static str, &'static str> {
    if closure.upvalues.len() != 1 {
        return Err("reject:params-upvalues");
    }
    conditional_add_store_contract_for_proto(&closure.proto)
}

pub(super) fn shape_add_body_class_for_closure(
    closure: &crate::value::ClosureInternals,
) -> &'static str {
    let bc = &closure.proto.bytecode;
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) || decode_u16(bc, pc) != 0 {
        return "nonstandard-prefix";
    }
    pc += 2;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        return "nonstandard-arg";
    }

    let first_payload_pc = pc;
    match consume_op(bc, &mut pc) {
        Some(Op::PushI32) => {
            pc += 4;
            if matches!(consume_op(bc, &mut pc), Some(Op::BitAnd))
                && matches!(consume_op(bc, &mut pc), Some(Op::TailCall))
                && bc.get(pc).copied() == Some(1)
            {
                pc += 1;
                if consume_return_tail(bc, pc) {
                    return "direct-tailcall-mask1";
                }
            }
            "pushi32-other"
        }
        Some(Op::Typeof) => {
            if bc[first_payload_pc..].contains(&(Op::StoreUpvalueRaw as u8))
                && bc[first_payload_pc..].contains(&(Op::ReturnUndef as u8))
            {
                "conditional-typeof-add-store"
            } else {
                "typeof-other"
            }
        }
        Some(Op::LoadUpvalue) => "captured-object-or-upvalue-chain",
        Some(Op::GetProp) | Some(Op::SetPropStrict) => "property-chain",
        Some(Op::TailCall) | Some(Op::Call) | Some(Op::TailCallMethod) => "call-chain",
        Some(Op::Add) => "late-add",
        Some(_) => "other-op",
        None => "truncated",
    }
}

pub(super) fn direct_tailcall_wrapper_mask_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<i32> {
    if closure.proto.params != 1 || closure.upvalues.len() != 1 {
        return None;
    }
    let bc = &closure.proto.bytecode;
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) || decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let mask = decode_i32(bc, pc);
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::BitAnd)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::TailCall)) || bc.get(pc).copied() != Some(1) {
        return None;
    }
    pc += 1;
    if !consume_return_tail(bc, pc) {
        return None;
    }
    Some(mask)
}

pub(super) fn packed_read_accumulator_range_guard_passes_parts(
    accumulator: i64,
    induction: i64,
    bound: i64,
    max_delta: i64,
) -> bool {
    const MAX_SAFE_I64: i128 = 9_007_199_254_740_992;
    if bound < induction || max_delta < 0 {
        return false;
    }
    let remaining = (bound - induction) as i128;
    let total_delta = remaining * (max_delta as i128);
    (accumulator as i128) <= MAX_SAFE_I64 - total_delta
}

pub(super) fn positive_lt_trip_count(ind: i64, bound: i64, step: i64) -> Option<i128> {
    if step <= 0 || ind > bound {
        return None;
    }
    let distance = i128::from(bound) - i128::from(ind);
    let step = i128::from(step);
    Some((distance + step - 1) / step)
}

pub(super) fn osr_entry_range_guard_passes_read<F>(
    guard: &rusty_js_jit::translator::OsrEntryRangeGuard,
    read_safe_i64: F,
) -> bool
where
    F: Fn(u16) -> Option<i64>,
{
    const MAX_SAFE_I64: i64 = 9_007_199_254_740_992;
    let Some(accumulator) = read_safe_i64(guard.accumulator_slot) else {
        return false;
    };
    let Some(induction) = read_safe_i64(guard.induction_slot) else {
        return false;
    };
    let bound = if let Some(bound_const) = guard.bound_const {
        bound_const
    } else {
        let Some(bound) = read_safe_i64(guard.bound_slot) else {
            return false;
        };
        bound
    };
    if bound < induction {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(induction, bound, guard.induction_step_const)
    else {
        return false;
    };
    if let Some(max_delta) = guard.positive_delta_max_const {
        if max_delta < 0 || guard.positive_unit_delta != 0 || guard.positive_delta_slot.is_some() {
            return false;
        }
        let total_delta = remaining * (max_delta as i128);
        return (accumulator as i128) <= (MAX_SAFE_I64 as i128) - total_delta;
    }
    if let Some(delta_slot) = guard.positive_delta_slot {
        if guard.positive_unit_delta != 0 {
            return false;
        }
        let Some(delta) = read_safe_i64(delta_slot) else {
            return false;
        };
        let first = delta as i128
            + if guard.positive_delta_pre_increment {
                1
            } else {
                0
            };
        let last = first + remaining - 1;
        let total_delta = remaining * (first + last) / 2;
        (accumulator as i128) <= (MAX_SAFE_I64 as i128) - total_delta
    } else {
        if guard.positive_unit_delta != 1 {
            return false;
        }
        (accumulator as i128) <= (MAX_SAFE_I64 as i128) - remaining
    }
}

pub(super) fn osr_entry_range_guard_passes(
    frame: &Frame,
    guard: &rusty_js_jit::translator::OsrEntryRangeGuard,
) -> bool {
    const MAX_SAFE_I64: i64 = 9_007_199_254_740_992;
    let read_safe_i64 = |slot: u16| -> Option<i64> {
        match frame.read_local(slot as usize) {
            Value::Number(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && n >= -(MAX_SAFE_I64 as f64)
                    && n <= MAX_SAFE_I64 as f64 =>
            {
                Some(n as i64)
            }
            _ => None,
        }
    };
    osr_entry_range_guard_passes_read(guard, read_safe_i64)
}

pub(super) fn osr_entry_range_guard_passes_with_stable_numeric(
    frame: &Frame,
    guard: &rusty_js_jit::translator::OsrEntryRangeGuard,
    stable_numeric_preload_value: impl Fn(usize) -> Option<f64>,
) -> bool {
    const MAX_SAFE_I64: i64 = 9_007_199_254_740_992;
    let read_safe_i64 = |slot: u16| -> Option<i64> {
        match stable_numeric_preload_value(usize::from(slot))
            .map(Value::Number)
            .unwrap_or_else(|| frame.read_local(usize::from(slot)))
        {
            Value::Number(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && n >= -(MAX_SAFE_I64 as f64)
                    && n <= MAX_SAFE_I64 as f64 =>
            {
                Some(n as i64)
            }
            _ => None,
        }
    };
    osr_entry_range_guard_passes_read(guard, read_safe_i64)
}

#[cfg(test)]
pub(super) fn osr_entry_range_guard_passes_locals(
    locals: &[Value],
    guard: &rusty_js_jit::translator::OsrEntryRangeGuard,
) -> bool {
    const MAX_SAFE_I64: i64 = 9_007_199_254_740_992;
    let read_safe_i64 = |slot: u16| -> Option<i64> {
        match locals.get(slot as usize) {
            Some(Value::Number(n))
                if n.is_finite()
                    && n.fract() == 0.0
                    && *n >= -(MAX_SAFE_I64 as f64)
                    && *n <= MAX_SAFE_I64 as f64 =>
            {
                Some(*n as i64)
            }
            _ => None,
        }
    };
    osr_entry_range_guard_passes_read(guard, read_safe_i64)
}

pub(super) fn packed_read_bounded_entry_guard_passes(
    frame: &Frame,
    rt: &Runtime,
    sites: &[rusty_js_jit::translator::PackedReadBoundedIndexSite],
) -> bool {
    use rusty_js_jit::translator::PackedReadIndexMask;

    let read_mask = |mask: PackedReadIndexMask| -> Option<usize> {
        match mask {
            PackedReadIndexMask::I32(mask) if mask >= 0 => Some(mask as usize),
            PackedReadIndexMask::Local(slot) => match frame.read_local(slot as usize) {
                Value::Number(n)
                    if n.is_finite()
                        && n.fract() == 0.0
                        && n >= 0.0
                        && n <= (usize::MAX as f64) =>
                {
                    Some(n as usize)
                }
                _ => None,
            },
            _ => None,
        }
    };

    for site in sites {
        let Some(mask) = read_mask(site.mask) else {
            return false;
        };
        if let Some(index_slot) = site.index_slot_bound {
            match frame.read_local(index_slot as usize) {
                Value::Number(n)
                    if n.is_finite() && n.fract() == 0.0 && n >= 0.0 && n <= mask as f64 => {}
                _ => return false,
            }
        }
        let Value::Object(id) = frame.read_local(site.receiver_slot as usize) else {
            return false;
        };
        let Some(object) = rt.heap.get(id) else {
            return false;
        };
        if !object.array_packed {
            return false;
        }
        if mask >= object.array_store_len() {
            match site.mask {

                PackedReadIndexMask::Local(_) => {
                    let start = object.array_store_len();
                    if !packed_read_oob_absence_guard_passes(rt, id, start, mask) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
    }
    true
}

pub(super) fn publish_direct_call_packed_sum_facts(
    frame: &Frame,
    rt: &Runtime,
    receiver_slots: &[u16],
) -> bool {
    rusty_js_jit::deopt::packed_leaf_clear_facts(receiver_slots);
    for &slot in receiver_slots {
        let Value::Object(id) = frame.read_local(slot as usize) else {
            return false;
        };
        let Some(object) = rt.heap.get(id) else {
            return false;
        };
        if !object.array_packed {
            return false;
        }
        rusty_js_jit::deopt::packed_leaf_set_fact(
            slot,
            object.dense_doubles.as_ptr() as usize,
            object.dense_doubles.len(),
        );
    }
    true
}

pub(super) fn publish_frame_array_packed_metadata_facts(
    frame: &Frame,
    rt: &Runtime,
    receiver_slots: &[u16],
) -> bool {
    rusty_js_jit::deopt::packed_leaf_clear_facts(receiver_slots);
    for &slot in receiver_slots {
        let Value::Object(id) = frame.read_local(slot as usize) else {
            return false;
        };
        let Some(object) = rt.heap.get(id) else {
            return false;
        };
        if object.array_packed {
            rusty_js_jit::deopt::packed_leaf_set_fact(
                slot,
                object.dense_doubles.as_ptr() as usize,
                object.dense_doubles.len(),
            );
            continue;
        }
        if runtime_typed_array_meta_for_runtime(rt, id).is_some() {
            continue;
        }
        return false;
    }
    true
}

fn packed_read_oob_absence_guard_passes(
    rt: &Runtime,
    obj_id: ObjectRef,
    start: usize,
    end: usize,
) -> bool {
    const MAX_OOB_INDEX_SCAN: usize = 4096;

    if rt.indexed_prototype_mutation_epoch() == 0
        && packed_read_primordial_index_chain_clean(rt, obj_id)
    {
        return true;
    }
    if end < start {
        return true;
    }
    let Some(width) = end.checked_sub(start).and_then(|n| n.checked_add(1)) else {
        return false;
    };
    if width > MAX_OOB_INDEX_SCAN {
        return false;
    }
    for index in start..=end {
        let key = index.to_string();
        if prototype_chain_may_resolve_index(rt, obj_id, &key) {
            return false;
        }
    }
    true
}

fn packed_read_primordial_index_chain_clean(rt: &Runtime, obj_id: ObjectRef) -> bool {
    let Some(object) = rt.heap.get(obj_id) else {
        return false;
    };
    let Some(array_proto_id) = object.proto else {
        return false;
    };
    let array_proto_is_realm_primordial = rt.array_prototype == Some(array_proto_id)
        || rt
            .realms
            .iter()
            .any(|realm| realm.array_prototype == Some(array_proto_id));
    if !array_proto_is_realm_primordial {
        return false;
    }
    let Some(array_proto) = rt.heap.get(array_proto_id) else {
        return false;
    };
    let Some(object_proto_id) = array_proto.proto else {
        return false;
    };
    let object_proto_is_realm_primordial = rt.object_prototype == Some(object_proto_id)
        || rt
            .realms
            .iter()
            .any(|realm| realm.object_prototype == Some(object_proto_id));
    if !object_proto_is_realm_primordial {
        return false;
    }
    rt.heap
        .get(object_proto_id)
        .map(|object_proto| object_proto.proto.is_none())
        .unwrap_or(false)
}

pub(super) fn packed_read_i64_local_masks_in_bounds(
    frame: &Frame,
    rt: &Runtime,
    sites: &[rusty_js_jit::translator::PackedReadBoundedIndexSite],
) -> bool {
    use rusty_js_jit::translator::PackedReadIndexMask;

    for site in sites {
        let PackedReadIndexMask::Local(mask_slot) = site.mask else {
            continue;
        };
        let mask = match frame.read_local(mask_slot as usize) {
            Value::Number(n)
                if n.is_finite() && n.fract() == 0.0 && n >= 0.0 && n <= (usize::MAX as f64) =>
            {
                n as usize
            }
            _ => return false,
        };
        let Value::Object(id) = frame.read_local(site.receiver_slot as usize) else {
            return false;
        };
        let Some(object) = rt.heap.get(id) else {
            return false;
        };
        if !object.array_packed || mask >= object.array_store_len() {
            return false;
        }
    }
    true
}

pub(super) fn masked_accumulator_u30_guard_passes(
    frame: &Frame,
    rt: &Runtime,
    guard: &rusty_js_jit::translator::MaskedAccumulatorU30Guard,
) -> bool {
    fn is_u30_number(n: f64) -> bool {
        n.is_finite() && n.fract() == 0.0 && (0.0..=1_073_741_823.0).contains(&n)
    }

    match frame.read_local(guard.accumulator_slot as usize) {
        Value::Number(n) if is_u30_number(n) => {}
        _ => return false,
    }

    for &slot in &guard.receiver_slots {
        let Value::Object(id) = frame.read_local(slot as usize) else {
            return false;
        };
        let Some(object) = rt.heap.get(id) else {
            return false;
        };
        if !object.array_packed || !object.dense_doubles.iter().copied().all(is_u30_number) {
            return false;
        }
    }
    true
}

pub(super) fn packed_read_accumulator_range_guard_passes(
    frame: &Frame,
    rt: &Runtime,
    guard: &rusty_js_jit::translator::PackedReadAccumulatorRangeGuard,
) -> bool {
    const MAX_SAFE_I64: i64 = 9_007_199_254_740_992;
    let read_safe_i64 = |slot: u16| -> Option<i64> {
        match frame.read_local(slot as usize) {
            Value::Number(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && n >= -(MAX_SAFE_I64 as f64)
                    && n <= MAX_SAFE_I64 as f64 =>
            {
                Some(n as i64)
            }
            _ => None,
        }
    };
    let Some(accumulator) = read_safe_i64(guard.accumulator_slot) else {
        return false;
    };
    let Some(induction) = read_safe_i64(guard.induction_slot) else {
        return false;
    };
    let bound = if let Some(bound_const) = guard.bound_const {
        bound_const
    } else {
        let Some(bound) = read_safe_i64(guard.bound_slot) else {
            return false;
        };
        bound
    };
    if bound < induction {
        return false;
    }
    let Value::Object(id) = frame.read_local(guard.receiver_slot as usize) else {
        return false;
    };
    let Some(object) = rt.heap.get(id) else {
        return false;
    };
    if !object.array_packed || !object.array_packed_all_safe_i64 {
        return false;
    }
    let mut max_delta = 0i64;
    for value in object.dense_doubles.iter().copied() {
        if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > MAX_SAFE_I64 as f64
        {
            return false;
        }
        let delta = value as i64;
        if delta > max_delta {
            max_delta = delta;
        }
    }
    packed_read_accumulator_range_guard_passes_parts(accumulator, induction, bound, max_delta)
}

#[cfg(test)]
pub(super) fn masked_index_bound_requirements_pass_locals(
    locals: &[Value],
    requirements: &[rusty_js_jit::translator::PackedReadMaskedIndexBoundRequirement],
) -> bool {
    const MAX_SAFE_I64: i64 = 9_007_199_254_740_992;
    let read_safe_i64 = |slot: u16| -> Option<i64> {
        match locals.get(slot as usize) {
            Some(Value::Number(n))
                if n.is_finite()
                    && n.fract() == 0.0
                    && *n >= -(MAX_SAFE_I64 as f64)
                    && *n <= MAX_SAFE_I64 as f64 =>
            {
                Some(*n as i64)
            }
            _ => None,
        }
    };
    masked_index_bound_requirements_pass_read(requirements, read_safe_i64)
}

pub(super) fn masked_index_bound_requirements_pass_frame(
    frame: &Frame,
    rt: &Runtime,
    requirements: &[rusty_js_jit::translator::PackedReadMaskedIndexBoundRequirement],
) -> bool {
    use rusty_js_jit::translator::PackedReadIndexMask;

    const MAX_SAFE_I64: i64 = 9_007_199_254_740_992;
    let read_safe_i64 = |slot: u16| -> Option<i64> {
        match frame.read_local(slot as usize) {
            Value::Number(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && n >= -(MAX_SAFE_I64 as f64)
                    && n <= MAX_SAFE_I64 as f64 =>
            {
                Some(n as i64)
            }
            _ => None,
        }
    };
    for requirement in requirements {
        let mask = match requirement.mask {
            PackedReadIndexMask::I32(mask) if mask >= 0 => mask as usize,
            PackedReadIndexMask::Local(slot) => match frame.read_local(slot as usize) {
                Value::Number(n)
                    if n.is_finite()
                        && n.fract() == 0.0
                        && n >= 0.0
                        && n <= (usize::MAX as f64) =>
                {
                    n as usize
                }
                _ => return false,
            },
            _ => return false,
        };
        let Value::Object(id) = frame.read_local(requirement.receiver_slot as usize) else {
            return false;
        };
        let Some(object) = rt.heap.get(id) else {
            return false;
        };
        if !object.array_packed || mask >= object.array_store_len() {
            return false;
        }
    }
    masked_index_bound_requirements_pass_read(requirements, read_safe_i64)
}

pub(super) fn osr_remap_rewritten_jump_targets(
    bytecode: &mut [u8],
    pc_map: &[(usize, usize)],
    jump_sites: &[(usize, usize)],
) -> Option<()> {
    for (old_pc, new_pc) in jump_sites {
        let (disp_offset, jump_end): (usize, usize) = match op_at_pc(bytecode, *new_pc) {
            Some(Op::LocalI32PredicateJump | Op::LocalI32PredicateJumpKeep) => (10, 14),
            Some(Op::LocalRelationalJump) => (7, 11),
            Some(Op::LocalI32AddStorePopJump) => (15, 19),
            Some(Op::IncLocalNoResultJump | Op::DecLocalNoResultJump) => (4, 8),
            _ => (1, 5),
        };
        let old_disp = decode_i32(bytecode, new_pc + disp_offset);
        let old_target = ((*old_pc as i32).checked_add(jump_end as i32)?).checked_add(old_disp)?;
        if old_target < 0 {
            return None;
        }
        let old_target = old_target as usize;
        let new_target = osr_rewritten_pc_for_old_pc(pc_map, old_target)?;
        let new_disp = (new_target as i32).checked_sub((*new_pc + jump_end) as i32)?;
        bytecode[new_pc + disp_offset..new_pc + disp_offset + 4]
            .copy_from_slice(&new_disp.to_le_bytes());
        if cruft_env_var("CRUFT_OSR_TRACE").is_ok() && osr_rewrite_jump_remap_trace_allowed() {
            eprintln!(
                "[osr-rewrite-jump-remap] op={:?} old_pc={old_pc} new_pc={new_pc} old_target={old_target} new_target={new_target} disp={new_disp}",
                op_at_pc(bytecode, *new_pc)
            );
        }
    }
    Some(())
}

fn osr_rewrite_jump_remap_trace_allowed() -> bool {

    const MAX_ROWS: usize = 8_192;
    static ROWS: AtomicUsize = AtomicUsize::new(0);

    let row = ROWS.fetch_add(1, Ordering::Relaxed);
    if row < MAX_ROWS {
        return true;
    }
    if row == MAX_ROWS {
        eprintln!(
            "[osr-rewrite-jump-remap] truncated after {MAX_ROWS} rows; further rows suppressed"
        );
    }
    false
}

pub(super) fn osr_remap_rewritten_jump_targets_allow_preexpanded_displacements(
    bytecode: &mut [u8],
    pc_map: &[(usize, usize)],
    jump_sites: &[(usize, usize)],
) -> Option<()> {
    for (old_pc, new_pc) in jump_sites {
        let (disp_offset, jump_end): (usize, usize) = match op_at_pc(bytecode, *new_pc) {
            Some(Op::LocalI32PredicateJump | Op::LocalI32PredicateJumpKeep) => (10, 14),
            Some(Op::LocalRelationalJump) => (7, 11),
            Some(Op::LocalI32AddStorePopJump) => (15, 19),
            Some(Op::IncLocalNoResultJump | Op::DecLocalNoResultJump) => (4, 8),
            _ => (1, 5),
        };
        let old_disp = decode_i32(bytecode, new_pc + disp_offset);
        let old_target = ((*old_pc as i32).checked_add(jump_end as i32)?).checked_add(old_disp)?;
        if old_target < 0 {
            return None;
        }
        let old_target = old_target as usize;
        let new_target = if let Some(new_target) = osr_rewritten_pc_for_old_pc(pc_map, old_target) {
            new_target
        } else {
            let carried_target =
                ((*new_pc as i32).checked_add(jump_end as i32)?).checked_add(old_disp)?;
            if carried_target < 0 {
                return None;
            }
            let carried_target = carried_target as usize;
            if let Some(new_target) = osr_rewritten_pc_for_old_pc(pc_map, carried_target) {
                new_target
            } else if carried_target == bytecode.len()
                || op_at_pc(bytecode, carried_target).is_some()
            {
                carried_target
            } else {
                return None;
            }
        };
        let new_disp = (new_target as i32).checked_sub((*new_pc + jump_end) as i32)?;
        bytecode[new_pc + disp_offset..new_pc + disp_offset + 4]
            .copy_from_slice(&new_disp.to_le_bytes());
    }
    Some(())
}

fn osr_rewritten_pc_for_old_pc(pc_map: &[(usize, usize)], old_pc: usize) -> Option<usize> {
    if let Some(new_pc) = pc_map
        .iter()
        .find_map(|(old, new)| (*old == old_pc).then_some(*new))
    {
        return Some(new_pc);
    }

    pc_map.windows(2).find_map(|window| {
        let (old_start, new_start) = window[0];
        let (old_end, new_end) = window[1];
        (old_start < old_pc && old_pc < old_end && old_end - old_start == new_end - new_start)
            .then_some(new_start + (old_pc - old_start))
    })
}

pub(super) fn osr_retarget_guard_compare_backedge_to_slice_entry(
    mut bytecode: Vec<u8>,
) -> (Vec<u8>, bool) {
    let Some(first_len) = instruction_len_at(&bytecode, 0) else {
        return (bytecode, false);
    };
    let Some(second_len) = instruction_len_at(&bytecode, first_len) else {
        return (bytecode, false);
    };
    let cmp_pc = first_len.saturating_add(second_len);
    let Some(first_op) = bytecode.first().and_then(|b| op_from_byte(*b)) else {
        return (bytecode, false);
    };
    let Some(second_op) = bytecode.get(first_len).and_then(|b| op_from_byte(*b)) else {
        return (bytecode, false);
    };
    let Some(cmp_op) = bytecode.get(cmp_pc).and_then(|b| op_from_byte(*b)) else {
        return (bytecode, false);
    };
    if !osr_guard_operand_op(first_op)
        || !osr_guard_operand_op(second_op)
        || !osr_guard_compare_op(cmp_op)
    {
        return (bytecode, false);
    }

    let mut pc = cmp_pc.saturating_add(1 + cmp_op.operand_size());
    let mut patched = false;
    while pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            return (bytecode, patched);
        };
        let Some(len) = instruction_len_at(&bytecode, pc) else {
            return (bytecode, patched);
        };
        if matches!(op, Op::Jump | Op::JumpIfTrue | Op::JumpIfFalse) && pc + 5 <= bytecode.len() {
            let disp = decode_i32(&bytecode, pc + 1);
            let target = (pc as i32)
                .checked_add(5)
                .and_then(|next| next.checked_add(disp));
            if target == Some(cmp_pc as i32) {
                let new_disp = 0_i32.saturating_sub((pc + 5) as i32);
                bytecode[pc + 1..pc + 5].copy_from_slice(&new_disp.to_le_bytes());
                patched = true;
            }
        }
        pc = pc.saturating_add(len);
    }

    (bytecode, patched)
}

pub(super) fn osr_slice_has_buffer_write_u32be_cached_call(
    bytecode: &[u8],
    constants: &ConstantsPool,
    has_stable_host_object_preload: bool,
) -> bool {
    if !has_stable_host_object_preload {
        return false;
    }
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let Some(op) = bytecode.get(pc).and_then(|b| op_from_byte(*b)) else {
            return false;
        };
        if op == Op::GetPropSkipForMethod {
            if pc + 3 > bytecode.len() {
                return false;
            }
            let prop_idx = decode_u16(bytecode, pc + 1);
            let prop_is_write = matches!(
                constants.get(prop_idx),
                Some(Constant::String(s)) if s.as_str() == "writeUInt32BE"
            );
            if prop_is_write {
                let Some(get_prop_len) = instruction_len_at(bytecode, pc) else {
                    return false;
                };
                let mut scan_pc = pc + get_prop_len;
                let scan_end = bytecode.len().min(scan_pc.saturating_add(64));
                while scan_pc < scan_end {
                    let Some(op) = bytecode.get(scan_pc).and_then(|b| op_from_byte(*b)) else {
                        return false;
                    };
                    if op == Op::CallMethodIcCached {
                        return true;
                    }
                    let Some(len) = instruction_len_at(bytecode, scan_pc) else {
                        return false;
                    };
                    scan_pc += len;
                }
            }
        }
        let Some(len) = instruction_len_at(bytecode, pc) else {
            return false;
        };
        pc += len;
    }
    false
}

pub(super) fn osr_slice_has_local_call0_or_call1(bytecode: &[u8]) -> bool {
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let Some(op) = bytecode.get(pc).and_then(|b| op_from_byte(*b)) else {
            return false;
        };
        if op == Op::LoadLocal {
            if pc + 3 > bytecode.len() {
                return false;
            }
            let Some(load_len) = instruction_len_at(bytecode, pc) else {
                return false;
            };
            let next_pc = pc + load_len;
            if matches!(
                bytecode.get(next_pc).and_then(|b| op_from_byte(*b)),
                Some(Op::Call)
            ) && matches!(bytecode.get(next_pc + 1), Some(0))
            {
                return true;
            }
            if matches!(
                bytecode.get(next_pc).and_then(|b| op_from_byte(*b)),
                Some(Op::LoadLocal)
            ) {
                let Some(arg_len) = instruction_len_at(bytecode, next_pc) else {
                    return false;
                };
                let call_pc = next_pc + arg_len;
                if matches!(
                    bytecode.get(call_pc).and_then(|b| op_from_byte(*b)),
                    Some(Op::Call)
                ) && matches!(bytecode.get(call_pc + 1), Some(1))
                {
                    return true;
                }
            }
        }
        let Some(len) = instruction_len_at(bytecode, pc) else {
            return false;
        };
        pc += len;
    }
    false
}

pub(super) fn osr_slice_has_method_or_dynamic_call(bytecode: &[u8]) -> bool {
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let Some(op) = bytecode.get(pc).and_then(|b| op_from_byte(*b)) else {
            return false;
        };
        if matches!(
            op,
            Op::Call | Op::CallMethod | Op::CallMethodIcCached | Op::TailCall | Op::TailCallMethod
        ) {
            return true;
        }
        let Some(len) = instruction_len_at(bytecode, pc) else {
            return false;
        };
        pc += len;
    }
    false
}

pub(super) fn packed_read_all_safe_i64_fallback_admission_applies(
    rt: &Runtime,
    frame: &Frame<'_>,
    func: &rusty_js_jit::CompiledFn,
) -> bool {
    if func.packed_read_all_safe_i64_slots.is_empty() {
        return false;
    }
    func.packed_read_all_safe_i64_slots
        .iter()
        .copied()
        .all(|slot| match frame.read_local(slot as usize) {
            Value::Object(id) => rt.heap.get(id).map(|o| o.array_packed).unwrap_or(false),
            _ => false,
        })
        && func
            .packed_read_all_safe_i64_slots
            .iter()
            .copied()
            .any(|slot| match frame.read_local(slot as usize) {
                Value::Object(id) => rt
                    .heap
                    .get(id)
                    .map(|o| !o.array_packed_all_safe_i64)
                    .unwrap_or(false),
                _ => false,
            })
}

pub(super) fn compiled_fn_has_packed_read_fallback_guards(func: &rusty_js_jit::CompiledFn) -> bool {
    !func.packed_read_all_safe_i64_slots.is_empty()
        || !func.packed_read_masked_index_bound_requirements.is_empty()
        || !func.masked_accumulator_u30_guards.is_empty()
        || !func.packed_read_accumulator_range_guards.is_empty()
        || !func.osr_entry_range_guards.is_empty()
}

pub(super) fn packed_read_fallback_guard_summary(func: &rusty_js_jit::CompiledFn) -> String {
    format!(
        "all_safe_i64_slots={:?} masked_index_bound_requirements={} masked_accumulator_u30_guards={} accumulator_range_guards={} osr_entry_range_guards={}",
        func.packed_read_all_safe_i64_slots,
        func.packed_read_masked_index_bound_requirements.len(),
        func.masked_accumulator_u30_guards.len(),
        func.packed_read_accumulator_range_guards.len(),
        func.osr_entry_range_guards.len(),
    )
}

pub(super) fn osr_entry_has_packed_read_fallback_guards(entry: &OsrCompiled) -> bool {
    compiled_fn_has_packed_read_fallback_guards(&entry.func)
}

fn osr_guard_operand_op(op: Op) -> bool {
    matches!(
        op,
        Op::LoadLocal
            | Op::LoadArg
            | Op::PushI32
            | Op::PushConst
            | Op::PushConst32
            | Op::PushTrue
            | Op::PushFalse
    )
}

fn osr_guard_compare_op(op: Op) -> bool {
    matches!(
        op,
        Op::Lt
            | Op::Le
            | Op::Gt
            | Op::Ge
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::LtI64
            | Op::LeI64
            | Op::GtI64
            | Op::GeI64
            | Op::EqI64
            | Op::NeI64
    )
}

pub(super) fn masked_index_bound_requirements_pass_read<F>(
    requirements: &[rusty_js_jit::translator::PackedReadMaskedIndexBoundRequirement],
    read_safe_i64: F,
) -> bool
where
    F: Fn(u16) -> Option<i64> + Copy,
{
    use rusty_js_jit::translator::{PackedReadAffineUpperBound, PackedReadMaskedIndexGuardOp};

    const MAX_SAFE_I64: i128 = 9_007_199_254_740_992;

    let read_exclusive_upper = |bound: &PackedReadAffineUpperBound| -> Option<i128> {
        match *bound {
            PackedReadAffineUpperBound::Constant(bound) if bound >= 0 => Some(bound as i128),
            PackedReadAffineUpperBound::LocalMinusI32 { slot, subtrahend } if subtrahend >= 0 => {
                Some((read_safe_i64(slot)? as i128) - (subtrahend as i128))
            }
            PackedReadAffineUpperBound::TypedArrayLength { .. } => None,
            _ => None,
        }
    };

    for requirement in requirements {
        if requirement.guard_sites.is_empty() || requirement.operand_slots.is_empty() {
            return false;
        }
        let mut operand_maxima: Vec<i128> = Vec::new();
        for &slot in &requirement.operand_slots {
            let Some(value) = read_safe_i64(slot) else {
                return false;
            };
            if value < 0 {
                return false;
            }
            let Some(bound) = requirement
                .operand_bounds
                .iter()
                .find(|bound| bound.operand_slot == slot)
            else {
                return false;
            };
            let Some(exclusive_upper) = read_exclusive_upper(&bound.exclusive_upper_bound) else {
                return false;
            };
            if exclusive_upper <= 0 || (value as i128) > exclusive_upper {
                return false;
            }
            operand_maxima.push(exclusive_upper - 1);
        }

        for guard_site in &requirement.guard_sites {
            let guard_operand_slots = if guard_site.operand_slots.is_empty() {
                &requirement.operand_slots
            } else {
                &guard_site.operand_slots
            };
            let guard_operand_maxima = guard_operand_slots
                .iter()
                .map(|slot| {
                    requirement
                        .operand_slots
                        .iter()
                        .position(|operand_slot| operand_slot == slot)
                        .map(|index| operand_maxima[index])
                })
                .collect::<Option<Vec<_>>>();
            let Some(guard_operand_maxima) = guard_operand_maxima else {
                return false;
            };
            let worst_case = match guard_site.op {
                PackedReadMaskedIndexGuardOp::Add => guard_operand_maxima
                    .iter()
                    .try_fold(0i128, |acc, max| acc.checked_add(*max)),
                PackedReadMaskedIndexGuardOp::Sub => {
                    guard_operand_maxima.iter().copied().max().or(Some(0))
                }
                PackedReadMaskedIndexGuardOp::Mul => guard_operand_maxima
                    .iter()
                    .try_fold(1i128, |acc, max| acc.checked_mul(*max)),
                PackedReadMaskedIndexGuardOp::Xor => Some(i32::MAX as i128),
            };
            let Some(worst_case) = worst_case else {
                return false;
            };
            if worst_case.abs() > MAX_SAFE_I64 {
                return false;
            }
        }
    }
    true
}

pub(super) fn argc3_tailcall_wrapper_mask_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<i32> {
    if closure.proto.params != 1 || closure.upvalues.len() != 1 {
        return None;
    }
    if closure.proto.rest_param_slot.is_some() || closure.proto.arguments_slot.is_some() {
        return None;
    }
    let bc = &closure.proto.bytecode;
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) || decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 1 {
        return None;
    }
    pc += 4;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) {
        return None;
    }
    let mask = decode_i32(bc, pc);
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::BitAnd)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 3 {
        return None;
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::TailCall)) || bc.get(pc).copied() != Some(3) {
        return None;
    }
    pc += 1;
    if !consume_return_tail(bc, pc) {
        return None;
    }
    Some(mask)
}

pub(super) fn conditional_add_store_contract_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Result<&'static str, &'static str> {
    if proto.params != 1 || proto.upvalues.len() != 1 {
        return Err("reject:params-upvalues");
    }
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) || decode_u16(bc, pc) != 0 {
        return Err("reject:load-upvalue");
    }
    pc += 2;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        return Err("reject:load-arg");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Typeof)) {
        return Err("reject:typeof");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushConst)) {
        return Err("reject:pushconst-number");
    }
    let number_const = decode_u16(bc, pc);
    pc += 2;
    if proto_const_string(proto, number_const) != Some("number") {
        return Err("reject:number-constant");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StrictEq)) {
        return Err("reject:strict-eq");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return Err("reject:jump-if-false");
    }
    let first_else = decode_i32(bc, pc);
    pc += 4;
    if first_else != 8 {
        return Err("reject:first-branch-offset");
    }
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        return Err("reject:number-arm-load-arg");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Jump)) {
        return Err("reject:number-arm-jump");
    }
    let join = decode_i32(bc, pc);
    pc += 4;
    if join != 23 {
        return Err("reject:number-arm-join-offset");
    }
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        return Err("reject:truthy-test-load-arg");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::JumpIfFalse)) {
        return Err("reject:truthy-jump-if-false");
    }
    let falsy = decode_i32(bc, pc);
    pc += 4;
    if falsy != 10 {
        return Err("reject:truthy-branch-offset");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 1 {
        return Err("reject:truthy-one");
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Jump)) {
        return Err("reject:truthy-join");
    }
    let truthy_join = decode_i32(bc, pc);
    pc += 4;
    if truthy_join != 5 {
        return Err("reject:truthy-join-offset");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::PushI32)) || decode_i32(bc, pc) != 0 {
        return Err("reject:falsy-zero");
    }
    pc += 4;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        return Err("reject:add");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return Err("reject:dup");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::StoreUpvalueRaw)) || decode_u16(bc, pc) != 0 {
        return Err("reject:store-upvalue-raw");
    }
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return Err("reject:pop");
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::ReturnUndef)) || pc != bc.len() {
        return Err("reject:return-undef");
    }
    Ok("typeof-number-or-truthy-one-zero;captured-add-store;return=undefined")
}

pub(super) fn direct_tailcall_target_contract_for_closure(
    closure: &crate::value::ClosureInternals,
) -> &'static str {
    if closure.proto.params != 1 || closure.upvalues.len() != 1 {
        return "reject:params-upvalues";
    }
    if closure.proto.is_class_constructor
        || closure.proto.is_async
        || closure.proto.is_generator
        || proto_is_accessor_tearoff(closure.proto.as_ref())
        || proto_reads_dynamic_this(closure.proto.as_ref())
        || closure.jit_disabled.get()
    {
        return "reject:target-ineligible";
    }
    let bc = &closure.proto.bytecode;
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) || decode_u16(bc, pc) != 0 {
        return "reject:load-upvalue";
    }
    pc += 2;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        return "reject:load-arg";
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        return "reject:add";
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return "reject:dup";
    }
    match consume_op(bc, &mut pc) {
        Some(Op::StoreUpvalueRaw | Op::StoreUpvalue) if decode_u16(bc, pc) == 0 => {
            pc += 2;
        }
        _ => return "reject:store-upvalue",
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return "reject:pop";
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::ReturnUndef)) || pc != bc.len() {
        return "reject:return";
    }
    "arg0:number-compatible;body=captured-add-store;return=undefined"
}

pub(super) fn direct_tailcall_target_argc3_contract_for_closure(
    closure: &crate::value::ClosureInternals,
) -> &'static str {
    if closure.proto.params != 3 || closure.upvalues.len() != 1 {
        return "reject:params-upvalues";
    }
    if closure.proto.is_class_constructor
        || closure.proto.is_async
        || closure.proto.is_generator
        || proto_is_accessor_tearoff(closure.proto.as_ref())
        || proto_reads_dynamic_this(closure.proto.as_ref())
        || closure.jit_disabled.get()
    {
        return "reject:target-ineligible";
    }
    if direct_tailcall_target_argc3_cell_for_closure(closure).is_some() {
        return "args0-1-2:number-compatible;body=captured-add3-store;return=undefined";
    }
    "reject:body-shape"
}

pub(super) fn direct_tailcall_target_argc3_cell_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<i64> {
    if closure.proto.params != 3 || closure.upvalues.len() != 1 {
        return None;
    }
    let bc = &closure.proto.bytecode;
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) || decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !consume_load_arg_or_local(bc, &mut pc, 0) {
        return None;
    }
    if !consume_load_arg_or_local(bc, &mut pc, 1) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        return None;
    }
    if !consume_load_arg_or_local(bc, &mut pc, 2) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::StoreUpvalueRaw | Op::StoreUpvalue) if decode_u16(bc, pc) == 0 => {
            pc += 2;
        }
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::ReturnUndef)) || pc != bc.len() {
        return None;
    }
    Some(std::rc::Rc::as_ptr(&closure.upvalues[0]) as i64)
}

pub(super) fn direct_tailcall_target_void_leaf_cell_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<i64> {
    if closure.proto.params != 1 || closure.upvalues.len() != 1 {
        return None;
    }
    if closure.proto.is_class_constructor
        || closure.proto.is_async
        || closure.proto.is_generator
        || proto_is_accessor_tearoff(closure.proto.as_ref())
        || proto_reads_dynamic_this(closure.proto.as_ref())
        || closure.jit_disabled.get()
    {
        return None;
    }
    let bc = &closure.proto.bytecode;
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::LoadUpvalue)) || decode_u16(bc, pc) != 0 {
        return None;
    }
    pc += 2;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        return None;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::StoreUpvalueRaw | Op::StoreUpvalue) if decode_u16(bc, pc) == 0 => {
            pc += 2;
        }
        _ => return None,
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::ReturnUndef)) || pc != bc.len() {
        return None;
    }
    Some(std::rc::Rc::as_ptr(&closure.upvalues[0]) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_bytecode::op::{decode_i32, encode_i32, encode_op, encode_u16, encode_u8, Op};

    #[test]
    fn string_checksum_shape_depends_on_constants_not_just_bytecode() {
        let mut with_names = rusty_js_bytecode::ConstantsPool::new();
        with_names.intern(Constant::String("charCodeAt".into()));
        with_names.intern(Constant::String("length".into()));
        let without_names = rusty_js_bytecode::ConstantsPool::new();
        let mut bytes = Vec::new();
        encode_op(&mut bytes, Op::CallMethod);
        encode_u8(&mut bytes, 1);
        encode_op(&mut bytes, Op::Mul);
        encode_op(&mut bytes, Op::Add);
        encode_op(&mut bytes, Op::UShr);
        assert!(loop_region_has_string_checksum_shape(
            &bytes,
            &with_names,
            0,
            bytes.len()
        ));
        assert!(!loop_region_has_string_checksum_shape(
            &bytes,
            &without_names,
            0,
            bytes.len()
        ));
    }

    #[test]
    fn synthetic_static_shape_cache_key_does_not_track_constants() {
        let mut module = rusty_js_bytecode::compile_module("").expect("compile module");
        module
            .constants
            .intern(Constant::String("charCodeAt".into()));
        module.constants.intern(Constant::String("length".into()));
        let mut bytes = Vec::new();
        encode_op(&mut bytes, Op::CallMethod);
        encode_u8(&mut bytes, 1);
        encode_op(&mut bytes, Op::Mul);
        encode_op(&mut bytes, Op::Add);
        encode_op(&mut bytes, Op::UShr);
        let site = bytes.len();
        encode_op(&mut bytes, Op::Jump);
        encode_i32(&mut bytes, -((site + 5) as i32));
        module.bytecode = bytes;
        let rt = Runtime::new();
        let ptr = module.bytecode.as_ptr() as usize;
        let len = module.bytecode.len();
        let hash = runtime_ic_bytecode_hash(&module.bytecode);
        {
            let frame = Frame::new_module(&module);
            let first = osr_early_static_shape_facts(&rt, &frame, ptr, len, hash, site);
            assert!(first.string_checksum);
        }
        module.constants = rusty_js_bytecode::ConstantsPool::new();
        let frame = Frame::new_module(&module);
        assert_eq!(frame.bytecode.as_ptr() as usize, ptr);
        let stale = osr_early_static_shape_facts(&rt, &frame, ptr, len, hash, site);
        let (entry, end) = compute_loop_region(frame.bytecode, site).expect("loop region");
        assert!(stale.string_checksum);
        assert!(!loop_region_has_string_checksum_shape(
            frame.bytecode,
            frame.constants,
            entry,
            end
        ));

        let reverse_rt = Runtime::new();
        assert!(
            !osr_early_static_shape_facts(&reverse_rt, &frame, ptr, len, hash, site)
                .string_checksum
        );
        module
            .constants
            .intern(Constant::String("charCodeAt".into()));
        module.constants.intern(Constant::String("length".into()));
        let frame = Frame::new_module(&module);
        assert!(
            !osr_early_static_shape_facts(&reverse_rt, &frame, ptr, len, hash, site)
                .string_checksum
        );
        assert!(loop_region_has_string_checksum_shape(
            frame.bytecode,
            frame.constants,
            entry,
            end
        ));
    }

    #[test]
    fn synthetic_static_shape_cache_key_does_not_track_nbody_numeric_constant() {
        let mut module = rusty_js_bytecode::compile_module("").expect("compile module");
        let idx = module.constants.intern(Constant::Number(0.01));
        let mut bytes = Vec::new();
        encode_op(&mut bytes, Op::Lt);
        encode_op(&mut bytes, Op::JumpIfFalse);
        encode_i32(&mut bytes, 0);
        encode_op(&mut bytes, Op::PushConst);
        encode_u16(&mut bytes, idx);
        encode_op(&mut bytes, Op::Call);
        encode_u8(&mut bytes, 2);
        let site = bytes.len();
        encode_op(&mut bytes, Op::Jump);
        encode_i32(&mut bytes, -((site + 5) as i32));
        module.bytecode = bytes;
        let ptr = module.bytecode.as_ptr() as usize;
        let len = module.bytecode.len();
        let hash = runtime_ic_bytecode_hash(&module.bytecode);
        let rt = Runtime::new();
        {
            let frame = Frame::new_module(&module);
            assert!(nbody_advance_many_outer_backedge_shape(&frame, site));
            assert!(osr_early_static_shape_facts(&rt, &frame, ptr, len, hash, site).nbody_outer);
        }
        module.constants = rusty_js_bytecode::ConstantsPool::new();
        let frame = Frame::new_module(&module);
        assert!(!nbody_advance_many_outer_backedge_shape(&frame, site));
        assert!(osr_early_static_shape_facts(&rt, &frame, ptr, len, hash, site).nbody_outer);

        let reverse_rt = Runtime::new();
        assert!(
            !osr_early_static_shape_facts(&reverse_rt, &frame, ptr, len, hash, site).nbody_outer
        );
        let mut restored = rusty_js_bytecode::ConstantsPool::new();
        for _ in 0..idx {
            restored.intern(Constant::Number(-1.0 - restored.len() as f64));
        }
        assert_eq!(restored.intern(Constant::Number(0.01)), idx);
        module.constants = restored;
        let frame = Frame::new_module(&module);
        assert!(nbody_advance_many_outer_backedge_shape(&frame, site));
        assert!(
            !osr_early_static_shape_facts(&reverse_rt, &frame, ptr, len, hash, site).nbody_outer
        );
    }

    #[test]
    fn ti64_ext11_osr_entry_range_guard_accepts_safe_remaining_trip_count() {
        let guard = rusty_js_jit::translator::OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: None,
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        };
        let locals = vec![
            Value::Number(100.0),
            Value::Undefined,
            Value::Undefined,
            Value::Number(10.0),
            Value::Number(20.0),
        ];
        assert!(osr_entry_range_guard_passes_locals(&locals, &guard));
    }

    #[test]
    fn ti64_ext11_osr_entry_range_guard_rejects_overflowing_remaining_trip_count() {
        let guard = rusty_js_jit::translator::OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: None,
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        };
        let locals = vec![
            Value::Number(10.0),
            Value::Undefined,
            Value::Undefined,
            Value::Number(9_007_199_254_740_990.0),
            Value::Number(0.0),
        ];
        assert!(!osr_entry_range_guard_passes_locals(&locals, &guard));
    }

    #[test]
    fn ti64_ext15_osr_entry_range_guard_accepts_triangular_remaining_trip_count() {
        let guard = rusty_js_jit::translator::OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: None,
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 0,
            positive_delta_max_const: None,
            positive_delta_slot: Some(4),
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        };
        let locals = vec![
            Value::Number(100.0),
            Value::Undefined,
            Value::Undefined,
            Value::Number(10.0),
            Value::Number(20.0),
        ];
        assert!(osr_entry_range_guard_passes_locals(&locals, &guard));
    }

    #[test]
    fn ti64_ext15_osr_entry_range_guard_rejects_overflowing_triangular_delta() {
        let guard = rusty_js_jit::translator::OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: None,
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 0,
            positive_delta_max_const: None,
            positive_delta_slot: Some(4),
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        };
        let locals = vec![
            Value::Number(10_000_000.0),
            Value::Undefined,
            Value::Undefined,
            Value::Number(9_007_199_254_740_000.0),
            Value::Number(0.0),
        ];
        assert!(!osr_entry_range_guard_passes_locals(&locals, &guard));
    }

    #[test]
    fn ti64_ext16_osr_entry_range_guard_accepts_const_bound_remaining_trip_count() {
        let guard = rusty_js_jit::translator::OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: Some(30),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        };
        let locals = vec![
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Number(10.0),
            Value::Number(20.0),
        ];
        assert!(osr_entry_range_guard_passes_locals(&locals, &guard));
    }

    #[test]
    fn ti64_ext16_osr_entry_range_guard_rejects_overflowing_const_bound_remaining_trip_count() {
        let guard = rusty_js_jit::translator::OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: Some(30),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 1,
            positive_delta_max_const: None,
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        };
        let locals = vec![
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Number(9_007_199_254_740_990.0),
            Value::Number(20.0),
        ];
        assert!(!osr_entry_range_guard_passes_locals(&locals, &guard));
    }

    #[test]
    fn ti64_ext17_osr_entry_range_guard_accepts_bounded_delta_remaining_trip_count() {
        let guard = rusty_js_jit::translator::OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: Some(30),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 0,
            positive_delta_max_const: Some(34),
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        };
        let locals = vec![
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Number(10.0),
            Value::Number(20.0),
        ];
        assert!(osr_entry_range_guard_passes_locals(&locals, &guard));
    }

    #[test]
    fn ti64_ext17_osr_entry_range_guard_rejects_overflowing_bounded_delta() {
        let guard = rusty_js_jit::translator::OsrEntryRangeGuard {
            accumulator_slot: 3,
            induction_slot: 4,
            bound_slot: 0,
            bound_const: Some(30),
            induction_step_const: 1,
            add_site_index: 6,
            positive_unit_delta: 0,
            positive_delta_max_const: Some(34),
            positive_delta_slot: None,
            positive_delta_pre_increment: false,
            requires_i32_no_wrap: false,
        };
        let locals = vec![
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Number(9_007_199_254_740_700.0),
            Value::Number(20.0),
        ];
        assert!(!osr_entry_range_guard_passes_locals(&locals, &guard));
    }

    #[test]
    fn packed_read_accumulator_range_accepts_safe_remaining_delta() {
        assert!(packed_read_accumulator_range_guard_passes_parts(
            502, 100, 7_000_000, 9
        ));
    }

    #[test]
    fn packed_read_accumulator_range_rejects_overflowing_remaining_delta() {
        assert!(!packed_read_accumulator_range_guard_passes_parts(
            9_007_199_254_740_000,
            0,
            1000,
            1000,
        ));
    }

    #[test]
    fn r211_masked_index_bound_requirement_accepts_bounded_add() {
        use rusty_js_jit::translator::{
            PackedReadAffineUpperBound, PackedReadIndexMask, PackedReadMaskedIndexBoundRequirement,
            PackedReadMaskedIndexGuardOp, PackedReadMaskedIndexGuardSite,
            PackedReadMaskedIndexOperandBound,
        };

        let req = PackedReadMaskedIndexBoundRequirement {
            read_site_index: 9,
            receiver_slot: 0,
            mask: PackedReadIndexMask::Local(3),
            guard_site_indices: vec![4],
            guard_sites: vec![PackedReadMaskedIndexGuardSite {
                site_index: 4,
                op: PackedReadMaskedIndexGuardOp::Add,
                operand_slots: vec![1, 2],
            }],
            operand_slots: vec![1, 2],
            operand_bounds: vec![
                PackedReadMaskedIndexOperandBound {
                    operand_slot: 1,
                    exclusive_upper_bound: PackedReadAffineUpperBound::Constant(1024),
                },
                PackedReadMaskedIndexOperandBound {
                    operand_slot: 2,
                    exclusive_upper_bound: PackedReadAffineUpperBound::LocalMinusI32 {
                        slot: 4,
                        subtrahend: 0,
                    },
                },
            ],
        };
        let locals = vec![
            Value::Undefined,
            Value::Number(100.0),
            Value::Number(20.0),
            Value::Number(1023.0),
            Value::Number(20000.0),
        ];

        assert!(masked_index_bound_requirements_pass_locals(&locals, &[req]));
    }

    #[test]
    fn r212_masked_index_bound_requirement_uses_per_guard_operands() {
        use rusty_js_jit::translator::{
            PackedReadAffineUpperBound, PackedReadIndexMask, PackedReadMaskedIndexBoundRequirement,
            PackedReadMaskedIndexGuardOp, PackedReadMaskedIndexGuardSite,
            PackedReadMaskedIndexOperandBound,
        };

        let req = PackedReadMaskedIndexBoundRequirement {
            read_site_index: 9,
            receiver_slot: 0,
            mask: PackedReadIndexMask::Local(3),
            guard_site_indices: vec![4, 6],
            guard_sites: vec![
                PackedReadMaskedIndexGuardSite {
                    site_index: 4,
                    op: PackedReadMaskedIndexGuardOp::Add,
                    operand_slots: vec![1],
                },
                PackedReadMaskedIndexGuardSite {
                    site_index: 6,
                    op: PackedReadMaskedIndexGuardOp::Add,
                    operand_slots: vec![2],
                },
            ],
            operand_slots: vec![1, 2],
            operand_bounds: vec![
                PackedReadMaskedIndexOperandBound {
                    operand_slot: 1,
                    exclusive_upper_bound: PackedReadAffineUpperBound::LocalMinusI32 {
                        slot: 4,
                        subtrahend: 0,
                    },
                },
                PackedReadMaskedIndexOperandBound {
                    operand_slot: 2,
                    exclusive_upper_bound: PackedReadAffineUpperBound::LocalMinusI32 {
                        slot: 5,
                        subtrahend: 0,
                    },
                },
            ],
        };
        let locals = vec![
            Value::Undefined,
            Value::Number(100.0),
            Value::Number(20.0),
            Value::Number(1023.0),
            Value::Number(5_000_000_000_000_000.0),
            Value::Number(5_000_000_000_000_000.0),
        ];

        assert!(masked_index_bound_requirements_pass_locals(&locals, &[req]));
    }

    #[test]
    fn r219_masked_index_bound_requirement_accepts_bounded_xor() {
        use rusty_js_jit::translator::{
            PackedReadAffineUpperBound, PackedReadIndexMask, PackedReadMaskedIndexBoundRequirement,
            PackedReadMaskedIndexGuardOp, PackedReadMaskedIndexGuardSite,
            PackedReadMaskedIndexOperandBound,
        };

        let req = PackedReadMaskedIndexBoundRequirement {
            read_site_index: 9,
            receiver_slot: 0,
            mask: PackedReadIndexMask::Local(3),
            guard_site_indices: vec![4],
            guard_sites: vec![PackedReadMaskedIndexGuardSite {
                site_index: 4,
                op: PackedReadMaskedIndexGuardOp::Xor,
                operand_slots: vec![1],
            }],
            operand_slots: vec![1],
            operand_bounds: vec![PackedReadMaskedIndexOperandBound {
                operand_slot: 1,
                exclusive_upper_bound: PackedReadAffineUpperBound::Constant(1024),
            }],
        };
        let locals = vec![
            Value::Undefined,
            Value::Number(100.0),
            Value::Undefined,
            Value::Number(1023.0),
        ];

        assert!(masked_index_bound_requirements_pass_locals(&locals, &[req]));
    }

    #[test]
    fn r211_masked_index_bound_requirement_rejects_missing_operand_bound() {
        use rusty_js_jit::translator::{
            PackedReadIndexMask, PackedReadMaskedIndexBoundRequirement,
            PackedReadMaskedIndexGuardOp, PackedReadMaskedIndexGuardSite,
        };

        let req = PackedReadMaskedIndexBoundRequirement {
            read_site_index: 9,
            receiver_slot: 0,
            mask: PackedReadIndexMask::Local(3),
            guard_site_indices: vec![4],
            guard_sites: vec![PackedReadMaskedIndexGuardSite {
                site_index: 4,
                op: PackedReadMaskedIndexGuardOp::Add,
                operand_slots: vec![1, 2],
            }],
            operand_slots: vec![1, 2],
            operand_bounds: Vec::new(),
        };
        let locals = vec![
            Value::Undefined,
            Value::Number(100.0),
            Value::Number(20.0),
            Value::Number(1023.0),
        ];

        assert!(!masked_index_bound_requirements_pass_locals(
            &locals,
            &[req]
        ));
    }

    #[test]
    fn r211_masked_index_bound_requirement_rejects_overflowing_mul() {
        use rusty_js_jit::translator::{
            PackedReadAffineUpperBound, PackedReadIndexMask, PackedReadMaskedIndexBoundRequirement,
            PackedReadMaskedIndexGuardOp, PackedReadMaskedIndexGuardSite,
            PackedReadMaskedIndexOperandBound,
        };

        let req = PackedReadMaskedIndexBoundRequirement {
            read_site_index: 9,
            receiver_slot: 0,
            mask: PackedReadIndexMask::Local(3),
            guard_site_indices: vec![4],
            guard_sites: vec![PackedReadMaskedIndexGuardSite {
                site_index: 4,
                op: PackedReadMaskedIndexGuardOp::Mul,
                operand_slots: vec![1, 2],
            }],
            operand_slots: vec![1, 2],
            operand_bounds: vec![
                PackedReadMaskedIndexOperandBound {
                    operand_slot: 1,
                    exclusive_upper_bound: PackedReadAffineUpperBound::LocalMinusI32 {
                        slot: 4,
                        subtrahend: 0,
                    },
                },
                PackedReadMaskedIndexOperandBound {
                    operand_slot: 2,
                    exclusive_upper_bound: PackedReadAffineUpperBound::LocalMinusI32 {
                        slot: 5,
                        subtrahend: 0,
                    },
                },
            ],
        };
        let locals = vec![
            Value::Undefined,
            Value::Number(10.0),
            Value::Number(20.0),
            Value::Number(1023.0),
            Value::Number(4_000_000_000.0),
            Value::Number(4_000_000_000.0),
        ];

        assert!(!masked_index_bound_requirements_pass_locals(
            &locals,
            &[req]
        ));
    }

    #[test]
    fn osr_local_callback_call_shape_recognizes_call0_and_call1() {
        let mut call1 = Vec::new();
        encode_op(&mut call1, Op::LoadLocal);
        encode_u16(&mut call1, 6);
        encode_op(&mut call1, Op::LoadLocal);
        encode_u16(&mut call1, 3);
        encode_op(&mut call1, Op::Call);
        encode_u8(&mut call1, 1);

        assert!(osr_slice_has_local_call0_or_call1(&call1));

        let mut call0 = Vec::new();
        encode_op(&mut call0, Op::LoadLocal);
        encode_u16(&mut call0, 6);
        encode_op(&mut call0, Op::Call);
        encode_u8(&mut call0, 0);
        assert!(osr_slice_has_local_call0_or_call1(&call0));

        let mut call2 = call1.clone();
        let argc = call2.len() - 1;
        call2[argc] = 2;
        assert!(!osr_slice_has_local_call0_or_call1(&call2));
    }

    #[test]
    fn osr_guard_compare_backedge_retarget_replays_guard_operands() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 4);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 0);
        let cmp_pc = bc.len();
        encode_op(&mut bc, Op::Lt);
        encode_op(&mut bc, Op::JumpIfFalse);
        encode_i32(&mut bc, 12);
        encode_op(&mut bc, Op::PushI32);
        encode_i32(&mut bc, 1);
        let jump_pc = bc.len();
        encode_op(&mut bc, Op::Jump);
        let old_disp = (cmp_pc as i32) - ((jump_pc + 5) as i32);
        encode_i32(&mut bc, old_disp);
        encode_op(&mut bc, Op::ReturnUndef);

        let (patched, changed) = osr_retarget_guard_compare_backedge_to_slice_entry(bc);
        assert!(changed, "guard-compare backedge should be retargeted");
        let new_disp = decode_i32(&patched, jump_pc + 1);
        assert_eq!(
            (jump_pc as i32) + 5 + new_disp,
            0,
            "backedge should replay the guard operand loads from slice entry"
        );
    }

    #[test]
    fn osr_rewritten_jump_targets_follow_inserted_preload_bytes() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::JumpIfFalse);
        encode_i32(&mut bc, 3);
        encode_op(&mut bc, Op::LoadUpvalue);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::InitLocal);
        encode_u16(&mut bc, 8);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 8);
        encode_op(&mut bc, Op::ReturnUndef);

        let pc_map = vec![(0, 0), (5, 5), (8, 14), (14, 14)];
        let jump_sites = vec![(0, 0)];

        osr_remap_rewritten_jump_targets(&mut bc, &pc_map, &jump_sites)
            .expect("jump target should remap across inserted preload bytes");
        let new_disp = decode_i32(&bc, 1);
        assert_eq!(
            new_disp, 9,
            "jump should target the old ReturnUndef at its rewritten pc"
        );
    }

    #[test]
    fn osr_rewritten_pc_maps_preserved_carrier_interior_only_when_width_is_stable() {
        let preserved_carrier_map = vec![(193, 217), (212, 236)];
        assert_eq!(
            osr_rewritten_pc_for_old_pc(&preserved_carrier_map, 211),
            Some(235),
            "an inner branch entry remains valid when its carrier kept the same width"
        );

        let widened_preload_map = vec![(49, 49), (52, 58)];
        assert_eq!(
            osr_rewritten_pc_for_old_pc(&widened_preload_map, 50),
            None,
            "a target inside an expanded preload must not be synthesized"
        );
    }

    #[test]
    fn osr_rewritten_fused_carrier_target_follows_inserted_preload_bytes() {
        let original_carrier_pc = 5usize;
        let rewritten_carrier_pc = 8usize;
        let mut bc = vec![Op::Nop as u8; rewritten_carrier_pc];
        encode_op(&mut bc, Op::LocalI32AddStorePopJump);
        encode_u16(&mut bc, 0);
        encode_i32(&mut bc, 1);
        encode_u16(&mut bc, 0);
        bc.extend_from_slice(&[0; 5]);
        encode_op(&mut bc, Op::Jump);
        encode_i32(&mut bc, -19);

        let pc_map = vec![(original_carrier_pc, rewritten_carrier_pc)];
        let jump_sites = vec![(original_carrier_pc, rewritten_carrier_pc)];

        osr_remap_rewritten_jump_targets(&mut bc, &pc_map, &jump_sites)
            .expect("fused carrier target should remap across inserted preload bytes");
        let new_disp = decode_i32(&bc, rewritten_carrier_pc + 15);
        assert_eq!(
            rewritten_carrier_pc as i32 + 19 + new_disp,
            rewritten_carrier_pc as i32,
            "fused carrier should still land on its rewritten loop header"
        );
    }

    #[test]
    fn osr_rewritten_predicate_carrier_target_follows_inserted_preload_bytes() {
        let original_carrier_pc = 5usize;
        let rewritten_carrier_pc = 8usize;
        let mut bc = vec![Op::Nop as u8; rewritten_carrier_pc];
        encode_op(&mut bc, Op::LocalI32PredicateJump);
        encode_u16(&mut bc, 0);
        encode_i32(&mut bc, 1);
        encode_op(&mut bc, Op::Lt);
        encode_op(&mut bc, Op::Nop);
        encode_op(&mut bc, Op::JumpIfFalse);
        encode_i32(&mut bc, -14);

        let pc_map = vec![(original_carrier_pc, rewritten_carrier_pc)];
        let jump_sites = vec![(original_carrier_pc, rewritten_carrier_pc)];

        osr_remap_rewritten_jump_targets(&mut bc, &pc_map, &jump_sites)
            .expect("predicate carrier target should remap across inserted preload bytes");
        let new_disp = decode_i32(&bc, rewritten_carrier_pc + 10);
        assert_eq!(
            rewritten_carrier_pc as i32 + 14 + new_disp,
            rewritten_carrier_pc as i32,
            "predicate carrier should still land on its rewritten loop header"
        );
    }

    #[test]
    fn osr_rewritten_jump_targets_allow_region_end_exit() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::JumpIfFalse);
        encode_i32(&mut bc, 9);
        encode_op(&mut bc, Op::LoadUpvalue);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::InitLocal);
        encode_u16(&mut bc, 8);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 8);

        let pc_map = vec![(0, 0), (5, 5), (8, 14), (14, 14)];
        let jump_sites = vec![(0, 0)];

        osr_remap_rewritten_jump_targets(&mut bc, &pc_map, &jump_sites)
            .expect("jump to the old region end should remap to the new end");
        let new_disp = decode_i32(&bc, 1);
        assert_eq!(
            new_disp, 9,
            "one-past-region exit should target the rewritten region end"
        );
    }

    #[test]
    fn osr_rewritten_jump_targets_can_land_on_preloaded_call() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::JumpIfFalse);
        encode_i32(&mut bc, 3);
        encode_op(&mut bc, Op::LoadUpvalue);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::InitLocal);
        encode_u16(&mut bc, 8);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 8);
        let rewritten_call_pc = bc.len();
        encode_op(&mut bc, Op::Call);
        bc.push(0);
        encode_op(&mut bc, Op::ReturnUndef);

        let pc_map = vec![(0, 0), (5, 5), (8, rewritten_call_pc), (10, 16)];
        let jump_sites = vec![(0, 0)];

        osr_remap_rewritten_jump_targets(&mut bc, &pc_map, &jump_sites)
            .expect("jump to old Call pc should remap to rewritten Call pc");
        let new_disp = decode_i32(&bc, 1);
        assert_eq!(
            (0_i32) + 5 + new_disp,
            rewritten_call_pc as i32,
            "jump should land on the rewritten Call after preload insertion"
        );
    }

    #[test]
    fn entry_stable_preload_jump_remap_lands_on_rewritten_call_after_preload() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::JumpIfFalse);
        encode_i32(&mut bc, 3);
        encode_op(&mut bc, Op::LoadUpvalue);
        encode_u16(&mut bc, 0);
        encode_op(&mut bc, Op::InitLocal);
        encode_u16(&mut bc, 8);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 8);
        let rewritten_call_pc = bc.len();
        encode_op(&mut bc, Op::Call);
        bc.push(1);
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 2);
        encode_op(&mut bc, Op::Add);
        encode_op(&mut bc, Op::Return);

        let pc_map = vec![
            (0, 0),
            (5, 5),
            (8, rewritten_call_pc),
            (10, rewritten_call_pc + 2),
            (13, rewritten_call_pc + 5),
            (14, rewritten_call_pc + 6),
        ];
        let jump_sites = vec![(0, 0)];

        osr_remap_rewritten_jump_targets(&mut bc, &pc_map, &jump_sites)
            .expect("entry stable-preload jump target should remap to rewritten call");
        let new_disp = decode_i32(&bc, 1);
        assert_eq!(
            (0_i32) + 5 + new_disp,
            rewritten_call_pc as i32,
            "entry stable-preload jump should land on the rewritten Call"
        );
    }
}
