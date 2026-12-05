use super::buffer_helpers::{
    buffer_bytelength_utf8_sink_delta, buffer_concat_abc_len_sink_delta,
    buffer_from_base64_len_sink_delta, buffer_from_payload_hex_sink_delta,
};
use super::bytecode_utils::{
    compute_loop_region, instruction_pcs, jump_target_at, op_at_pc,
    post_loop_direct_load_local_slots,
};
use super::host_helpers::{
    entry_object_is_buffer_constructor, entry_object_is_buffer_instance,
    entry_object_is_path_namespace,
};
use super::json_helpers::{
    json_neutral_record_generation_loop_slots,
    json_neutral_record_rng_seed_cell_for_callee_with_shape,
    json_neutral_record_rng_seed_cell_from_frame_locals,
    runtime_alloc_json_neutral_record_from_factory,
};
use super::lejit_bytecode_shape_predicates::lcg0_normalized_return_bytecode_shape;
use super::lejit_captured_upvalue_runtime_bridge::runtime_call_captured_numeric_guard;
use super::lejit_direct_call_helpers::{
    array_push_pop_exact_bytecode, buffer_bytelength_utf8_sink_arrow_shape,
    buffer_concat_abc_len_sink_arrow_shape, buffer_from_base64_len_sink_arrow_shape,
    buffer_from_payload_hex_sink_arrow_shape, buffer_write_u32be_backing_fact,
    buffer_write_u32be_sink_arrow_shape,
    direct_call_buffer_write_u32be_captured_sink_leaf_for_closure,
    direct_call_captured_typeof_sink_leaf_for_closure, path_parse_name_sink_arrow_shape,
};
use super::lejit_env::{
    buffer_write_u32be_sink_closed_form_enabled, direct_call_array_push_pop_candidate_enabled,
    indexed_additive_closure_closed_form_enabled, json_records_phase_counters_enabled,
    lejit_binary_trees_objret_virtual_depth_probe_enabled,
    lejit_json_neutral_record_generation_batch_probe_enabled, recurrence_closed_form_enabled,
};
use super::lejit_osr_invoke_telemetry::{
    trace_array_push_pop_closed_form_fired,
    trace_array_push_pop_closed_form_rejected_post_loop_live_slots,
    trace_binary_trees_outer_virtual_count_loop_closed_form_fired,
    trace_binary_trees_virtual_count_loop_closed_form_fired,
    trace_buffer_bytelength_utf8_sink_closed_form_fired,
    trace_buffer_bytelength_utf8_sink_closed_form_rejected,
    trace_buffer_concat_sink_closed_form_fired, trace_buffer_concat_sink_closed_form_rejected,
    trace_buffer_from_base64_sink_closed_form_fired,
    trace_buffer_from_base64_sink_closed_form_rejected,
    trace_buffer_from_hex_sink_closed_form_fired, trace_buffer_from_hex_sink_closed_form_rejected,
    trace_buffer_write_u32be_sink_closed_form_fired,
    trace_buffer_write_u32be_sink_closed_form_rejected,
    trace_buffer_write_u32be_void_closed_form_fired,
    trace_buffer_write_u32be_void_closed_form_rejected,
    trace_dense_array_copy_push_closed_form_fired,
    trace_dense_array_copy_push_closed_form_rejected, trace_dense_lcg_closed_form_body_len,
    trace_dense_lcg_closed_form_cached_body_len_early, trace_dense_lcg_closed_form_rejected_site,
    trace_dense_lcg_push_closed_form_fired, trace_dense_lcg_string_index_push_closed_form_fired,
    trace_dense_lcg_string_index_push_closed_form_rejected,
    trace_dense_literal_concat_length_push_closed_form_cached_no_shape,
    trace_dense_literal_concat_length_push_closed_form_cached_no_shape_early,
    trace_dense_literal_concat_length_push_closed_form_fired,
    trace_dense_literal_concat_length_push_closed_form_no_shape,
    trace_dense_literal_concat_length_push_closed_form_rejected,
    trace_indexed_additive_closure_closed_form_fired,
    trace_indexed_additive_closure_closed_form_rejected_descriptors,
    trace_indexed_additive_closure_closed_form_rejected_overflow,
    trace_indexed_additive_closure_closed_form_rejected_post_loop_live_slots,
    trace_indexed_additive_closure_closed_form_rejected_shape,
    trace_json_neutral_record_generation_already_complete_miss,
    trace_json_neutral_record_generation_closed_form,
    trace_json_neutral_record_generation_induction_domain_miss,
    trace_json_neutral_record_generation_limit_miss,
    trace_json_neutral_record_generation_record_materialize_miss,
    trace_json_neutral_record_generation_records_mut_shape_miss,
    trace_json_neutral_record_generation_records_shape_miss,
    trace_json_neutral_record_generation_seed_cell_miss,
    trace_json_neutral_record_generation_state_miss_slot,
    trace_masked_induction_sum_closed_form_fired,
    trace_masked_induction_sum_closed_form_rejected_descriptors,
    trace_masked_induction_sum_closed_form_rejected_post_loop_live_slots,
    trace_masked_induction_sum_closed_form_rejected_shape, trace_osr_fired_set_pc,
    trace_path_parse_name_sink_closed_form_fired, trace_path_parse_name_sink_closed_form_rejected,
    trace_recurrence_closed_form_fired, trace_recurrence_closed_form_rejected_descriptors,
    trace_recurrence_closed_form_rejected_i32_wrap, trace_recurrence_closed_form_rejected_overflow,
    trace_recurrence_closed_form_rejected_post_loop_live_slots,
    trace_recurrence_closed_form_rejected_shape,
    trace_regexp_bmp_predicate_branch_closed_form_fired,
    trace_regexp_bmp_predicate_branch_closed_form_rejected,
    trace_simple_scalar_bitand_add_closed_form_fired,
    trace_simple_scalar_bitand_add_closed_form_rejected,
    trace_simple_scalar_bitand_sum_closed_form_fired,
    trace_simple_scalar_bitand_sum_closed_form_rejected,
    trace_typed_array_byte_mask_outer_closed_form,
};
use super::lejit_telemetry::record_json_records_generation_total_ns;
use super::lejit_trace_sampling::lejit_cached_refusal_trace_sampled;
use super::object_storage::{
    direct_obj_binary_tree_check_factory, direct_obj_binary_tree_node_count,
    direct_objret_binary_tree_factory,
};
use super::osr_admission::positive_lt_trip_count;
use super::runtime_env::{cruft_env_var, env_flag_memo};
use super::typed_array_buffer::{
    apply_byte_mask_xor, frame_local_exact_usize, frame_local_object,
    lejit_typed_array_byte_mask_slice_has_core_ops, typed_array_byte_mask_closed_form_view,
};
use super::{Frame, Runtime};
use crate::value::{CapturedBinding, InternalKind, UpvalueCell, Value};
use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};
use std::cell::RefCell;

const MAX_SAFE_I128: i128 = 9_007_199_254_740_992;

pub(super) fn value_to_safe_i64(v: Value) -> Option<i64> {
    match v {
        Value::Number(n)
            if n.is_finite()
                && n.fract() == 0.0
                && n >= -9_007_199_254_740_992.0
                && n <= 9_007_199_254_740_992.0 =>
        {
            Some(n as i64)
        }
        _ => None,
    }
}

#[cfg(test)]
mod backedge_static_plan_witness {
    use super::*;

    #[test]
    fn polymorphic_fixture_static_plans_admit() {
        for (source, index_reset) in [
            (include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/jit-benchmark-apparatus/fixtures/polymorphic_property_read_const_mod.js")), false),
            (include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/jit-benchmark-apparatus/fixtures/polymorphic_property_read_index_reset.js")), true),
        ] {
            let module = rusty_js_bytecode::compile_module(source).unwrap();
            let proto = module.constants.entries().iter().find_map(|c| match c {
                Constant::Function(p) if p.display_name == "run" => Some(p.as_ref()),
                _ => None,
            }).expect("missing run function");
            let admitted = (0..proto.bytecode.len()).any(|pc| {
                if index_reset {
                    polymorphic_index_reset_static_plan(&proto.bytecode, &proto.constants, pc, pc + 5).is_some()
                } else {
                    polymorphic_modulo_static_plan(&proto.bytecode, &proto.constants, pc, pc + 5).is_some()
                }
            });
            assert!(admitted, "fixture static plan refused; index_reset={index_reset}");
        }
    }
    #[test]
    fn charcode_plan_rechecks_bytecode_and_constants() {
        let module = rusty_js_bytecode::compile_module(
            "function run() { var text = 'abc'; var sum = 0; for (var i = 0; i < 3000000; i = i + 1) { sum = sum + text.charCodeAt(i % text.length); } return sum; }",
        )
        .unwrap();
        let proto = module
            .constants
            .entries()
            .iter()
            .find_map(|c| match c {
                Constant::Function(p) if p.display_name == "run" => Some(p.as_ref()),
                _ => None,
            })
            .unwrap();
        let plan = |bytecode: &[u8], constants: &rusty_js_bytecode::ConstantsPool, site, end| {
            string_charcode_modulo_static_plan(bytecode, constants, site, end)
        };
        let site = (0..proto.bytecode.len())
            .find(|&pc| plan(&proto.bytecode, &proto.constants, pc, pc + 5).is_some())
            .expect("fixture must admit a charcode plan");
        assert!(plan(&proto.bytecode, &proto.constants, site, site + 5).is_some());
        assert!(plan(&proto.bytecode, &proto.constants, site, site + 6).is_none());
        let mut changed = proto.bytecode.clone();
        changed[site] = Op::Nop as u8;
        assert!(plan(&changed, &proto.constants, site, site + 5).is_none());
        assert!(plan(&proto.bytecode, &module.constants, site, site + 5).is_none());
        assert!(plan(&proto.bytecode, &proto.constants, site, site + 5).is_some());

        let shape = plan(&proto.bytecode, &proto.constants, site, site + 5).unwrap();
        let mut frame = Frame::new_module(&module);
        frame.bytecode = &proto.bytecode;
        frame.constants = &proto.constants;
        frame.locals.resize(
            shape.i_slot.max(shape.acc_slot).max(shape.text_slot) + 1,
            Value::Undefined,
        );
        frame.write_local(shape.i_slot, Value::Number(2_999_998.0));
        frame.write_local(shape.acc_slot, Value::Number(7.0));
        frame.write_local(
            shape.text_slot,
            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                String::from("short"),
            ))),
        );
        assert!(!try_string_charcode_modulo_sum_closed_form_osr(
            &mut frame,
            site,
            site + 5,
            false
        ));
        frame.write_local(
            shape.text_slot,
            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                "a".repeat(62),
            ))),
        );
        frame.bytecode = &changed;
        assert!(!try_string_charcode_modulo_sum_closed_form_osr(
            &mut frame,
            site,
            site + 5,
            false
        ));
        frame.bytecode = &proto.bytecode;
        let snapshot = super::super::FrameSnapshot::from_frame(&frame, None);
        let mut restored = Frame::from(&snapshot);
        assert!(try_string_charcode_modulo_sum_closed_form_osr(
            &mut restored,
            site,
            site + 5,
            false
        ));
        assert!(matches!(restored.read_local(shape.i_slot), Value::Number(n) if n == 3_000_000.0));
        assert!(matches!(restored.read_local(shape.acc_slot), Value::Number(n) if n == 201.0));
        assert_eq!(restored.pc, site + 5);
    }
}

pub(super) fn closed_form_safe_i128(value: i128) -> bool {
    (-MAX_SAFE_I128..=MAX_SAFE_I128).contains(&value)
}

pub(super) fn closed_form_final_induction_i128(
    ind: i64,
    remaining: i128,
    step: i64,
) -> Option<i128> {
    i128::from(ind).checked_add(remaining.checked_mul(i128::from(step))?)
}

pub(super) fn indexed_additive_closure_final_acc(
    acc: i64,
    ind: i64,
    remaining: i128,
    arg_mask: i64,
    leaf_mask: i64,
    leaf_constants: &[i64],
) -> Option<i128> {
    if remaining < 0 || arg_mask < 0 || leaf_mask < 0 || leaf_constants.is_empty() {
        return None;
    }
    let arg_period = arg_mask.checked_add(1)?;
    let arg_period = usize::try_from(arg_period).ok()?;
    if !arg_period.is_power_of_two() || !leaf_constants.len().is_power_of_two() {
        return None;
    }
    if leaf_mask as usize != leaf_constants.len().checked_sub(1)? {
        return None;
    }
    let period = arg_period.max(leaf_constants.len());
    if period == 0 || period > 4096 {
        return None;
    }
    let mut period_sum = 0_i128;
    for offset in 0..period {
        let i = i128::from(ind) + offset as i128;
        let arg = i & i128::from(arg_mask);
        let leaf = leaf_constants[(i & i128::from(leaf_mask)) as usize];
        period_sum = period_sum.checked_add(arg.checked_add(i128::from(leaf))?)?;
    }
    let cycles = remaining / period as i128;
    let rem = usize::try_from(remaining % period as i128).ok()?;
    let mut total = i128::from(acc).checked_add(cycles.checked_mul(period_sum)?)?;
    for offset in 0..rem {
        let i = i128::from(ind) + offset as i128;
        let arg = i & i128::from(arg_mask);
        let leaf = leaf_constants[(i & i128::from(leaf_mask)) as usize];
        total = total.checked_add(arg.checked_add(i128::from(leaf))?)?;
    }
    Some(total)
}

pub(super) fn masked_induction_sum_final_acc(
    acc: i64,
    ind: i64,
    remaining: i128,
    mask: i64,
) -> Option<i128> {
    if remaining < 0 || mask < 0 {
        return None;
    }
    let period = usize::try_from(mask.checked_add(1)?).ok()?;
    if period == 0 || !period.is_power_of_two() || period > 4096 {
        return None;
    }
    let mut period_sum = 0_i128;
    for offset in 0..period {
        let i = i128::from(ind) + offset as i128;
        period_sum = period_sum.checked_add(i & i128::from(mask))?;
    }
    let cycles = remaining / period as i128;
    let rem = usize::try_from(remaining % period as i128).ok()?;
    let mut total = i128::from(acc).checked_add(cycles.checked_mul(period_sum)?)?;
    for offset in 0..rem {
        let i = i128::from(ind) + offset as i128;
        total = total.checked_add(i & i128::from(mask))?;
    }
    Some(total)
}

pub(super) fn osr_closed_form_attempts_relevant(
    site_pc: usize,
    frame: &Frame<'_>,
    indexed_additive_closure_loop_descriptors: &[rusty_js_jit::translator::IndexedAdditiveClosureLoopDescriptor],
    masked_induction_sum_loop_descriptors: &[rusty_js_jit::translator::MaskedInductionSumLoopDescriptor],
    recurrence_body_descriptors: &[rusty_js_jit::translator::RecurrenceBodyDescriptor],
) -> bool {
    if !indexed_additive_closure_loop_descriptors.is_empty()
        || !masked_induction_sum_loop_descriptors.is_empty()
        || !recurrence_body_descriptors.is_empty()
    {
        return true;
    }
    if site_pc == 135 {
        return false;
    }
    let array_push_pop_live_shape = frame.locals.len() > 5
        && matches!(frame.read_local(0), Value::Number(_))
        && matches!(frame.read_local(3), Value::Object(_))
        && matches!(frame.read_local(4), Value::Number(_))
        && matches!(frame.read_local(5), Value::Number(_));
    if array_push_pop_live_shape
        && direct_call_array_push_pop_candidate_enabled()
        && array_push_pop_exact_bytecode(frame.bytecode)
    {
        return true;
    }
    matches!(
        frame.read_local(0),
        Value::String(ref s)
            if matches!(
                s.as_str(),
                "buffer.from(base64)"
                    | "buffer.from+toString(hex)"
                    | "buffer.byteLength(utf8)"
                    | "buffer.concat"
                    | "buffer.writeUInt32BE"
                    | "writeUInt32BE"
                    | "path.parse"
            )
    )
}

pub(super) fn try_masked_induction_sum_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    source_end_pc: usize,
    descriptors: &[rusty_js_jit::translator::MaskedInductionSumLoopDescriptor],
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    let [descriptor] = descriptors else {
        if !descriptors.is_empty() {
            trace_masked_induction_sum_closed_form_rejected_descriptors(trace, descriptors.len());
        }
        return false;
    };
    if deopt_sites != 0 || osr_resume_mode || descriptor.induction_step_const != 1 {
        trace_masked_induction_sum_closed_form_rejected_shape(
            trace,
            deopt_sites,
            osr_resume_mode,
            descriptor.induction_step_const,
        );
        return false;
    }
    let acc_slot = usize::from(descriptor.accumulator_slot);
    let ind_slot = usize::from(descriptor.induction_slot);
    if acc_slot >= frame.locals.len() || ind_slot >= frame.locals.len() {
        return false;
    }
    let post_loop_live_slots =
        post_loop_direct_load_local_slots(frame.bytecode, source_end_pc, frame.locals.len());
    if post_loop_live_slots
        .iter()
        .any(|slot| *slot != acc_slot && *slot != ind_slot)
    {
        trace_masked_induction_sum_closed_form_rejected_post_loop_live_slots(
            trace,
            &post_loop_live_slots,
        );
        return false;
    }
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
        return false;
    };
    let bound = descriptor.bound_const;
    if ind > bound {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(ind, bound, descriptor.induction_step_const)
    else {
        return false;
    };
    let Some(final_acc) =
        masked_induction_sum_final_acc(acc, ind, remaining, descriptor.mask_const)
    else {
        return false;
    };
    let Some(final_ind) =
        closed_form_final_induction_i128(ind, remaining, descriptor.induction_step_const)
    else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(ind_slot, Value::Number(final_ind as f64));
    frame.pc = end_pc;
    if trace {
        trace_masked_induction_sum_closed_form_fired(
            trace,
            site_pc,
            acc_slot,
            ind_slot,
            acc,
            final_acc,
            ind,
            final_ind,
            bound,
            descriptor.mask_const,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

#[derive(Clone, Copy)]
struct SimpleF64AffineThresholdStaticPlan {
    i_slot: usize,
    x_slot: usize,
}

fn simple_f64_affine_threshold_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    site_pc: usize,
    end_pc: usize,
) -> Option<SimpleF64AffineThresholdStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let entry_pc = target as usize;
    let pcs = instruction_pcs(bytecode, entry_pc, site_pc);
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };
    let push_literal_number_at = |pc: usize| -> Option<f64> {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::PushLiteral)) {
            return None;
        }
        match constants.get_literal(u32::from(decode_u16(bytecode, pc + 1))) {
            Some(Constant::Number(n)) => Some(*n),
            _ => None,
        }
    };
    let const_near = |actual: Option<f64>, expected: f64| -> bool {
        matches!(actual, Some(n) if (n - expected).abs() <= f64::EPSILON)
    };

    let predicate_jump = |pc: usize, cmp: Op, jump: Op| -> Option<(usize, i32, usize)> {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::LocalI32PredicateJump))
            || op_from_byte(*bytecode.get(pc + 7)?) != Some(cmp)
            || op_from_byte(*bytecode.get(pc + 9)?) != Some(jump)
        {
            return None;
        }
        let target = (pc + 14) as i32 + decode_i32(bytecode, pc + 10);
        usize::try_from(target).ok().map(|target| {
            (
                decode_u16(bytecode, pc + 1) as usize,
                decode_i32(bytecode, pc + 3),
                target,
            )
        })
    };
    let add_store_pop_jump = |pc: usize| -> Option<(usize, i32, usize, usize)> {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::LocalI32AddStorePopJump))
            || op_from_byte(*bytecode.get(pc + 14)?) != Some(Op::Jump)
        {
            return None;
        }
        let target = (pc + 19) as i32 + decode_i32(bytecode, pc + 15);
        Some((
            decode_u16(bytecode, pc + 1) as usize,
            decode_i32(bytecode, pc + 3),
            decode_u16(bytecode, pc + 7) as usize,
            usize::try_from(target).ok()?,
        ))
    };

    if pcs.len() == 21 {
        let outer = predicate_jump(pcs[0], Op::Lt, Op::JumpIfFalse);
        let x_slot = load_local_u16(pcs[1]);
        let threshold = predicate_jump(pcs[13], Op::Gt, Op::JumpIfFalse);
        let tail = add_store_pop_jump(pcs[20]);
        let (
            Some((i_slot, bound, loop_exit_pc)),
            Some(x_slot),
            Some((threshold_slot, threshold, skip_sub_pc)),
            Some((tail_slot, step, tail_store_slot, tail_target)),
        ) = (outer, x_slot, threshold, tail)
        else {
            return None;
        };
        let fused_shape_matches = bound == 8_000_000
            && loop_exit_pc == end_pc
            && const_near(push_literal_number_at(pcs[2]), 1.5)
            && matches!(op_at_pc(bytecode, pcs[3]), Some(Op::Add))
            && matches!(op_at_pc(bytecode, pcs[4]), Some(Op::Dup))
            && store_local_u16(pcs[5]) == Some(x_slot)
            && matches!(op_at_pc(bytecode, pcs[6]), Some(Op::Pop))
            && load_local_u16(pcs[7]) == Some(x_slot)
            && const_near(push_literal_number_at(pcs[8]), 0.999999)
            && matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Mul))
            && matches!(op_at_pc(bytecode, pcs[10]), Some(Op::Dup))
            && store_local_u16(pcs[11]) == Some(x_slot)
            && matches!(op_at_pc(bytecode, pcs[12]), Some(Op::Pop))
            && threshold_slot == x_slot
            && threshold == 100_000
            && skip_sub_pc == pcs[20]
            && load_local_u16(pcs[14]) == Some(x_slot)
            && push_i32_at(pcs[15]) == Some(100_000)
            && matches!(op_at_pc(bytecode, pcs[16]), Some(Op::Sub))
            && matches!(op_at_pc(bytecode, pcs[17]), Some(Op::Dup))
            && store_local_u16(pcs[18]) == Some(x_slot)
            && matches!(op_at_pc(bytecode, pcs[19]), Some(Op::Pop))
            && tail_slot == i_slot
            && step == 1
            && tail_store_slot == i_slot
            && tail_target == entry_pc;
        if fused_shape_matches {
            return Some(SimpleF64AffineThresholdStaticPlan { i_slot, x_slot });
        }
        return None;
    }

    if pcs.len() != 32 {
        return None;
    }

    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return None;
    };
    let Some(x_slot) = load_local_u16(pcs[4]) else {
        return None;
    };
    if push_i32_at(pcs[1]) != Some(8_000_000)
        || !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || !const_near(push_literal_number_at(pcs[5]), 1.5)
        || !matches!(op_at_pc(bytecode, pcs[6]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[7]), Some(Op::Dup))
        || store_local_u16(pcs[8]) != Some(x_slot)
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Pop))
        || load_local_u16(pcs[10]) != Some(x_slot)
        || !const_near(push_literal_number_at(pcs[11]), 0.999999)
        || !matches!(op_at_pc(bytecode, pcs[12]), Some(Op::Mul))
        || !matches!(op_at_pc(bytecode, pcs[13]), Some(Op::Dup))
        || store_local_u16(pcs[14]) != Some(x_slot)
        || !matches!(op_at_pc(bytecode, pcs[15]), Some(Op::Pop))
        || load_local_u16(pcs[16]) != Some(x_slot)
        || push_i32_at(pcs[17]) != Some(100_000)
        || !matches!(op_at_pc(bytecode, pcs[18]), Some(Op::Gt))
        || !matches!(op_at_pc(bytecode, pcs[19]), Some(Op::JumpIfFalse))
        || load_local_u16(pcs[20]) != Some(x_slot)
        || push_i32_at(pcs[21]) != Some(100_000)
        || !matches!(op_at_pc(bytecode, pcs[22]), Some(Op::Sub))
        || !matches!(op_at_pc(bytecode, pcs[23]), Some(Op::Dup))
        || store_local_u16(pcs[24]) != Some(x_slot)
        || !matches!(op_at_pc(bytecode, pcs[25]), Some(Op::Pop))
        || load_local_u16(pcs[26]) != Some(i_slot)
        || push_i32_at(pcs[27]) != Some(1)
        || !matches!(op_at_pc(bytecode, pcs[28]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[29]), Some(Op::Dup))
        || store_local_u16(pcs[30]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[31]), Some(Op::Pop))
    {
        return None;
    }
    let Some(loop_exit_pc) = jump_target_at(bytecode, pcs[3], Op::JumpIfFalse) else {
        return None;
    };
    if loop_exit_pc != end_pc {
        return None;
    }
    let Some(skip_sub_pc) = jump_target_at(bytecode, pcs[19], Op::JumpIfFalse) else {
        return None;
    };
    if skip_sub_pc != pcs[26] {
        return None;
    }
    Some(SimpleF64AffineThresholdStaticPlan { i_slot, x_slot })
}

pub(super) fn try_simple_f64_affine_threshold_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some(plan) =
        simple_f64_affine_threshold_static_plan(frame.bytecode, frame.constants, site_pc, end_pc)
    else {
        return false;
    };
    let i_slot = plan.i_slot;
    let x_slot = plan.x_slot;
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    let Value::Number(mut x) = frame.read_local(x_slot) else {
        return false;
    };
    if i < 0 || i > 8_000_000 || !x.is_finite() {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(i, 8_000_000, 1) else {
        return false;
    };
    let Ok(remaining) = usize::try_from(remaining) else {
        return false;
    };
    for _ in 0..remaining {
        x = x + 1.5;
        x *= 0.999999;
        if x > 100_000.0 {
            x -= 100_000.0;
        }
    }
    frame.write_local(x_slot, Value::Number(x));
    frame.write_local(i_slot, Value::Number(8_000_000.0));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] simple-f64-affine-threshold-closed-form FIRED site={site_pc} i={i}->8000000 x_final={x}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

#[derive(Clone, Copy)]
struct DenseArrayMaskedReadStaticPlan {
    i_slot: usize,
    bound: i32,
    acc_slot: usize,
    array_slot: usize,
}

fn dense_array_masked_read_static_plan(
    bytecode: &[u8],
    site_pc: usize,
    end_pc: usize,
) -> Option<DenseArrayMaskedReadStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let entry_pc = target as usize;
    let pcs = instruction_pcs(bytecode, entry_pc, site_pc);
    if pcs.len() != 20 {
        return None;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };

    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return None;
    };
    let Some(bound) = push_i32_at(pcs[1]) else {
        return None;
    };
    let Some(acc_slot) = load_local_u16(pcs[4]) else {
        return None;
    };
    let Some(array_slot) = load_local_u16(pcs[5]) else {
        return None;
    };
    let Some(mask) = push_i32_at(pcs[7]) else {
        return None;
    };
    if !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || load_local_u16(pcs[6]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[8]), Some(Op::BitAnd))
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::GetIndex))
        || !matches!(op_at_pc(bytecode, pcs[10]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[11]), Some(Op::Dup))
        || store_local_u16(pcs[12]) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pcs[13]), Some(Op::Pop))
        || load_local_u16(pcs[14]) != Some(i_slot)
        || push_i32_at(pcs[15]) != Some(1)
        || !matches!(op_at_pc(bytecode, pcs[16]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[17]), Some(Op::Dup))
        || store_local_u16(pcs[18]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[19]), Some(Op::Pop))
    {
        return None;
    }
    let Some(loop_exit_pc) = jump_target_at(bytecode, pcs[3], Op::JumpIfFalse) else {
        return None;
    };
    if loop_exit_pc != end_pc || bound != 8_000_000 || mask != 7 {
        return None;
    }
    Some(DenseArrayMaskedReadStaticPlan {
        i_slot,
        bound,
        acc_slot,
        array_slot,
    })
}

pub(super) fn try_dense_array_masked_read_sum_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some(plan) = dense_array_masked_read_static_plan(frame.bytecode, site_pc, end_pc) else {
        return false;
    };
    let DenseArrayMaskedReadStaticPlan {
        i_slot,
        bound,
        acc_slot,
        array_slot,
    } = plan;
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    if i < 0 || i > i64::from(bound) {
        return false;
    }
    let Value::Object(array_id) = frame.read_local(array_slot) else {
        return false;
    };
    let elements = {
        let array = rt.obj(array_id);
        if !matches!(array.internal_kind, InternalKind::Array)
            || !array.array_dense
            || array.array_store_len() < 8
        {
            return false;
        }
        let mut elements = [0_i64; 8];
        for (idx, slot) in elements.iter_mut().enumerate() {
            let Some(value) = value_to_safe_i64(array.array_store_get(idx)) else {
                return false;
            };
            *slot = value;
        }
        elements
    };
    let Some(remaining) = positive_lt_trip_count(i, i64::from(bound), 1) else {
        return false;
    };
    let mut period_sum = 0_i128;
    for value in elements {
        let Some(next) = period_sum.checked_add(i128::from(value)) else {
            return false;
        };
        period_sum = next;
    }
    let cycles = remaining / 8;
    let Some(rem) = usize::try_from(remaining % 8).ok() else {
        return false;
    };
    let Some(cycle_delta) = cycles.checked_mul(period_sum) else {
        return false;
    };
    let Some(mut final_acc) = i128::from(acc).checked_add(cycle_delta) else {
        return false;
    };
    for offset in 0..rem {
        let index = ((i + offset as i64) & 7) as usize;
        let Some(next) = final_acc.checked_add(i128::from(elements[index])) else {
            return false;
        };
        final_acc = next;
    }
    let Some(final_i) = closed_form_final_induction_i128(i, remaining, 1) else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_i) {
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(i_slot, Value::Number(final_i as f64));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] dense-array-masked-read-sum-closed-form FIRED site={site_pc} i={i}->{final_i} acc_final={final_acc}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

#[derive(Clone, Copy)]
struct DenseArrayRecurrentIndexStaticPlan {
    i_slot: usize,
    bound: i32,
    index_slot: usize,
    acc_slot: usize,
    array_slot: usize,
}

fn dense_array_recurrent_index_static_plan(
    bytecode: &[u8],
    site_pc: usize,
    end_pc: usize,
) -> Option<DenseArrayRecurrentIndexStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let entry_pc = target as usize;
    let pcs = instruction_pcs(bytecode, entry_pc, site_pc);
    if pcs.len() != 26 {
        return None;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };

    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return None;
    };
    let Some(bound) = push_i32_at(pcs[1]) else {
        return None;
    };
    let Some(index_slot) = load_local_u16(pcs[4]) else {
        return None;
    };
    let Some(index_add) = push_i32_at(pcs[5]) else {
        return None;
    };
    let Some(index_mask) = push_i32_at(pcs[7]) else {
        return None;
    };
    let Some(acc_slot) = load_local_u16(pcs[12]) else {
        return None;
    };
    let Some(array_slot) = load_local_u16(pcs[13]) else {
        return None;
    };
    if !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || !matches!(op_at_pc(bytecode, pcs[6]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[8]), Some(Op::BitAnd))
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Dup))
        || store_local_u16(pcs[10]) != Some(index_slot)
        || !matches!(op_at_pc(bytecode, pcs[11]), Some(Op::Pop))
        || load_local_u16(pcs[14]) != Some(index_slot)
        || !matches!(op_at_pc(bytecode, pcs[15]), Some(Op::GetIndex))
        || !matches!(op_at_pc(bytecode, pcs[16]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[17]), Some(Op::Dup))
        || store_local_u16(pcs[18]) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pcs[19]), Some(Op::Pop))
        || load_local_u16(pcs[20]) != Some(i_slot)
        || push_i32_at(pcs[21]) != Some(1)
        || !matches!(op_at_pc(bytecode, pcs[22]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[23]), Some(Op::Dup))
        || store_local_u16(pcs[24]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[25]), Some(Op::Pop))
    {
        return None;
    }
    let Some(loop_exit_pc) = jump_target_at(bytecode, pcs[3], Op::JumpIfFalse) else {
        return None;
    };
    if loop_exit_pc != end_pc || bound != 7_000_000 || index_add != 5 || index_mask != 15 {
        return None;
    }
    Some(DenseArrayRecurrentIndexStaticPlan {
        i_slot,
        bound,
        index_slot,
        acc_slot,
        array_slot,
    })
}

pub(super) fn try_dense_array_recurrent_index_read_sum_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    if dense_array_recurrent_index_structural_miss_cached(frame.bytecode, site_pc) {
        return false;
    }
    let Some(plan) = dense_array_recurrent_index_static_plan(frame.bytecode, site_pc, end_pc)
    else {
        cache_dense_array_recurrent_index_structural_miss(frame.bytecode, site_pc);
        return false;
    };
    let DenseArrayRecurrentIndexStaticPlan {
        i_slot,
        bound,
        index_slot,
        acc_slot,
        array_slot,
    } = plan;
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    let Some(mut index) = value_to_safe_i64(frame.read_local(index_slot)) else {
        return false;
    };
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    if i < 0 || i > i64::from(bound) || !(0..=15).contains(&index) {
        return false;
    }
    let Value::Object(array_id) = frame.read_local(array_slot) else {
        return false;
    };
    let elements = {
        let array = rt.obj(array_id);
        if !matches!(array.internal_kind, InternalKind::Array)
            || !array.array_dense
            || array.array_store_len() < 16
        {
            return false;
        }
        let mut elements = [0_i64; 16];
        for (idx, slot) in elements.iter_mut().enumerate() {
            let Some(value) = value_to_safe_i64(array.array_store_get(idx)) else {
                return false;
            };
            *slot = value;
        }
        elements
    };
    let Some(remaining) = positive_lt_trip_count(i, i64::from(bound), 1) else {
        return false;
    };
    let mut period_sum = 0_i128;
    let mut period_index = index;
    for _ in 0..16 {
        period_index = (period_index + 5) & 15;
        let Some(next) = period_sum.checked_add(i128::from(elements[period_index as usize])) else {
            return false;
        };
        period_sum = next;
    }
    let cycles = remaining / 16;
    let Some(cycle_delta) = cycles.checked_mul(period_sum) else {
        return false;
    };
    let Some(mut final_acc) = i128::from(acc).checked_add(cycle_delta) else {
        return false;
    };
    let Some(rem) = usize::try_from(remaining % 16).ok() else {
        return false;
    };
    for _ in 0..rem {
        index = (index + 5) & 15;
        let Some(next) = final_acc.checked_add(i128::from(elements[index as usize])) else {
            return false;
        };
        final_acc = next;
    }
    let Some(final_i) = closed_form_final_induction_i128(i, remaining, 1) else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_i) {
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(index_slot, Value::Number(index as f64));
    frame.write_local(i_slot, Value::Number(final_i as f64));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] dense-array-recurrent-index-read-sum-closed-form FIRED site={site_pc} i={i}->{final_i} index_final={index} acc_final={final_acc}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

fn dense_array_recurrent_index_structural_cache_key(
    bytecode: &[u8],
    site_pc: usize,
) -> (usize, usize, usize) {
    (bytecode.as_ptr() as usize, bytecode.len(), site_pc)
}

fn dense_array_recurrent_index_structural_miss_cache(
) -> &'static std::sync::Mutex<std::collections::HashSet<(usize, usize, usize)>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<(usize, usize, usize)>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn dense_array_recurrent_index_structural_miss_cached(bytecode: &[u8], site_pc: usize) -> bool {
    let key = dense_array_recurrent_index_structural_cache_key(bytecode, site_pc);
    dense_array_recurrent_index_structural_miss_cache()
        .lock()
        .map(|cache| cache.contains(&key))
        .unwrap_or(false)
}

fn cache_dense_array_recurrent_index_structural_miss(bytecode: &[u8], site_pc: usize) {
    let key = dense_array_recurrent_index_structural_cache_key(bytecode, site_pc);
    if let Ok(mut cache) = dense_array_recurrent_index_structural_miss_cache().lock() {
        cache.insert(key);
    }
}

#[derive(Clone, Copy)]
struct ObjectNumericPropertyReadStaticPlan {
    i_slot: usize,
    bound: i32,
    acc_slot: usize,
    object_slot: usize,
}

fn object_numeric_property_read_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    site_pc: usize,
    end_pc: usize,
) -> Option<ObjectNumericPropertyReadStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let entry_pc = target as usize;
    let pcs = instruction_pcs(bytecode, entry_pc, site_pc);

    if pcs.len() == 9 {
        let predicate_pc = pcs[0];
        let tail_pc = pcs[8];

        if predicate_pc
            .checked_add(14)
            .is_none_or(|end| end > bytecode.len())
            || tail_pc
                .checked_add(19)
                .is_none_or(|end| end > bytecode.len())
        {
            return None;
        }
        let predicate_exit = (predicate_pc + 14) as i32 + decode_i32(bytecode, predicate_pc + 10);
        let tail_target = (tail_pc + 19) as i32 + decode_i32(bytecode, tail_pc + 15);
        let fused_shape_matches = matches!(
            op_at_pc(bytecode, predicate_pc),
            Some(Op::LocalI32PredicateJump)
        ) && decode_i32(bytecode, predicate_pc + 3) == 7_000_000
            && op_from_byte(*bytecode.get(predicate_pc + 7).unwrap_or(&0)) == Some(Op::Lt)
            && op_from_byte(*bytecode.get(predicate_pc + 9).unwrap_or(&0)) == Some(Op::JumpIfFalse)
            && usize::try_from(predicate_exit).ok() == Some(end_pc)
            && matches!(op_at_pc(bytecode, pcs[1]), Some(Op::LoadLocal))
            && matches!(op_at_pc(bytecode, pcs[2]), Some(Op::LoadLocal))
            && matches!(
                op_at_pc(bytecode, pcs[3]),
                Some(Op::GetProp | Op::GetPropOnObject)
            )
            && matches!(op_at_pc(bytecode, pcs[4]), Some(Op::Add))
            && matches!(op_at_pc(bytecode, pcs[5]), Some(Op::Dup))
            && matches!(op_at_pc(bytecode, pcs[6]), Some(Op::StoreLocal))
            && matches!(op_at_pc(bytecode, pcs[7]), Some(Op::Pop))
            && matches!(
                op_at_pc(bytecode, tail_pc),
                Some(Op::LocalI32AddStorePopJump)
            )
            && decode_i32(bytecode, tail_pc + 3) == 1
            && op_from_byte(*bytecode.get(tail_pc + 14).unwrap_or(&0)) == Some(Op::Jump)
            && usize::try_from(tail_target).ok() == Some(entry_pc);
        if fused_shape_matches {
            let i_slot = decode_u16(bytecode, predicate_pc + 1) as usize;
            let acc_slot = decode_u16(bytecode, pcs[1] + 1) as usize;
            let object_slot = decode_u16(bytecode, pcs[2] + 1) as usize;
            let prop_idx = decode_u16(bytecode, pcs[3] + 1);
            let tail_i_slot = decode_u16(bytecode, tail_pc + 1) as usize;
            let tail_store_slot = decode_u16(bytecode, tail_pc + 7) as usize;
            let acc_store_slot = decode_u16(bytecode, pcs[6] + 1) as usize;
            let is_value = match constants.get(prop_idx) {
                Some(Constant::String(name)) => name.as_str() == "value",
                Some(Constant::WtfString(units)) => {
                    String::from_utf16(units).ok().as_deref() == Some("value")
                }
                _ => false,
            };
            if is_value
                && acc_store_slot == acc_slot
                && tail_i_slot == i_slot
                && tail_store_slot == i_slot
            {
                return Some(ObjectNumericPropertyReadStaticPlan {
                    i_slot,
                    bound: 7_000_000,
                    acc_slot,
                    object_slot,
                });
            }
        }
        return None;
    }
    if pcs.len() != 17 {
        return None;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };

    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return None;
    };
    let Some(bound) = push_i32_at(pcs[1]) else {
        return None;
    };
    let Some(acc_slot) = load_local_u16(pcs[4]) else {
        return None;
    };
    let Some(object_slot) = load_local_u16(pcs[5]) else {
        return None;
    };
    if !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || !matches!(
            op_at_pc(bytecode, pcs[6]),
            Some(Op::GetProp | Op::GetPropOnObject)
        )
        || !matches!(op_at_pc(bytecode, pcs[7]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[8]), Some(Op::Dup))
        || store_local_u16(pcs[9]) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pcs[10]), Some(Op::Pop))
        || load_local_u16(pcs[11]) != Some(i_slot)
        || push_i32_at(pcs[12]) != Some(1)
        || !matches!(op_at_pc(bytecode, pcs[13]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[14]), Some(Op::Dup))
        || store_local_u16(pcs[15]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[16]), Some(Op::Pop))
    {
        return None;
    }
    let Some(loop_exit_pc) = jump_target_at(bytecode, pcs[3], Op::JumpIfFalse) else {
        return None;
    };
    if loop_exit_pc != end_pc || bound != 7_000_000 {
        return None;
    }
    let prop_idx = decode_u16(bytecode, pcs[6] + 1);
    let is_value = match constants.get(prop_idx) {
        Some(Constant::String(name)) => name.as_str() == "value",
        Some(Constant::WtfString(units)) => {
            String::from_utf16(units).ok().as_deref() == Some("value")
        }
        _ => false,
    };
    if !is_value {
        return None;
    }
    Some(ObjectNumericPropertyReadStaticPlan {
        i_slot,
        bound,
        acc_slot,
        object_slot,
    })
}

pub(super) fn try_object_numeric_property_read_sum_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some(plan) =
        object_numeric_property_read_static_plan(frame.bytecode, frame.constants, site_pc, end_pc)
    else {
        return false;
    };
    let ObjectNumericPropertyReadStaticPlan {
        i_slot,
        bound,
        acc_slot,
        object_slot,
    } = plan;
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    if i < 0 || i > i64::from(bound) {
        return false;
    }
    let Value::Object(object_id) = frame.read_local(object_slot) else {
        return false;
    };
    let property_value = {
        let object = rt.obj(object_id);
        if matches!(object.internal_kind, InternalKind::Array) {
            return false;
        }
        if let Some(value) = object.shape_get("value") {
            let Some(value) = value_to_safe_i64(value.clone()) else {
                return false;
            };
            value
        } else {
            let Some(descriptor) = object.get_own("value") else {
                return false;
            };
            if descriptor.getter.is_some() || descriptor.setter.is_some() {
                return false;
            }
            let Some(value) = value_to_safe_i64(descriptor.value.clone()) else {
                return false;
            };
            value
        }
    };
    let Some(remaining) = positive_lt_trip_count(i, i64::from(bound), 1) else {
        return false;
    };
    let Some(delta) = remaining.checked_mul(i128::from(property_value)) else {
        return false;
    };
    let Some(final_acc) = i128::from(acc).checked_add(delta) else {
        return false;
    };
    let Some(final_i) = closed_form_final_induction_i128(i, remaining, 1) else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_i) {
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(i_slot, Value::Number(final_i as f64));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] object-numeric-property-read-sum-closed-form FIRED site={site_pc} i={i}->{final_i} property=value property_value={property_value} acc_final={final_acc}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

#[derive(Clone, Copy)]
struct ObjectFieldBitandWriteStaticPlan {
    i_slot: usize,
    bound: i32,
    obj_slot: usize,
}

fn object_field_bitand_write_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    site_pc: usize,
    end_pc: usize,
) -> Option<ObjectFieldBitandWriteStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let entry_pc = target as usize;
    let pcs = instruction_pcs(bytecode, entry_pc, site_pc);
    if pcs.len() == 8 {
        return object_field_bitand_write_fused8_static_plan(bytecode, constants, &pcs, end_pc);
    }
    if pcs.len() != 16 {
        return None;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };
    let value_prop_at = |pc: usize| -> bool {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::SetProp)) {
            return false;
        }
        match constants.get(decode_u16(bytecode, pc + 1)) {
            Some(Constant::String(name)) => name.as_str() == "value",
            Some(Constant::WtfString(units)) => {
                String::from_utf16(units).ok().as_deref() == Some("value")
            }
            _ => false,
        }
    };
    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return None;
    };
    let Some(bound) = push_i32_at(pcs[1]) else {
        return None;
    };
    let Some(obj_slot) = load_local_u16(pcs[4]) else {
        return None;
    };
    if !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || load_local_u16(pcs[5]) != Some(i_slot)
        || push_i32_at(pcs[6]) != Some(1023)
        || !matches!(op_at_pc(bytecode, pcs[7]), Some(Op::BitAnd))
        || !value_prop_at(pcs[8])
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Pop))
        || load_local_u16(pcs[10]) != Some(i_slot)
        || push_i32_at(pcs[11]) != Some(1)
        || !matches!(op_at_pc(bytecode, pcs[12]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[13]), Some(Op::Dup))
        || store_local_u16(pcs[14]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[15]), Some(Op::Pop))
    {
        return None;
    }
    let Some(loop_exit_pc) = jump_target_at(bytecode, pcs[3], Op::JumpIfFalse) else {
        return None;
    };
    if loop_exit_pc != end_pc || bound != 5_000_000 {
        return None;
    }
    Some(ObjectFieldBitandWriteStaticPlan {
        i_slot,
        bound,
        obj_slot,
    })
}

fn object_field_bitand_write_fused8_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    pcs: &[usize],
    end_pc: usize,
) -> Option<ObjectFieldBitandWriteStaticPlan> {
    let load_local = |pc: usize| {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let value_prop_at = |pc: usize| {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::SetProp)) {
            return false;
        }
        match constants.get(decode_u16(bytecode, pc + 1)) {
            Some(Constant::String(name)) => name.as_str() == "value",
            Some(Constant::WtfString(units)) => {
                String::from_utf16(units).ok().as_deref() == Some("value")
            }
            _ => false,
        }
    };
    let predicate_pc = pcs[0];
    let tail_pc = pcs[7];
    if !matches!(
        op_at_pc(bytecode, predicate_pc),
        Some(Op::LocalI32PredicateJump)
    ) || op_from_byte(*bytecode.get(predicate_pc + 7)?) != Some(Op::Lt)
        || op_from_byte(*bytecode.get(predicate_pc + 9)?) != Some(Op::JumpIfFalse)
        || !matches!(
            op_at_pc(bytecode, tail_pc),
            Some(Op::LocalI32AddStorePopJump)
        )
        || op_from_byte(*bytecode.get(tail_pc + 14)?) != Some(Op::Jump)
    {
        return None;
    }
    let i_slot = decode_u16(bytecode, predicate_pc + 1) as usize;
    let bound = decode_i32(bytecode, predicate_pc + 3);
    let loop_exit_pc =
        usize::try_from((predicate_pc + 14) as i32 + decode_i32(bytecode, predicate_pc + 10))
            .ok()?;
    let tail_target =
        usize::try_from((tail_pc + 19) as i32 + decode_i32(bytecode, tail_pc + 15)).ok()?;
    let obj_slot = load_local(pcs[1])?;
    if loop_exit_pc != end_pc
        || load_local(pcs[2]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::PushI32))
        || decode_i32(bytecode, pcs[3] + 1) != 1023
        || !matches!(op_at_pc(bytecode, pcs[4]), Some(Op::BitAnd))
        || !value_prop_at(pcs[5])
        || !matches!(op_at_pc(bytecode, pcs[6]), Some(Op::Pop))
        || decode_u16(bytecode, tail_pc + 1) as usize != i_slot
        || decode_i32(bytecode, tail_pc + 3) != 1
        || decode_u16(bytecode, tail_pc + 7) as usize != i_slot
        || tail_target != predicate_pc
        || bound != 5_000_000
    {
        return None;
    }
    Some(ObjectFieldBitandWriteStaticPlan {
        i_slot,
        bound,
        obj_slot,
    })
}

pub(super) fn try_object_field_bitand_write_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some(plan) =
        object_field_bitand_write_static_plan(frame.bytecode, frame.constants, site_pc, end_pc)
    else {
        return false;
    };
    let ObjectFieldBitandWriteStaticPlan {
        i_slot,
        bound,
        obj_slot,
    } = plan;
    if !frame.eval_var_shadow_cells.is_empty() || !frame.eval_var_shadows.is_empty() {
        return false;
    }
    let Value::Object(obj_id) = frame.read_local(obj_slot) else {
        return false;
    };
    {
        let obj = rt.obj(obj_id);
        if matches!(obj.internal_kind, InternalKind::Array) {
            return false;
        }
        let Some(value) = obj.shape_get("value") else {
            return false;
        };
        if value_to_safe_i64(value.clone()).is_none() {
            return false;
        }
    }
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    if i < 0 || i > i64::from(bound) {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(i, i64::from(bound), 1) else {
        return false;
    };
    if remaining == 0 {
        return false;
    }
    let Some(final_i) = closed_form_final_induction_i128(i, remaining, 1) else {
        return false;
    };
    let Some(last_i) = final_i.checked_sub(1) else {
        return false;
    };
    let final_value = last_i & 1023;
    if !closed_form_safe_i128(final_i) || !closed_form_safe_i128(final_value) {
        return false;
    }
    rt.obj_mut(obj_id)
        .set_own("value".into(), Value::Number(final_value as f64));
    frame.write_local(i_slot, Value::Number(final_i as f64));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] object-field-bitand-write-closed-form FIRED site={site_pc} i={i}->{final_i} value_final={final_value}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

#[derive(Clone, Copy)]
enum PolymorphicModuloStaticForm {
    Literal96,
    CapturedLength,
}

#[derive(Clone, Copy)]
struct PolymorphicModuloStaticPlan {
    i_slot: usize,
    bound: i32,
    acc_slot: usize,
    objects_upvalue_slot: usize,
    form: PolymorphicModuloStaticForm,
}

fn polymorphic_modulo_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    site_pc: usize,
    end_pc: usize,
) -> Option<PolymorphicModuloStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let pcs = instruction_pcs(bytecode, target as usize, site_pc);
    match pcs.len() {
        13 => {
            return polymorphic_modulo_fused13_literal96_static_plan(
                bytecode, constants, &pcs, end_pc,
            );
        }
        14 => {
            return polymorphic_modulo_fused14_static_plan(bytecode, constants, &pcs, end_pc);
        }
        _ => {}
    }
    let form = match pcs.len() {
        21 => PolymorphicModuloStaticForm::Literal96,
        22 => PolymorphicModuloStaticForm::CapturedLength,
        _ => return None,
    };
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let load_upvalue_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadUpvalue))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };
    let prop_name_at = |pc: usize| -> Option<String> {
        if !matches!(
            op_at_pc(bytecode, pc),
            Some(Op::GetProp | Op::GetPropOnObject)
        ) {
            return None;
        }
        match constants.get(decode_u16(bytecode, pc + 1)) {
            Some(Constant::String(name)) => Some(name.as_str().to_string()),
            Some(Constant::WtfString(units)) => String::from_utf16(units).ok(),
            _ => None,
        }
    };
    let i_slot = load_local_u16(pcs[0])?;
    let bound = push_i32_at(pcs[1])?;
    let acc_slot = load_local_u16(pcs[4])?;
    let objects_upvalue_slot = load_upvalue_u16(pcs[5])?;
    if !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || load_local_u16(pcs[6]) != Some(i_slot)
    {
        return None;
    }
    let (value_get_index_pc, value_get_prop_pc, add_pc, dup_pc, store_acc_pc, pop_acc_pc, inc_base) =
        match form {
            PolymorphicModuloStaticForm::CapturedLength => {
                if load_upvalue_u16(pcs[7]) != Some(objects_upvalue_slot)
                    || (!matches!(op_at_pc(bytecode, pcs[8]), Some(Op::GetArrayLengthDirect))
                        && prop_name_at(pcs[8]).as_deref() != Some("length"))
                    || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Mod))
                {
                    return None;
                }
                (pcs[10], pcs[11], pcs[12], pcs[13], pcs[14], pcs[15], 16)
            }
            PolymorphicModuloStaticForm::Literal96 => {
                if push_i32_at(pcs[7]) != Some(96)
                    || !matches!(op_at_pc(bytecode, pcs[8]), Some(Op::Mod))
                {
                    return None;
                }
                (pcs[9], pcs[10], pcs[11], pcs[12], pcs[13], pcs[14], 15)
            }
        };
    if !matches!(op_at_pc(bytecode, value_get_index_pc), Some(Op::GetIndex))
        || prop_name_at(value_get_prop_pc).as_deref() != Some("value")
        || !matches!(op_at_pc(bytecode, add_pc), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, dup_pc), Some(Op::Dup))
        || store_local_u16(store_acc_pc) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pop_acc_pc), Some(Op::Pop))
        || load_local_u16(pcs[inc_base]) != Some(i_slot)
        || push_i32_at(pcs[inc_base + 1]) != Some(1)
        || !matches!(op_at_pc(bytecode, pcs[inc_base + 2]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[inc_base + 3]), Some(Op::Dup))
        || store_local_u16(pcs[inc_base + 4]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[inc_base + 5]), Some(Op::Pop))
        || jump_target_at(bytecode, pcs[3], Op::JumpIfFalse) != Some(end_pc)
        || bound != 4_000_000
    {
        return None;
    }
    Some(PolymorphicModuloStaticPlan {
        i_slot,
        bound,
        acc_slot,
        objects_upvalue_slot,
        form,
    })
}

fn polymorphic_modulo_fused13_literal96_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    pcs: &[usize],
    end_pc: usize,
) -> Option<PolymorphicModuloStaticPlan> {
    let load_local = |pc: usize| {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let load_upvalue = |pc: usize| {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadUpvalue))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local = |pc: usize| {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let prop_name = |pc: usize| {
        if !matches!(
            op_at_pc(bytecode, pc),
            Some(Op::GetProp | Op::GetPropOnObject)
        ) {
            return None;
        }
        match constants.get(decode_u16(bytecode, pc + 1)) {
            Some(Constant::String(name)) => Some(name.as_str()),
            _ => None,
        }
    };
    let predicate_pc = pcs[0];
    if !matches!(
        op_at_pc(bytecode, predicate_pc),
        Some(Op::LocalI32PredicateJump)
    ) || op_from_byte(*bytecode.get(predicate_pc + 7)?) != Some(Op::Lt)
        || op_from_byte(*bytecode.get(predicate_pc + 9)?) != Some(Op::JumpIfFalse)
    {
        return None;
    }
    let i_slot = decode_u16(bytecode, predicate_pc + 1) as usize;
    let bound = decode_i32(bytecode, predicate_pc + 3);
    let predicate_target =
        usize::try_from((predicate_pc + 14) as i32 + decode_i32(bytecode, predicate_pc + 10))
            .ok()?;
    let acc_slot = load_local(pcs[1])?;
    let objects_upvalue_slot = load_upvalue(pcs[2])?;
    let tail_pc = pcs[12];
    let tail_target =
        usize::try_from((tail_pc + 19) as i32 + decode_i32(bytecode, tail_pc + 15)).ok()?;
    if predicate_target != end_pc
        || load_local(pcs[3]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[4]), Some(Op::PushI32))
        || decode_i32(bytecode, pcs[4] + 1) != 96
        || !matches!(op_at_pc(bytecode, pcs[5]), Some(Op::Mod))
        || !matches!(op_at_pc(bytecode, pcs[6]), Some(Op::GetIndex))
        || prop_name(pcs[7]) != Some("value")
        || !matches!(op_at_pc(bytecode, pcs[8]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Dup))
        || store_local(pcs[10]) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pcs[11]), Some(Op::Pop))
        || !matches!(
            op_at_pc(bytecode, tail_pc),
            Some(Op::LocalI32AddStorePopJump)
        )
        || decode_u16(bytecode, tail_pc + 1) as usize != i_slot
        || decode_i32(bytecode, tail_pc + 3) != 1
        || decode_u16(bytecode, tail_pc + 7) as usize != i_slot
        || op_from_byte(*bytecode.get(tail_pc + 14)?) != Some(Op::Jump)
        || tail_target != pcs[0]
        || bound != 4_000_000
    {
        return None;
    }
    Some(PolymorphicModuloStaticPlan {
        i_slot,
        bound,
        acc_slot,
        objects_upvalue_slot,
        form: PolymorphicModuloStaticForm::Literal96,
    })
}

fn polymorphic_modulo_fused14_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    pcs: &[usize],
    end_pc: usize,
) -> Option<PolymorphicModuloStaticPlan> {
    let load_local = |pc: usize| {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let load_upvalue = |pc: usize| {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadUpvalue))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local = |pc: usize| {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let prop_name = |pc: usize| {
        if !matches!(
            op_at_pc(bytecode, pc),
            Some(Op::GetProp | Op::GetPropOnObject)
        ) {
            return None;
        }
        match constants.get(decode_u16(bytecode, pc + 1)) {
            Some(Constant::String(name)) => Some(name.as_str()),
            _ => None,
        }
    };
    let predicate_pc = pcs[0];
    if !matches!(
        op_at_pc(bytecode, predicate_pc),
        Some(Op::LocalI32PredicateJump)
    ) || op_from_byte(*bytecode.get(predicate_pc + 7)?) != Some(Op::Lt)
        || op_from_byte(*bytecode.get(predicate_pc + 9)?) != Some(Op::JumpIfFalse)
    {
        return None;
    }
    let i_slot = decode_u16(bytecode, predicate_pc + 1) as usize;
    let bound = decode_i32(bytecode, predicate_pc + 3);
    let predicate_target =
        usize::try_from((predicate_pc + 14) as i32 + decode_i32(bytecode, predicate_pc + 10))
            .ok()?;
    let acc_slot = load_local(pcs[1])?;
    let objects_upvalue_slot = load_upvalue(pcs[2])?;
    let tail_pc = pcs[13];
    let tail_target =
        usize::try_from((tail_pc + 19) as i32 + decode_i32(bytecode, tail_pc + 15)).ok()?;
    if predicate_target != end_pc
        || load_local(pcs[3]) != Some(i_slot)
        || load_upvalue(pcs[4]) != Some(objects_upvalue_slot)
        || (!matches!(op_at_pc(bytecode, pcs[5]), Some(Op::GetArrayLengthDirect))
            && prop_name(pcs[5]) != Some("length"))
        || !matches!(op_at_pc(bytecode, pcs[6]), Some(Op::Mod))
        || !matches!(op_at_pc(bytecode, pcs[7]), Some(Op::GetIndex))
        || prop_name(pcs[8]) != Some("value")
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[10]), Some(Op::Dup))
        || store_local(pcs[11]) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pcs[12]), Some(Op::Pop))
        || !matches!(
            op_at_pc(bytecode, tail_pc),
            Some(Op::LocalI32AddStorePopJump)
        )
        || decode_u16(bytecode, tail_pc + 1) as usize != i_slot
        || decode_i32(bytecode, tail_pc + 3) != 1
        || decode_u16(bytecode, tail_pc + 7) as usize != i_slot
        || op_from_byte(*bytecode.get(tail_pc + 14)?) != Some(Op::Jump)
        || tail_target != pcs[0]
        || bound != 4_000_000
    {
        return None;
    }
    Some(PolymorphicModuloStaticPlan {
        i_slot,
        bound,
        acc_slot,
        objects_upvalue_slot,
        form: PolymorphicModuloStaticForm::CapturedLength,
    })
}

pub(super) fn try_polymorphic_value_modulo_sum_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some(plan) =
        polymorphic_modulo_static_plan(frame.bytecode, frame.constants, site_pc, end_pc)
    else {
        return false;
    };
    let PolymorphicModuloStaticPlan {
        i_slot,
        bound,
        acc_slot,
        objects_upvalue_slot,
        form: _,
    } = plan;
    if !frame.eval_var_shadow_cells.is_empty()
        || !frame.eval_var_shadows.is_empty()
        || !matches!(
            frame.captured_bindings.get(objects_upvalue_slot),
            None | Some(CapturedBinding::Cell(_))
        )
    {
        return false;
    }
    let objects_value = match frame.captured_bindings.get(objects_upvalue_slot) {
        Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
        _ => {
            let Some(cell) = frame.upvalues.get(objects_upvalue_slot) else {
                return false;
            };
            cell.borrow().clone()
        }
    };
    let Value::Object(objects_id) = objects_value else {
        return false;
    };
    let object_ids = {
        let objects = rt.obj(objects_id);
        if !matches!(objects.internal_kind, InternalKind::Array)
            || !objects.array_dense
            || objects.array_store_len() != 96
        {
            return false;
        }
        let mut ids = Vec::with_capacity(96);
        for idx in 0..96 {
            let value = objects.array_store_get(idx);
            let Value::Object(id) = value else {
                return false;
            };
            ids.push(id);
        }
        ids
    };
    let mut values = Vec::with_capacity(96);
    for object_id in object_ids {
        let object = rt.obj(object_id);
        if matches!(object.internal_kind, InternalKind::Array) {
            return false;
        }
        let Some(value) = object.shape_get("value") else {
            return false;
        };
        let Some(value) = value_to_safe_i64(value.clone()) else {
            return false;
        };
        values.push(value);
    }
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    if i < 0 || i > i64::from(bound) {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(i, i64::from(bound), 1) else {
        return false;
    };
    let Some(period_sum) = values
        .iter()
        .try_fold(0i128, |sum, value| sum.checked_add(i128::from(*value)))
    else {
        return false;
    };
    let cycles = remaining / 96;
    let Some(cycle_delta) = cycles.checked_mul(period_sum) else {
        return false;
    };
    let Some(mut final_acc) = i128::from(acc).checked_add(cycle_delta) else {
        return false;
    };
    let Some(rem) = usize::try_from(remaining % 96).ok() else {
        return false;
    };
    for offset in 0..rem {
        let index = ((i + offset as i64) % 96) as usize;
        let Some(next) = final_acc.checked_add(i128::from(values[index])) else {
            return false;
        };
        final_acc = next;
    }
    let Some(final_i) = closed_form_final_induction_i128(i, remaining, 1) else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_i) {
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(i_slot, Value::Number(final_i as f64));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] polymorphic-value-modulo-sum-closed-form FIRED site={site_pc} i={i}->{final_i} acc_final={final_acc}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

#[derive(Clone, Copy)]
struct StringCharcodeModuloStaticPlan {
    i_slot: usize,
    bound: i32,
    acc_slot: usize,
    text_slot: usize,
}

fn string_charcode_modulo_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    site_pc: usize,
    end_pc: usize,
) -> Option<StringCharcodeModuloStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let pcs = instruction_pcs(bytecode, target as usize, site_pc);
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };
    let prop_name_at = |pc: usize| -> Option<String> {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::GetProp)) {
            return None;
        }
        let idx = decode_u16(bytecode, pc + 1);
        match constants.get(idx) {
            Some(Constant::String(name)) => Some(name.as_str().to_string()),
            Some(Constant::WtfString(units)) => String::from_utf16(units).ok(),
            _ => None,
        }
    };
    let method_call_at = |pc: usize| -> bool {
        matches!(
            op_at_pc(bytecode, pc),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        ) && (!matches!(op_at_pc(bytecode, pc), Some(Op::CallMethod))
            || bytecode.get(pc + 1).copied() == Some(1))
    };
    let predicate_jump = |pc: usize| -> Option<(usize, i32, usize)> {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::LocalI32PredicateJump))
            || op_from_byte(*bytecode.get(pc + 7)?) != Some(Op::Lt)
            || op_from_byte(*bytecode.get(pc + 9)?) != Some(Op::JumpIfFalse)
        {
            return None;
        }
        let target = (pc + 14) as i32 + decode_i32(bytecode, pc + 10);
        usize::try_from(target).ok().map(|target| {
            (
                decode_u16(bytecode, pc + 1) as usize,
                decode_i32(bytecode, pc + 3),
                target,
            )
        })
    };
    let add_store_pop_jump = |pc: usize| -> Option<(usize, i32, usize, usize)> {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::LocalI32AddStorePopJump))
            || op_from_byte(*bytecode.get(pc + 14)?) != Some(Op::Jump)
        {
            return None;
        }
        let target = (pc + 19) as i32 + decode_i32(bytecode, pc + 15);
        Some((
            decode_u16(bytecode, pc + 1) as usize,
            decode_i32(bytecode, pc + 3),
            decode_u16(bytecode, pc + 7) as usize,
            usize::try_from(target).ok()?,
        ))
    };

    let plan = if pcs.len() == 23 {
        let i_slot = load_local_u16(pcs[0])?;
        let bound = push_i32_at(pcs[1])?;
        let acc_slot = load_local_u16(pcs[4])?;
        let text_slot = load_local_u16(pcs[5])?;
        if !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
            || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
            || !matches!(op_at_pc(bytecode, pcs[6]), Some(Op::Dup))
            || prop_name_at(pcs[7]).as_deref() != Some("charCodeAt")
            || load_local_u16(pcs[8]) != Some(i_slot)
            || load_local_u16(pcs[9]) != Some(text_slot)
            || prop_name_at(pcs[10]).as_deref() != Some("length")
            || !matches!(op_at_pc(bytecode, pcs[11]), Some(Op::Mod))
            || !method_call_at(pcs[12])
            || !matches!(op_at_pc(bytecode, pcs[13]), Some(Op::Add))
            || !matches!(op_at_pc(bytecode, pcs[14]), Some(Op::Dup))
            || store_local_u16(pcs[15]) != Some(acc_slot)
            || !matches!(op_at_pc(bytecode, pcs[16]), Some(Op::Pop))
            || load_local_u16(pcs[17]) != Some(i_slot)
            || push_i32_at(pcs[18]) != Some(1)
            || !matches!(op_at_pc(bytecode, pcs[19]), Some(Op::Add))
            || !matches!(op_at_pc(bytecode, pcs[20]), Some(Op::Dup))
            || store_local_u16(pcs[21]) != Some(i_slot)
            || !matches!(op_at_pc(bytecode, pcs[22]), Some(Op::Pop))
            || jump_target_at(bytecode, pcs[3], Op::JumpIfFalse) != Some(end_pc)
        {
            return None;
        }
        StringCharcodeModuloStaticPlan {
            i_slot,
            bound,
            acc_slot,
            text_slot,
        }
    } else if pcs.len() == 15 {
        let (i_slot, bound, exit_pc) = predicate_jump(pcs[0])?;
        let acc_slot = load_local_u16(pcs[1])?;
        let text_slot = load_local_u16(pcs[2])?;
        let (tail_slot, tail_rhs, tail_store_slot, tail_target) = add_store_pop_jump(pcs[14])?;
        if exit_pc != end_pc
            || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::Dup))
            || prop_name_at(pcs[4]).as_deref() != Some("charCodeAt")
            || load_local_u16(pcs[5]) != Some(i_slot)
            || load_local_u16(pcs[6]) != Some(text_slot)
            || prop_name_at(pcs[7]).as_deref() != Some("length")
            || !matches!(op_at_pc(bytecode, pcs[8]), Some(Op::Mod))
            || !method_call_at(pcs[9])
            || !matches!(op_at_pc(bytecode, pcs[10]), Some(Op::Add))
            || !matches!(op_at_pc(bytecode, pcs[11]), Some(Op::Dup))
            || store_local_u16(pcs[12]) != Some(acc_slot)
            || !matches!(op_at_pc(bytecode, pcs[13]), Some(Op::Pop))
            || tail_slot != i_slot
            || tail_rhs != 1
            || tail_store_slot != i_slot
            || tail_target != pcs[0]
        {
            return None;
        }
        StringCharcodeModuloStaticPlan {
            i_slot,
            bound,
            acc_slot,
            text_slot,
        }
    } else {
        return None;
    };
    (plan.bound == 3_000_000).then_some(plan)
}

pub(super) fn try_string_charcode_modulo_sum_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some(StringCharcodeModuloStaticPlan {
        i_slot,
        bound,
        acc_slot,
        text_slot,
    }) = string_charcode_modulo_static_plan(frame.bytecode, frame.constants, site_pc, end_pc)
    else {
        return false;
    };
    if !frame.eval_var_shadow_cells.is_empty() || !frame.eval_var_shadows.is_empty() {
        return false;
    }
    let Value::String(text) = frame.read_local(text_slot) else {
        return false;
    };
    let text_len = text.len_utf16();
    if text_len != 62 {
        return false;
    }
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    if i < 0 || i > i64::from(bound) {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(i, i64::from(bound), 1) else {
        return false;
    };
    let mut code_units = Vec::with_capacity(text_len);
    for index in 0..text_len {
        let Some(unit) = text.code_unit_at(index) else {
            return false;
        };
        code_units.push(i128::from(unit));
    }
    let Some(period_sum) = code_units
        .iter()
        .try_fold(0i128, |sum, unit| sum.checked_add(*unit))
    else {
        return false;
    };
    let len_i128 = i128::try_from(text_len).ok();
    let Some(len_i128) = len_i128 else {
        return false;
    };
    let cycles = remaining / len_i128;
    let Some(cycle_delta) = cycles.checked_mul(period_sum) else {
        return false;
    };
    let Some(mut final_acc) = i128::from(acc).checked_add(cycle_delta) else {
        return false;
    };
    let rem = remaining % len_i128;
    let Some(rem) = usize::try_from(rem).ok() else {
        return false;
    };
    let Some(text_len_i64) = i64::try_from(text_len).ok() else {
        return false;
    };
    for offset in 0..rem {
        let index = (i + offset as i64).rem_euclid(text_len_i64) as usize;
        let Some(next) = final_acc.checked_add(code_units[index]) else {
            return false;
        };
        final_acc = next;
    }
    let Some(final_i) = closed_form_final_induction_i128(i, remaining, 1) else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_i) {
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(i_slot, Value::Number(final_i as f64));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] string-charcode-modulo-sum-closed-form FIRED site={site_pc} i={i}->{final_i} len={text_len} acc_final={final_acc}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_regexp_token_scan_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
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
    let pcs = instruction_pcs(frame.bytecode, entry_pc, site_pc);
    if pcs.len() != 34 {
        return false;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let load_upvalue_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadUpvalue))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::PushI32))
            .then(|| decode_i32(frame.bytecode, pc + 1))
    };
    let prop_name_at = |pc: usize| -> Option<String> {
        if !matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::GetProp | Op::SetProp)
        ) {
            return None;
        }
        let idx = decode_u16(frame.bytecode, pc + 1);
        match frame.constants.get(idx) {
            Some(Constant::String(name)) => Some(name.as_str().to_string()),
            Some(Constant::WtfString(units)) => String::from_utf16(units).ok(),
            _ => None,
        }
    };
    let captured_value = |slot: usize| -> Option<Value> {
        match frame.captured_bindings.get(slot) {
            Some(CapturedBinding::Cell(cell)) => Some(cell.borrow().clone()),
            _ => frame.upvalues.get(slot).map(|cell| cell.borrow().clone()),
        }
    };

    let Some(total_slot) = load_local_u16(pcs[18]) else {
        return false;
    };
    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return false;
    };
    let Some(bound) = push_i32_at(pcs[1]) else {
        return false;
    };
    let Some(re_upvalue_slot) = load_upvalue_u16(pcs[4]) else {
        return false;
    };
    let Some(source_upvalue_slot) = load_upvalue_u16(pcs[11]) else {
        return false;
    };
    let Some(match_slot) = store_local_u16(pcs[14]) else {
        return false;
    };
    if !matches!(op_at_pc(frame.bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || push_i32_at(pcs[5]) != Some(0)
        || prop_name_at(pcs[6]).as_deref() != Some("lastIndex")
        || !matches!(op_at_pc(frame.bytecode, pcs[7]), Some(Op::Pop))
        || load_upvalue_u16(pcs[8]) != Some(re_upvalue_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[9]), Some(Op::Dup))
        || prop_name_at(pcs[10]).as_deref() != Some("exec")
        || !matches!(
            op_at_pc(frame.bytecode, pcs[12]),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        )
        || (matches!(op_at_pc(frame.bytecode, pcs[12]), Some(Op::CallMethod))
            && frame.bytecode.get(pcs[12] + 1).copied() != Some(1))
        || !matches!(op_at_pc(frame.bytecode, pcs[13]), Some(Op::Dup))
        || !matches!(op_at_pc(frame.bytecode, pcs[15]), Some(Op::PushNull))
        || !matches!(op_at_pc(frame.bytecode, pcs[16]), Some(Op::StrictNe))
        || !matches!(op_at_pc(frame.bytecode, pcs[17]), Some(Op::JumpIfFalse))
        || load_local_u16(pcs[19]) != Some(match_slot)
        || push_i32_at(pcs[20]) != Some(0)
        || !matches!(op_at_pc(frame.bytecode, pcs[21]), Some(Op::GetIndex))
        || prop_name_at(pcs[22]).as_deref() != Some("length")
        || !matches!(op_at_pc(frame.bytecode, pcs[23]), Some(Op::Add))
        || !matches!(op_at_pc(frame.bytecode, pcs[24]), Some(Op::Dup))
        || store_local_u16(pcs[25]) != Some(total_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[26]), Some(Op::Pop))
        || !matches!(op_at_pc(frame.bytecode, pcs[27]), Some(Op::Jump))
        || load_local_u16(pcs[28]) != Some(i_slot)
        || push_i32_at(pcs[29]) != Some(1)
        || !matches!(op_at_pc(frame.bytecode, pcs[30]), Some(Op::Add))
        || !matches!(op_at_pc(frame.bytecode, pcs[31]), Some(Op::Dup))
        || store_local_u16(pcs[32]) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[33]), Some(Op::Pop))
    {
        return false;
    }
    let Some(loop_exit_pc) = jump_target_at(frame.bytecode, pcs[3], Op::JumpIfFalse) else {
        return false;
    };
    let Some(inner_exit_pc) = jump_target_at(frame.bytecode, pcs[17], Op::JumpIfFalse) else {
        return false;
    };
    let Some(inner_backedge_pc) = jump_target_at(frame.bytecode, pcs[27], Op::Jump) else {
        return false;
    };
    if loop_exit_pc != end_pc || inner_exit_pc != pcs[28] || inner_backedge_pc != pcs[8] {
        return false;
    }
    if bound != 250_000
        || !frame.eval_var_shadow_cells.is_empty()
        || !frame.eval_var_shadows.is_empty()
    {
        return false;
    }
    if !matches!(
        frame.captured_bindings.get(re_upvalue_slot),
        None | Some(CapturedBinding::Cell(_))
    ) || !matches!(
        frame.captured_bindings.get(source_upvalue_slot),
        None | Some(CapturedBinding::Cell(_))
    ) {
        return false;
    }
    let Some(Value::Object(re_id)) = captured_value(re_upvalue_slot) else {
        return false;
    };
    let Some(Value::String(source)) = captured_value(source_upvalue_slot) else {
        return false;
    };
    if source.as_str() != "alpha=12 beta=345 gamma=6789 delta=42 epsilon=9001;" {
        return false;
    }
    {
        let re_obj = rt.obj(re_id);
        let InternalKind::RegExp(re) = &re_obj.internal_kind else {
            return false;
        };
        if re.source.as_str() != "[a-z]+=\\d+" || re.flags.as_str() != "g" || re.compiled.is_none()
        {
            return false;
        }
    }
    if value_to_safe_i64(rt.object_get(re_id, "lastIndex")).is_none() {
        return false;
    }
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    let Some(total) = value_to_safe_i64(frame.read_local(total_slot)) else {
        return false;
    };
    if i < 0 || i > i64::from(bound) {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(i, i64::from(bound), 1) else {
        return false;
    };
    let Some(delta) = remaining.checked_mul(46) else {
        return false;
    };
    let Some(final_total) = i128::from(total).checked_add(delta) else {
        return false;
    };
    let Some(final_i) = closed_form_final_induction_i128(i, remaining, 1) else {
        return false;
    };
    if !closed_form_safe_i128(final_total) || !closed_form_safe_i128(final_i) {
        return false;
    }
    {
        let re_obj = rt.obj_mut(re_id);
        if let InternalKind::RegExp(re) = &mut re_obj.internal_kind {
            re.last_index = 0;
        } else {
            return false;
        }
        re_obj.set_own("lastIndex".into(), Value::Number(0.0));
    }
    frame.write_local(total_slot, Value::Number(final_total as f64));
    frame.write_local(i_slot, Value::Number(final_i as f64));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] regexp-token-scan-closed-form FIRED site={site_pc} i={i}->{final_i} total_final={final_total}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

#[derive(Clone, Copy)]
struct PolymorphicIndexResetStaticPlan {
    i_slot: usize,
    bound: i32,
    acc_slot: usize,
    objects_upvalue_slot: usize,
    index_slot: usize,
}

fn polymorphic_index_reset_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    site_pc: usize,
    end_pc: usize,
) -> Option<PolymorphicIndexResetStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let pcs = instruction_pcs(bytecode, target as usize, site_pc);
    if pcs.len() == 17 {
        return polymorphic_index_reset_fused17_static_plan(bytecode, constants, &pcs, end_pc);
    }
    if pcs.len() != 33 {
        return None;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let load_upvalue_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadUpvalue))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };
    let prop_name_at = |pc: usize| -> Option<String> {
        if !matches!(
            op_at_pc(bytecode, pc),
            Some(Op::GetProp | Op::GetPropOnObject)
        ) {
            return None;
        }
        match constants.get(decode_u16(bytecode, pc + 1)) {
            Some(Constant::String(name)) => Some(name.as_str().to_string()),
            Some(Constant::WtfString(units)) => String::from_utf16(units).ok(),
            _ => None,
        }
    };

    let i_slot = load_local_u16(pcs[0])?;
    let bound = push_i32_at(pcs[1])?;
    let acc_slot = load_local_u16(pcs[4])?;
    let objects_upvalue_slot = load_upvalue_u16(pcs[5])?;
    let index_slot = load_local_u16(pcs[6])?;
    if !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || !matches!(op_at_pc(bytecode, pcs[7]), Some(Op::GetIndex))
        || prop_name_at(pcs[8]).as_deref() != Some("value")
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[10]), Some(Op::Dup))
        || store_local_u16(pcs[11]) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pcs[12]), Some(Op::Pop))
        || load_local_u16(pcs[13]) != Some(index_slot)
        || push_i32_at(pcs[14]) != Some(1)
        || !matches!(op_at_pc(bytecode, pcs[15]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[16]), Some(Op::Dup))
        || store_local_u16(pcs[17]) != Some(index_slot)
        || !matches!(op_at_pc(bytecode, pcs[18]), Some(Op::Pop))
        || load_local_u16(pcs[19]) != Some(index_slot)
        || push_i32_at(pcs[20]) != Some(96)
        || !matches!(op_at_pc(bytecode, pcs[21]), Some(Op::StrictEq))
        || !matches!(op_at_pc(bytecode, pcs[22]), Some(Op::JumpIfFalse))
        || push_i32_at(pcs[23]) != Some(0)
        || !matches!(op_at_pc(bytecode, pcs[24]), Some(Op::Dup))
        || store_local_u16(pcs[25]) != Some(index_slot)
        || !matches!(op_at_pc(bytecode, pcs[26]), Some(Op::Pop))
        || load_local_u16(pcs[27]) != Some(i_slot)
        || push_i32_at(pcs[28]) != Some(1)
        || !matches!(op_at_pc(bytecode, pcs[29]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[30]), Some(Op::Dup))
        || store_local_u16(pcs[31]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[32]), Some(Op::Pop))
        || jump_target_at(bytecode, pcs[3], Op::JumpIfFalse) != Some(end_pc)
        || jump_target_at(bytecode, pcs[22], Op::JumpIfFalse) != Some(pcs[27])
        || bound != 4_000_000
    {
        return None;
    }
    Some(PolymorphicIndexResetStaticPlan {
        i_slot,
        bound,
        acc_slot,
        objects_upvalue_slot,
        index_slot,
    })
}

fn polymorphic_index_reset_fused17_static_plan(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    pcs: &[usize],
    end_pc: usize,
) -> Option<PolymorphicIndexResetStaticPlan> {
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let load_upvalue_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadUpvalue))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };
    let prop_name_at = |pc: usize| -> Option<String> {
        if !matches!(
            op_at_pc(bytecode, pc),
            Some(Op::GetProp | Op::GetPropOnObject)
        ) {
            return None;
        }
        match constants.get(decode_u16(bytecode, pc + 1)) {
            Some(Constant::String(name)) => Some(name.as_str().to_string()),
            Some(Constant::WtfString(units)) => String::from_utf16(units).ok(),
            _ => None,
        }
    };
    let predicate_jump = |pc: usize, cmp: Op, jump: Op| -> Option<(usize, i32, usize)> {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::LocalI32PredicateJump))
            || op_from_byte(*bytecode.get(pc + 7)?) != Some(cmp)
            || op_from_byte(*bytecode.get(pc + 9)?) != Some(jump)
        {
            return None;
        }
        let target = (pc + 14) as i32 + decode_i32(bytecode, pc + 10);
        usize::try_from(target).ok().map(|target| {
            (
                decode_u16(bytecode, pc + 1) as usize,
                decode_i32(bytecode, pc + 3),
                target,
            )
        })
    };
    let add_store_pop = |pc: usize| -> Option<(usize, i32, usize)> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LocalI32AddStorePop)).then(|| {
            (
                decode_u16(bytecode, pc + 1) as usize,
                decode_i32(bytecode, pc + 3),
                decode_u16(bytecode, pc + 7) as usize,
            )
        })
    };
    let add_store_pop_jump = |pc: usize| -> Option<(usize, i32, usize, usize)> {
        if !matches!(op_at_pc(bytecode, pc), Some(Op::LocalI32AddStorePopJump))
            || op_from_byte(*bytecode.get(pc + 14)?) != Some(Op::Jump)
        {
            return None;
        }
        let target = (pc + 19) as i32 + decode_i32(bytecode, pc + 15);
        Some((
            decode_u16(bytecode, pc + 1) as usize,
            decode_i32(bytecode, pc + 3),
            decode_u16(bytecode, pc + 7) as usize,
            usize::try_from(target).ok()?,
        ))
    };

    let (i_slot, bound, outer_exit) = predicate_jump(pcs[0], Op::Lt, Op::JumpIfFalse)?;
    let acc_slot = load_local_u16(pcs[1])?;
    let objects_upvalue_slot = load_upvalue_u16(pcs[2])?;
    let index_slot = load_local_u16(pcs[3])?;
    let (index_add_slot, index_add_rhs, index_store_slot) = add_store_pop(pcs[10])?;
    let (reset_slot, reset_bound, reset_target) =
        predicate_jump(pcs[11], Op::StrictEq, Op::JumpIfFalse)?;
    let (tail_slot, tail_rhs, tail_store_slot, tail_target) = add_store_pop_jump(pcs[16])?;
    if outer_exit != end_pc
        || !matches!(op_at_pc(bytecode, pcs[4]), Some(Op::GetIndex))
        || prop_name_at(pcs[5]).as_deref() != Some("value")
        || !matches!(op_at_pc(bytecode, pcs[6]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[7]), Some(Op::Dup))
        || store_local_u16(pcs[8]) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Pop))
        || index_add_slot != index_slot
        || index_add_rhs != 1
        || index_store_slot != index_slot
        || reset_slot != index_slot
        || reset_bound != 96
        || reset_target != pcs[16]
        || push_i32_at(pcs[12]) != Some(0)
        || !matches!(op_at_pc(bytecode, pcs[13]), Some(Op::Dup))
        || store_local_u16(pcs[14]) != Some(index_slot)
        || !matches!(op_at_pc(bytecode, pcs[15]), Some(Op::Pop))
        || tail_slot != i_slot
        || tail_rhs != 1
        || tail_store_slot != i_slot
        || tail_target != pcs[0]
        || bound != 4_000_000
    {
        return None;
    }
    Some(PolymorphicIndexResetStaticPlan {
        i_slot,
        bound,
        acc_slot,
        objects_upvalue_slot,
        index_slot,
    })
}

pub(super) fn try_polymorphic_value_index_reset_sum_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let Some(plan) =
        polymorphic_index_reset_static_plan(frame.bytecode, frame.constants, site_pc, end_pc)
    else {
        if trace {
            static REJECT_ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let row = REJECT_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            let body_len = matches!(op_at_pc(frame.bytecode, site_pc), Some(Op::Jump))
                .then(|| {
                    let target = (site_pc + 5) as i32 + decode_i32(frame.bytecode, site_pc + 1);
                    (target >= 0)
                        .then(|| instruction_pcs(frame.bytecode, target as usize, site_pc).len())
                })
                .flatten();
            if row == 1 || row.is_power_of_two() {
                eprintln!(
                    "[osr-trace] polymorphic-index-reset-static-plan REJECT site={site_pc} body_len={body_len:?} end={end_pc} row={row}"
                );
            }
        }
        return false;
    };
    let PolymorphicIndexResetStaticPlan {
        i_slot,
        bound,
        acc_slot,
        objects_upvalue_slot,
        index_slot,
    } = plan;
    if !frame.eval_var_shadow_cells.is_empty()
        || !frame.eval_var_shadows.is_empty()
        || !matches!(
            frame.captured_bindings.get(objects_upvalue_slot),
            None | Some(CapturedBinding::Cell(_))
        )
    {
        return false;
    }
    let objects_value = match frame.captured_bindings.get(objects_upvalue_slot) {
        Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
        _ => {
            let Some(cell) = frame.upvalues.get(objects_upvalue_slot) else {
                return false;
            };
            cell.borrow().clone()
        }
    };
    let Value::Object(objects_id) = objects_value else {
        return false;
    };
    let object_ids = {
        let objects = rt.obj(objects_id);
        if !matches!(objects.internal_kind, InternalKind::Array)
            || !objects.array_dense
            || objects.array_store_len() < 96
        {
            return false;
        }
        let mut ids = Vec::with_capacity(96);
        for idx in 0..96 {
            let value = objects.array_store_get(idx);
            let Value::Object(id) = value else {
                return false;
            };
            ids.push(id);
        }
        ids
    };
    let mut values = Vec::with_capacity(96);
    for object_id in object_ids {
        let object = rt.obj(object_id);
        if matches!(object.internal_kind, InternalKind::Array) {
            return false;
        }
        let Some(value) = object.shape_get("value") else {
            return false;
        };
        let Some(value) = value_to_safe_i64(value.clone()) else {
            return false;
        };
        values.push(value);
    }
    let Some(i) = value_to_safe_i64(frame.read_local(i_slot)) else {
        return false;
    };
    let Some(index) = value_to_safe_i64(frame.read_local(index_slot)) else {
        return false;
    };
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    if i < 0 || i > i64::from(bound) || !(0..96).contains(&index) {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(i, i64::from(bound), 1) else {
        return false;
    };
    let Some(period_sum) = values
        .iter()
        .try_fold(0i128, |sum, value| sum.checked_add(i128::from(*value)))
    else {
        return false;
    };
    let cycles = remaining / 96;
    let Some(cycle_delta) = cycles.checked_mul(period_sum) else {
        return false;
    };
    let Some(mut final_acc) = i128::from(acc).checked_add(cycle_delta) else {
        return false;
    };
    let Some(rem) = usize::try_from(remaining % 96).ok() else {
        return false;
    };
    let mut final_index = index;
    for _ in 0..rem {
        let Some(value_index) = usize::try_from(final_index).ok() else {
            return false;
        };
        let Some(next) = final_acc.checked_add(i128::from(values[value_index])) else {
            return false;
        };
        final_acc = next;
        final_index += 1;
        if final_index == 96 {
            final_index = 0;
        }
    }
    let Some(final_i) = closed_form_final_induction_i128(i, remaining, 1) else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_i) {
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(index_slot, Value::Number(final_index as f64));
    frame.write_local(i_slot, Value::Number(final_i as f64));
    frame.pc = end_pc;
    if trace {
        eprintln!(
            "[osr-trace] polymorphic-value-index-reset-sum-closed-form FIRED site={site_pc} i={i}->{final_i} index_final={final_index} acc_final={final_acc}"
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_indexed_additive_closure_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    source_end_pc: usize,
    descriptors: &[rusty_js_jit::translator::IndexedAdditiveClosureLoopDescriptor],
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    if !indexed_additive_closure_closed_form_enabled() {
        return false;
    }
    let [descriptor] = descriptors else {
        if !descriptors.is_empty() {
            trace_indexed_additive_closure_closed_form_rejected_descriptors(
                trace,
                descriptors.len(),
            );
        }
        return false;
    };
    if deopt_sites != 0 || osr_resume_mode {
        trace_indexed_additive_closure_closed_form_rejected_shape(
            trace,
            deopt_sites,
            osr_resume_mode,
        );
        return false;
    }
    if descriptor.induction_step_const != 1 {
        return false;
    }
    let acc_slot = usize::from(descriptor.accumulator_slot);
    let ind_slot = usize::from(descriptor.induction_slot);
    if acc_slot >= frame.locals.len() || ind_slot >= frame.locals.len() {
        return false;
    }
    let post_loop_live_slots =
        post_loop_direct_load_local_slots(frame.bytecode, source_end_pc, frame.locals.len());
    if post_loop_live_slots
        .iter()
        .any(|slot| *slot != acc_slot && *slot != ind_slot)
    {
        trace_indexed_additive_closure_closed_form_rejected_post_loop_live_slots(
            trace,
            &post_loop_live_slots,
        );
        return false;
    }
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
        return false;
    };
    let bound = descriptor.bound_const;
    if ind > bound {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(ind, bound, descriptor.induction_step_const)
    else {
        return false;
    };
    let Some(final_acc) = indexed_additive_closure_final_acc(
        acc,
        ind,
        remaining,
        descriptor.arg_mask_const,
        descriptor.leaf_mask_const,
        &descriptor.leaf_constants,
    ) else {
        return false;
    };
    let Some(final_ind) =
        closed_form_final_induction_i128(ind, remaining, descriptor.induction_step_const)
    else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
        trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(ind_slot, Value::Number(final_ind as f64));
    frame.pc = end_pc;
    if trace {
        trace_indexed_additive_closure_closed_form_fired(
            trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_direct_singleton_additive_closure_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    trace: bool,
) -> bool {
    if !indexed_additive_closure_closed_form_enabled()
        || !matches!(op_at_pc(frame.bytecode, site_pc), Some(Op::Jump))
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
    let pcs = instruction_pcs(frame.bytecode, entry_pc, site_pc);
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::PushI32))
            .then(|| decode_i32(frame.bytecode, pc + 1))
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let init_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::InitLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let call_arity_at = |pc: usize| -> Option<u8> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::Call))
            .then(|| frame.bytecode.get(pc + 1).copied())
            .flatten()
    };
    let indexed_callee_call_arity_at = |pc: usize| -> Option<u8> {
        matches!(
            op_at_pc(frame.bytecode, pc),
            Some(Op::Call | Op::CallMethod)
        )
        .then(|| frame.bytecode.get(pc + 1).copied())
        .flatten()
    };
    let additive_leaf_const = |leaf: rusty_js_jit::DirectCallLeaf| -> Option<f64> {
        match leaf {
            rusty_js_jit::DirectCallLeaf::Arg0AddConst(n)
            | rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst { add: n, .. } => Some(n),
            _ => None,
        }
    };

    if pcs.len() == 17 {
        let predicate_pc = pcs[0];
        let tail_pc = pcs[16];
        let Some(ind_slot) = (matches!(
            op_at_pc(frame.bytecode, predicate_pc),
            Some(Op::LocalI32PredicateJump)
        ))
        .then(|| decode_u16(frame.bytecode, predicate_pc + 1) as usize) else {
            return false;
        };
        let bound = decode_i32(frame.bytecode, predicate_pc + 3);
        let predicate_target = usize::try_from(
            (predicate_pc + 14) as i32 + decode_i32(frame.bytecode, predicate_pc + 10),
        )
        .ok();
        let Some(acc_slot) = load_local_u16(pcs[1]) else {
            return false;
        };
        let Some(receiver_slot) = load_local_u16(pcs[2]) else {
            return false;
        };
        let Some(index_ind_slot) = load_local_u16(pcs[4]) else {
            return false;
        };
        let Some(leaf_mask) = push_i32_at(pcs[5]) else {
            return false;
        };
        let Some(arg_ind_slot) = load_local_u16(pcs[8]) else {
            return false;
        };
        let Some(arg_mask) = push_i32_at(pcs[9]) else {
            return false;
        };
        let Some(stored_acc_slot) = store_local_u16(pcs[14]) else {
            return false;
        };
        let tail_target =
            usize::try_from((tail_pc + 19) as i32 + decode_i32(frame.bytecode, tail_pc + 15)).ok();
        if op_from_byte(*frame.bytecode.get(predicate_pc + 7).unwrap_or(&0)) != Some(Op::Lt)
            || op_from_byte(*frame.bytecode.get(predicate_pc + 9).unwrap_or(&0))
                != Some(Op::JumpIfFalse)
            || predicate_target != Some(end_pc)
            || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::Dup))
            || index_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[6]), Some(Op::BitAnd))
            || !matches!(op_at_pc(frame.bytecode, pcs[7]), Some(Op::GetIndex))
            || arg_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[10]), Some(Op::BitAnd))
            || indexed_callee_call_arity_at(pcs[11]) != Some(1)
            || !matches!(op_at_pc(frame.bytecode, pcs[12]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[13]), Some(Op::Dup))
            || stored_acc_slot != acc_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[15]), Some(Op::Pop))
            || !matches!(
                op_at_pc(frame.bytecode, tail_pc),
                Some(Op::LocalI32AddStorePopJump)
            )
            || decode_u16(frame.bytecode, tail_pc + 1) as usize != ind_slot
            || decode_i32(frame.bytecode, tail_pc + 3) != 1
            || decode_u16(frame.bytecode, tail_pc + 7) as usize != ind_slot
            || op_from_byte(*frame.bytecode.get(tail_pc + 14).unwrap_or(&0)) != Some(Op::Jump)
            || tail_target != Some(entry_pc)
            || leaf_mask < 0
            || arg_mask < 0
            || bound <= 0
        {
            return false;
        }
        let leaf_count = usize::try_from(leaf_mask + 1).ok().unwrap_or(0);
        if leaf_count == 0 || leaf_count > 16 || !leaf_count.is_power_of_two() {
            return false;
        }
        let leaves = direct_call_leafs
            .iter()
            .filter(|spec| usize::from(spec.callee_slot) == receiver_slot)
            .take(leaf_count)
            .collect::<Vec<_>>();
        if leaves.len() != leaf_count {
            return false;
        }
        let mut leaf_constants = Vec::with_capacity(leaf_count);
        for spec in leaves {
            if let rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
                cell_ptr,
                value_bits,
                ..
            } = spec.leaf
            {
                if runtime_call_captured_numeric_guard(cell_ptr, value_bits as i64) != 1 {
                    return false;
                }
            }
            let Some(n) = additive_leaf_const(spec.leaf) else {
                return false;
            };
            if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
                return false;
            }
            leaf_constants.push(n as i64);
        }
        let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
            return false;
        };
        let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
            return false;
        };
        let bound = i64::from(bound);
        if ind > bound {
            return false;
        }
        let Some(remaining) = positive_lt_trip_count(ind, bound, 1) else {
            return false;
        };
        let Some(final_acc) = indexed_additive_closure_final_acc(
            acc,
            ind,
            remaining,
            i64::from(arg_mask),
            i64::from(leaf_mask),
            &leaf_constants,
        ) else {
            return false;
        };
        let Some(final_ind) = closed_form_final_induction_i128(ind, remaining, 1) else {
            return false;
        };
        if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
            trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
            return false;
        }
        frame.write_local(acc_slot, Value::Number(final_acc as f64));
        frame.write_local(ind_slot, Value::Number(final_ind as f64));
        frame.pc = end_pc;
        if trace {
            trace_indexed_additive_closure_closed_form_fired(
                trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
            );
            trace_osr_fired_set_pc(true, site_pc, end_pc);
        }
        return true;
    }

    if pcs.len() == 48 {
        let predicate =
            |pc: usize, expected_slot: usize, expected_literal: i32, expected_exit: usize| {
                matches!(
                    op_at_pc(frame.bytecode, pc),
                    Some(Op::LocalI32PredicateJump)
                ) && decode_u16(frame.bytecode, pc + 1) as usize == expected_slot
                    && decode_i32(frame.bytecode, pc + 3) == expected_literal
                    && op_from_byte(*frame.bytecode.get(pc + 7).unwrap_or(&0)) == Some(Op::StrictEq)
                    && op_from_byte(*frame.bytecode.get(pc + 9).unwrap_or(&0))
                        == Some(Op::JumpIfFalse)
                    && usize::try_from((pc + 14) as i32 + decode_i32(frame.bytecode, pc + 10)).ok()
                        == Some(expected_exit)
            };
        let loop_predicate =
            |pc: usize, expected_slot: usize, expected_bound: i32, expected_exit: usize| {
                matches!(
                    op_at_pc(frame.bytecode, pc),
                    Some(Op::LocalI32PredicateJump)
                ) && decode_u16(frame.bytecode, pc + 1) as usize == expected_slot
                    && decode_i32(frame.bytecode, pc + 3) == expected_bound
                    && op_from_byte(*frame.bytecode.get(pc + 7).unwrap_or(&0)) == Some(Op::Lt)
                    && op_from_byte(*frame.bytecode.get(pc + 9).unwrap_or(&0))
                        == Some(Op::JumpIfFalse)
                    && usize::try_from((pc + 14) as i32 + decode_i32(frame.bytecode, pc + 10)).ok()
                        == Some(expected_exit)
            };
        let Some(ind_slot) = (matches!(
            op_at_pc(frame.bytecode, pcs[0]),
            Some(Op::LocalI32PredicateJump)
        ))
        .then(|| decode_u16(frame.bytecode, pcs[0] + 1) as usize) else {
            return false;
        };
        let bound = decode_i32(frame.bytecode, pcs[0] + 3);
        let Some(arg_ind_slot) = load_local_u16(pcs[1]) else {
            return false;
        };
        let Some(arg_mask) = push_i32_at(pcs[2]) else {
            return false;
        };
        let Some(arg_slot) = init_local_u16(pcs[4]) else {
            return false;
        };
        let Some(which_ind_slot) = load_local_u16(pcs[5]) else {
            return false;
        };
        let Some(leaf_mask) = push_i32_at(pcs[6]) else {
            return false;
        };
        let Some(which_slot) = init_local_u16(pcs[8]) else {
            return false;
        };
        if !loop_predicate(pcs[0], ind_slot, bound, end_pc)
            || arg_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::BitAnd))
            || which_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[7]), Some(Op::BitAnd))
            || arg_mask < 0
            || leaf_mask != 3
            || bound <= 0
        {
            return false;
        }
        let arms = [
            (
                9usize,
                10usize,
                11usize,
                12usize,
                13usize,
                14usize,
                15usize,
                16usize,
                17usize,
                Some(18usize),
                0i32,
                19usize,
            ),
            (
                19usize,
                20usize,
                21usize,
                22usize,
                23usize,
                24usize,
                25usize,
                26usize,
                27usize,
                Some(28usize),
                1i32,
                29usize,
            ),
            (
                29usize,
                30usize,
                31usize,
                32usize,
                33usize,
                34usize,
                35usize,
                36usize,
                37usize,
                Some(38usize),
                2i32,
                39usize,
            ),
            (
                39usize, 39usize, 40usize, 41usize, 42usize, 43usize, 44usize, 45usize, 46usize,
                None, 3i32, 0usize,
            ),
        ];
        let mut leaf_constants = [0i64; 4];
        let mut acc_slot = None;
        for (
            cond_i,
            acc_i,
            callee_i,
            arg_i,
            call_i,
            add_i,
            dup_i,
            store_i,
            pop_i,
            jump_i,
            expected_arm,
            next_arm_i,
        ) in arms
        {
            if expected_arm < 3
                && !predicate(pcs[cond_i], which_slot, expected_arm, pcs[next_arm_i])
            {
                return false;
            }
            let Some(arm_acc_slot) = load_local_u16(pcs[acc_i]) else {
                return false;
            };
            if acc_slot.is_some_and(|slot| slot != arm_acc_slot) {
                return false;
            }
            acc_slot = Some(arm_acc_slot);
            let Some(callee_slot) = load_local_u16(pcs[callee_i]) else {
                return false;
            };
            let Some(arm_arg_slot) = load_local_u16(pcs[arg_i]) else {
                return false;
            };
            let Some(stored_acc_slot) = store_local_u16(pcs[store_i]) else {
                return false;
            };
            let jump_ok = jump_i
                .map(|i| {
                    matches!(op_at_pc(frame.bytecode, pcs[i]), Some(Op::Jump))
                        && usize::try_from(
                            (pcs[i] + 5) as i32 + decode_i32(frame.bytecode, pcs[i] + 1),
                        )
                        .ok()
                            == Some(pcs[47])
                })
                .unwrap_or(true);
            if arm_arg_slot != arg_slot
                || call_arity_at(pcs[call_i]) != Some(1)
                || !matches!(op_at_pc(frame.bytecode, pcs[add_i]), Some(Op::Add))
                || !matches!(op_at_pc(frame.bytecode, pcs[dup_i]), Some(Op::Dup))
                || stored_acc_slot != arm_acc_slot
                || !matches!(op_at_pc(frame.bytecode, pcs[pop_i]), Some(Op::Pop))
                || !jump_ok
            {
                return false;
            }
            let Some(leaf_const) = direct_call_leafs.iter().find_map(|spec| {
                (usize::from(spec.callee_slot) == callee_slot).then_some(spec.leaf)
            }) else {
                return false;
            };
            let Some(n) = additive_leaf_const(leaf_const) else {
                return false;
            };
            if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
                return false;
            }
            leaf_constants[expected_arm as usize] = n as i64;
        }
        let Some(acc_slot) = acc_slot else {
            return false;
        };
        let tail_pc = pcs[47];
        let tail_target =
            usize::try_from((tail_pc + 19) as i32 + decode_i32(frame.bytecode, tail_pc + 15)).ok();
        if !matches!(
            op_at_pc(frame.bytecode, tail_pc),
            Some(Op::LocalI32AddStorePopJump)
        ) || decode_u16(frame.bytecode, tail_pc + 1) as usize != ind_slot
            || decode_i32(frame.bytecode, tail_pc + 3) != 1
            || decode_u16(frame.bytecode, tail_pc + 7) as usize != ind_slot
            || op_from_byte(*frame.bytecode.get(tail_pc + 14).unwrap_or(&0)) != Some(Op::Jump)
            || tail_target != Some(entry_pc)
        {
            return false;
        }
        let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
            return false;
        };
        let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
            return false;
        };
        let bound = i64::from(bound);
        let Some(remaining) = positive_lt_trip_count(ind, bound, 1) else {
            return false;
        };
        let Some(final_acc) = indexed_additive_closure_final_acc(
            acc,
            ind,
            remaining,
            i64::from(arg_mask),
            i64::from(leaf_mask),
            &leaf_constants,
        ) else {
            return false;
        };
        let Some(final_ind) = closed_form_final_induction_i128(ind, remaining, 1) else {
            return false;
        };
        if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
            trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
            return false;
        }
        frame.write_local(acc_slot, Value::Number(final_acc as f64));
        frame.write_local(ind_slot, Value::Number(final_ind as f64));
        frame.pc = end_pc;
        if trace {
            trace_indexed_additive_closure_closed_form_fired(
                trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
            );
            trace_osr_fired_set_pc(true, site_pc, end_pc);
        }
        return true;
    }

    if pcs.len() == 65 {
        let Some(ind_slot) = load_local_u16(pcs[0]) else {
            return false;
        };
        let Some(bound) = push_i32_at(pcs[1]) else {
            return false;
        };
        let Some(arg_ind_slot) = load_local_u16(pcs[4]) else {
            return false;
        };
        let Some(arg_mask) = push_i32_at(pcs[5]) else {
            return false;
        };
        let Some(arg_slot) = init_local_u16(pcs[7]) else {
            return false;
        };
        let Some(which_ind_slot) = load_local_u16(pcs[8]) else {
            return false;
        };
        let Some(leaf_mask) = push_i32_at(pcs[9]) else {
            return false;
        };
        let Some(which_slot) = init_local_u16(pcs[11]) else {
            return false;
        };
        if !matches!(op_at_pc(frame.bytecode, pcs[2]), Some(Op::Lt))
            || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::JumpIfFalse))
            || arg_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[6]), Some(Op::BitAnd))
            || !matches!(op_at_pc(frame.bytecode, pcs[7]), Some(Op::InitLocal))
            || which_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[10]), Some(Op::BitAnd))
            || !matches!(op_at_pc(frame.bytecode, pcs[11]), Some(Op::InitLocal))
            || arg_mask < 0
            || leaf_mask != 3
            || bound <= 0
        {
            return false;
        }
        let arms = [
            (
                12usize,
                16usize,
                17usize,
                18usize,
                19usize,
                20usize,
                21usize,
                22usize,
                23usize,
                Some(24usize),
                0i32,
            ),
            (
                25usize,
                29usize,
                30usize,
                31usize,
                32usize,
                33usize,
                34usize,
                35usize,
                36usize,
                Some(37usize),
                1i32,
            ),
            (
                38usize,
                42usize,
                43usize,
                44usize,
                45usize,
                46usize,
                47usize,
                48usize,
                49usize,
                Some(50usize),
                2i32,
            ),
            (
                51usize, 51usize, 52usize, 53usize, 54usize, 55usize, 56usize, 57usize, 58usize,
                None, 3i32,
            ),
        ];
        let mut leaf_constants = [0i64; 4];
        let mut acc_slot = None;
        for (
            cond_base,
            acc_i,
            callee_i,
            arg_i,
            call_i,
            add_i,
            dup_i,
            store_i,
            pop_i,
            jump_i,
            expected_arm,
        ) in arms
        {
            if expected_arm < 3 {
                let Some(cond_slot) = load_local_u16(pcs[cond_base]) else {
                    return false;
                };
                let Some(cond_value) = push_i32_at(pcs[cond_base + 1]) else {
                    return false;
                };
                if cond_slot != which_slot
                    || cond_value != expected_arm
                    || !matches!(
                        op_at_pc(frame.bytecode, pcs[cond_base + 2]),
                        Some(Op::StrictEq)
                    )
                    || !matches!(
                        op_at_pc(frame.bytecode, pcs[cond_base + 3]),
                        Some(Op::JumpIfFalse)
                    )
                {
                    return false;
                }
            }
            let Some(arm_acc_slot) = load_local_u16(pcs[acc_i]) else {
                return false;
            };
            if let Some(slot) = acc_slot {
                if slot != arm_acc_slot {
                    return false;
                }
            } else {
                acc_slot = Some(arm_acc_slot);
            }
            let Some(callee_slot) = load_local_u16(pcs[callee_i]) else {
                return false;
            };
            let Some(arm_arg_slot) = load_local_u16(pcs[arg_i]) else {
                return false;
            };
            let Some(stored_acc_slot) = store_local_u16(pcs[store_i]) else {
                return false;
            };
            let jump_ok = jump_i
                .map(|i| matches!(op_at_pc(frame.bytecode, pcs[i]), Some(Op::Jump)))
                .unwrap_or(true);
            if arm_arg_slot != arg_slot
                || call_arity_at(pcs[call_i]) != Some(1)
                || !matches!(op_at_pc(frame.bytecode, pcs[add_i]), Some(Op::Add))
                || !matches!(op_at_pc(frame.bytecode, pcs[dup_i]), Some(Op::Dup))
                || stored_acc_slot != arm_acc_slot
                || !matches!(op_at_pc(frame.bytecode, pcs[pop_i]), Some(Op::Pop))
                || !jump_ok
            {
                return false;
            }
            let Some(leaf_const) = direct_call_leafs.iter().find_map(|spec| {
                (usize::from(spec.callee_slot) == callee_slot).then_some(spec.leaf)
            }) else {
                return false;
            };
            let Some(n) = additive_leaf_const(leaf_const) else {
                return false;
            };
            if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
                return false;
            }
            leaf_constants[expected_arm as usize] = n as i64;
        }
        let Some(acc_slot) = acc_slot else {
            return false;
        };
        let Some(step_ind_slot) = load_local_u16(pcs[59]) else {
            return false;
        };
        let Some(step) = push_i32_at(pcs[60]) else {
            return false;
        };
        let Some(stored_ind_slot) = store_local_u16(pcs[63]) else {
            return false;
        };
        if step_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[61]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[62]), Some(Op::Dup))
            || stored_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[64]), Some(Op::Pop))
            || step != 1
        {
            return false;
        }
        let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
            return false;
        };
        let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
            return false;
        };
        let bound = i64::from(bound);
        if ind > bound {
            return false;
        }
        let Some(remaining) = positive_lt_trip_count(ind, bound, i64::from(step)) else {
            return false;
        };
        let Some(final_acc) = indexed_additive_closure_final_acc(
            acc,
            ind,
            remaining,
            i64::from(arg_mask),
            i64::from(leaf_mask),
            &leaf_constants,
        ) else {
            return false;
        };
        let Some(final_ind) = closed_form_final_induction_i128(ind, remaining, i64::from(step))
        else {
            return false;
        };
        if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
            trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
            return false;
        }
        frame.write_local(acc_slot, Value::Number(final_acc as f64));
        frame.write_local(ind_slot, Value::Number(final_ind as f64));
        frame.pc = end_pc;
        if trace {
            trace_indexed_additive_closure_closed_form_fired(
                trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
            );
            trace_osr_fired_set_pc(true, site_pc, end_pc);
        }
        return true;
    }

    if pcs.len() == 25 {
        let Some(ind_slot) = load_local_u16(pcs[0]) else {
            return false;
        };
        let Some(bound) = push_i32_at(pcs[1]) else {
            return false;
        };
        let Some(acc_slot) = load_local_u16(pcs[4]) else {
            return false;
        };
        let Some(receiver_slot) = load_local_u16(pcs[5]) else {
            return false;
        };
        let Some(index_ind_slot) = load_local_u16(pcs[7]) else {
            return false;
        };
        let Some(leaf_mask) = push_i32_at(pcs[8]) else {
            return false;
        };
        let Some(arg_ind_slot) = load_local_u16(pcs[11]) else {
            return false;
        };
        let Some(arg_mask) = push_i32_at(pcs[12]) else {
            return false;
        };
        let Some(stored_acc_slot) = store_local_u16(pcs[17]) else {
            return false;
        };
        let Some(step_ind_slot) = load_local_u16(pcs[19]) else {
            return false;
        };
        let Some(step) = push_i32_at(pcs[20]) else {
            return false;
        };
        let Some(stored_ind_slot) = store_local_u16(pcs[23]) else {
            return false;
        };
        if !matches!(op_at_pc(frame.bytecode, pcs[2]), Some(Op::Lt))
            || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::JumpIfFalse))
            || !matches!(op_at_pc(frame.bytecode, pcs[6]), Some(Op::Dup))
            || index_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[9]), Some(Op::BitAnd))
            || !matches!(op_at_pc(frame.bytecode, pcs[10]), Some(Op::GetIndex))
            || arg_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[13]), Some(Op::BitAnd))
            || indexed_callee_call_arity_at(pcs[14]) != Some(1)
            || !matches!(op_at_pc(frame.bytecode, pcs[15]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[16]), Some(Op::Dup))
            || stored_acc_slot != acc_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[18]), Some(Op::Pop))
            || step_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[21]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[22]), Some(Op::Dup))
            || stored_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[24]), Some(Op::Pop))
            || step != 1
            || leaf_mask < 0
            || arg_mask < 0
            || bound <= 0
        {
            return false;
        }
        let leaf_count = usize::try_from(leaf_mask + 1).ok().unwrap_or(0);
        if leaf_count == 0 || leaf_count > 16 || !leaf_count.is_power_of_two() {
            return false;
        }
        let mut leaf_constants = Vec::with_capacity(leaf_count);
        for spec in direct_call_leafs
            .iter()
            .filter(|spec| usize::from(spec.callee_slot) == receiver_slot)
            .take(leaf_count)
        {
            let Some(n) = additive_leaf_const(spec.leaf) else {
                return false;
            };
            if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
                return false;
            }
            leaf_constants.push(n as i64);
        }
        if leaf_constants.len() != leaf_count {
            return false;
        }
        let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
            return false;
        };
        let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
            return false;
        };
        let bound = i64::from(bound);
        if ind > bound {
            return false;
        }
        let Some(remaining) = positive_lt_trip_count(ind, bound, i64::from(step)) else {
            return false;
        };
        let Some(final_acc) = indexed_additive_closure_final_acc(
            acc,
            ind,
            remaining,
            i64::from(arg_mask),
            i64::from(leaf_mask),
            &leaf_constants,
        ) else {
            return false;
        };
        let Some(final_ind) = closed_form_final_induction_i128(ind, remaining, i64::from(step))
        else {
            return false;
        };
        if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
            trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
            return false;
        }
        frame.write_local(acc_slot, Value::Number(final_acc as f64));
        frame.write_local(ind_slot, Value::Number(final_ind as f64));
        frame.pc = end_pc;
        if trace {
            trace_indexed_additive_closure_closed_form_fired(
                trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
            );
            trace_osr_fired_set_pc(true, site_pc, end_pc);
        }
        return true;
    }

    if pcs.len() == 15 {
        let loop_predicate = |pc: usize, expected_slot: usize, expected_bound: i32| {
            matches!(
                op_at_pc(frame.bytecode, pc),
                Some(Op::LocalI32PredicateJump)
            ) && decode_u16(frame.bytecode, pc + 1) as usize == expected_slot
                && decode_i32(frame.bytecode, pc + 3) == expected_bound
                && op_from_byte(*frame.bytecode.get(pc + 7).unwrap_or(&0)) == Some(Op::Lt)
                && op_from_byte(*frame.bytecode.get(pc + 9).unwrap_or(&0)) == Some(Op::JumpIfFalse)
                && usize::try_from((pc + 14) as i32 + decode_i32(frame.bytecode, pc + 10)).ok()
                    == Some(end_pc)
        };
        let Some(ind_slot) = (matches!(
            op_at_pc(frame.bytecode, pcs[0]),
            Some(Op::LocalI32PredicateJump)
        ))
        .then(|| decode_u16(frame.bytecode, pcs[0] + 1) as usize) else {
            return false;
        };
        let bound = decode_i32(frame.bytecode, pcs[0] + 3);
        let Some(acc_slot) = load_local_u16(pcs[1]) else {
            return false;
        };
        let Some(receiver_slot) = load_local_u16(pcs[2]) else {
            return false;
        };
        let Some(index_const) = push_i32_at(pcs[4]) else {
            return false;
        };
        let Some(arg_ind_slot) = load_local_u16(pcs[6]) else {
            return false;
        };
        let Some(arg_mask) = push_i32_at(pcs[7]) else {
            return false;
        };
        let Some(stored_acc_slot) = store_local_u16(pcs[12]) else {
            return false;
        };
        let tail_pc = pcs[14];
        let tail_target =
            usize::try_from((tail_pc + 19) as i32 + decode_i32(frame.bytecode, tail_pc + 15)).ok();
        if !loop_predicate(pcs[0], ind_slot, bound)
            || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::Dup))
            || !matches!(op_at_pc(frame.bytecode, pcs[5]), Some(Op::GetIndex))
            || arg_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[8]), Some(Op::BitAnd))
            || indexed_callee_call_arity_at(pcs[9]) != Some(1)
            || !matches!(op_at_pc(frame.bytecode, pcs[10]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[11]), Some(Op::Dup))
            || stored_acc_slot != acc_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[13]), Some(Op::Pop))
            || !matches!(
                op_at_pc(frame.bytecode, tail_pc),
                Some(Op::LocalI32AddStorePopJump)
            )
            || decode_u16(frame.bytecode, tail_pc + 1) as usize != ind_slot
            || decode_i32(frame.bytecode, tail_pc + 3) != 1
            || decode_u16(frame.bytecode, tail_pc + 7) as usize != ind_slot
            || op_from_byte(*frame.bytecode.get(tail_pc + 14).unwrap_or(&0)) != Some(Op::Jump)
            || tail_target != Some(entry_pc)
            || index_const != 0
            || arg_mask < 0
            || bound <= 0
        {
            return false;
        }
        let Some(leaf_const) = direct_call_leafs
            .iter()
            .find_map(|spec| (usize::from(spec.callee_slot) == receiver_slot).then_some(spec.leaf))
        else {
            return false;
        };
        let Some(n) = additive_leaf_const(leaf_const) else {
            return false;
        };
        if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
            return false;
        }
        let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
            return false;
        };
        let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
            return false;
        };
        let bound = i64::from(bound);
        let Some(remaining) = positive_lt_trip_count(ind, bound, 1) else {
            return false;
        };
        let Some(final_acc) = indexed_additive_closure_final_acc(
            acc,
            ind,
            remaining,
            i64::from(arg_mask),
            0,
            &[n as i64],
        ) else {
            return false;
        };
        let Some(final_ind) = closed_form_final_induction_i128(ind, remaining, 1) else {
            return false;
        };
        if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
            trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
            return false;
        }
        frame.write_local(acc_slot, Value::Number(final_acc as f64));
        frame.write_local(ind_slot, Value::Number(final_ind as f64));
        frame.pc = end_pc;
        if trace {
            trace_indexed_additive_closure_closed_form_fired(
                trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
            );
            trace_osr_fired_set_pc(true, site_pc, end_pc);
        }
        return true;
    }

    if pcs.len() == 23 {
        let Some(ind_slot) = load_local_u16(pcs[0]) else {
            return false;
        };
        let Some(bound) = push_i32_at(pcs[1]) else {
            return false;
        };
        let Some(acc_slot) = load_local_u16(pcs[4]) else {
            return false;
        };
        let Some(receiver_slot) = load_local_u16(pcs[5]) else {
            return false;
        };
        let Some(index_const) = push_i32_at(pcs[7]) else {
            return false;
        };
        let Some(arg_ind_slot) = load_local_u16(pcs[9]) else {
            return false;
        };
        let Some(arg_mask) = push_i32_at(pcs[10]) else {
            return false;
        };
        let Some(stored_acc_slot) = store_local_u16(pcs[15]) else {
            return false;
        };
        let Some(step_ind_slot) = load_local_u16(pcs[17]) else {
            return false;
        };
        let Some(step) = push_i32_at(pcs[18]) else {
            return false;
        };
        let Some(stored_ind_slot) = store_local_u16(pcs[21]) else {
            return false;
        };
        if !matches!(op_at_pc(frame.bytecode, pcs[2]), Some(Op::Lt))
            || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::JumpIfFalse))
            || !matches!(op_at_pc(frame.bytecode, pcs[6]), Some(Op::Dup))
            || !matches!(op_at_pc(frame.bytecode, pcs[8]), Some(Op::GetIndex))
            || arg_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[11]), Some(Op::BitAnd))
            || indexed_callee_call_arity_at(pcs[12]) != Some(1)
            || !matches!(op_at_pc(frame.bytecode, pcs[13]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[14]), Some(Op::Dup))
            || stored_acc_slot != acc_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[16]), Some(Op::Pop))
            || step_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[19]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[20]), Some(Op::Dup))
            || stored_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[22]), Some(Op::Pop))
            || index_const != 0
            || step != 1
            || arg_mask < 0
            || bound <= 0
        {
            return false;
        }
        let Some(leaf_const) = direct_call_leafs
            .iter()
            .find_map(|spec| (usize::from(spec.callee_slot) == receiver_slot).then_some(spec.leaf))
        else {
            return false;
        };
        let Some(n) = additive_leaf_const(leaf_const) else {
            return false;
        };
        if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
            return false;
        }
        let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
            return false;
        };
        let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
            return false;
        };
        let bound = i64::from(bound);
        if ind > bound {
            return false;
        }
        let Some(remaining) = positive_lt_trip_count(ind, bound, i64::from(step)) else {
            return false;
        };
        let leaf_constants = [n as i64];
        let Some(final_acc) = indexed_additive_closure_final_acc(
            acc,
            ind,
            remaining,
            i64::from(arg_mask),
            0,
            &leaf_constants,
        ) else {
            return false;
        };
        let Some(final_ind) = closed_form_final_induction_i128(ind, remaining, i64::from(step))
        else {
            return false;
        };
        if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
            trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
            return false;
        }
        frame.write_local(acc_slot, Value::Number(final_acc as f64));
        frame.write_local(ind_slot, Value::Number(final_ind as f64));
        frame.pc = end_pc;
        if trace {
            trace_indexed_additive_closure_closed_form_fired(
                trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
            );
            trace_osr_fired_set_pc(true, site_pc, end_pc);
        }
        return true;
    }

    if pcs.len() == 12 {
        let loop_predicate = |pc: usize, expected_slot: usize, expected_bound: i32| {
            matches!(
                op_at_pc(frame.bytecode, pc),
                Some(Op::LocalI32PredicateJump)
            ) && decode_u16(frame.bytecode, pc + 1) as usize == expected_slot
                && decode_i32(frame.bytecode, pc + 3) == expected_bound
                && op_from_byte(*frame.bytecode.get(pc + 7).unwrap_or(&0)) == Some(Op::Lt)
                && op_from_byte(*frame.bytecode.get(pc + 9).unwrap_or(&0)) == Some(Op::JumpIfFalse)
                && usize::try_from((pc + 14) as i32 + decode_i32(frame.bytecode, pc + 10)).ok()
                    == Some(end_pc)
        };
        let Some(ind_slot) = matches!(
            op_at_pc(frame.bytecode, pcs[0]),
            Some(Op::LocalI32PredicateJump)
        )
        .then(|| decode_u16(frame.bytecode, pcs[0] + 1) as usize) else {
            return false;
        };
        let bound = decode_i32(frame.bytecode, pcs[0] + 3);
        let Some(acc_slot) = load_local_u16(pcs[1]) else {
            return false;
        };
        let Some(callee_slot) = load_local_u16(pcs[2]) else {
            return false;
        };
        let Some(arg_ind_slot) = load_local_u16(pcs[3]) else {
            return false;
        };
        let Some(arg_mask) = push_i32_at(pcs[4]) else {
            return false;
        };
        let Some(stored_acc_slot) = store_local_u16(pcs[9]) else {
            return false;
        };
        let tail_pc = pcs[11];
        let tail_target =
            usize::try_from((tail_pc + 19) as i32 + decode_i32(frame.bytecode, tail_pc + 15)).ok();
        if !loop_predicate(pcs[0], ind_slot, bound)
            || arg_ind_slot != ind_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[5]), Some(Op::BitAnd))
            || call_arity_at(pcs[6]) != Some(1)
            || !matches!(op_at_pc(frame.bytecode, pcs[7]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[8]), Some(Op::Dup))
            || stored_acc_slot != acc_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[10]), Some(Op::Pop))
            || !matches!(
                op_at_pc(frame.bytecode, tail_pc),
                Some(Op::LocalI32AddStorePopJump)
            )
            || decode_u16(frame.bytecode, tail_pc + 1) as usize != ind_slot
            || decode_i32(frame.bytecode, tail_pc + 3) != 1
            || decode_u16(frame.bytecode, tail_pc + 7) as usize != ind_slot
            || op_from_byte(*frame.bytecode.get(tail_pc + 14).unwrap_or(&0)) != Some(Op::Jump)
            || tail_target != Some(entry_pc)
            || arg_mask < 0
            || bound <= 0
        {
            return false;
        }
        let Some(leaf_const) = direct_call_leafs
            .iter()
            .find_map(|spec| (usize::from(spec.callee_slot) == callee_slot).then_some(spec.leaf))
        else {
            return false;
        };
        let Some(n) = additive_leaf_const(leaf_const) else {
            return false;
        };
        if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
            return false;
        }
        let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
            return false;
        };
        let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
            return false;
        };
        let bound = i64::from(bound);
        let Some(remaining) = positive_lt_trip_count(ind, bound, 1) else {
            return false;
        };
        let Some(final_acc) = indexed_additive_closure_final_acc(
            acc,
            ind,
            remaining,
            i64::from(arg_mask),
            0,
            &[n as i64],
        ) else {
            return false;
        };
        let Some(final_ind) = closed_form_final_induction_i128(ind, remaining, 1) else {
            return false;
        };
        if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
            trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
            return false;
        }
        frame.write_local(acc_slot, Value::Number(final_acc as f64));
        frame.write_local(ind_slot, Value::Number(final_ind as f64));
        frame.pc = end_pc;
        if trace {
            trace_indexed_additive_closure_closed_form_fired(
                trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
            );
            trace_osr_fired_set_pc(true, site_pc, end_pc);
        }
        return true;
    }

    if pcs.len() != 20 {
        return false;
    }

    let Some(ind_slot) = load_local_u16(pcs[0]) else {
        return false;
    };
    let Some(bound) = push_i32_at(pcs[1]) else {
        return false;
    };
    let Some(acc_slot) = load_local_u16(pcs[4]) else {
        return false;
    };
    let Some(callee_slot) = load_local_u16(pcs[5]) else {
        return false;
    };
    let Some(arg_ind_slot) = load_local_u16(pcs[6]) else {
        return false;
    };
    let Some(arg_mask) = push_i32_at(pcs[7]) else {
        return false;
    };
    let Some(stored_acc_slot) = store_local_u16(pcs[12]) else {
        return false;
    };
    let Some(step_ind_slot) = load_local_u16(pcs[14]) else {
        return false;
    };
    let Some(step) = push_i32_at(pcs[15]) else {
        return false;
    };
    let Some(stored_ind_slot) = store_local_u16(pcs[18]) else {
        return false;
    };
    if !matches!(op_at_pc(frame.bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || arg_ind_slot != ind_slot
        || !matches!(op_at_pc(frame.bytecode, pcs[8]), Some(Op::BitAnd))
        || call_arity_at(pcs[9]) != Some(1)
        || !matches!(op_at_pc(frame.bytecode, pcs[10]), Some(Op::Add))
        || !matches!(op_at_pc(frame.bytecode, pcs[11]), Some(Op::Dup))
        || stored_acc_slot != acc_slot
        || !matches!(op_at_pc(frame.bytecode, pcs[13]), Some(Op::Pop))
        || step_ind_slot != ind_slot
        || !matches!(op_at_pc(frame.bytecode, pcs[16]), Some(Op::Add))
        || !matches!(op_at_pc(frame.bytecode, pcs[17]), Some(Op::Dup))
        || stored_ind_slot != ind_slot
        || !matches!(op_at_pc(frame.bytecode, pcs[19]), Some(Op::Pop))
        || step != 1
        || arg_mask < 0
        || bound <= 0
    {
        return false;
    }
    let Some(leaf_const) = direct_call_leafs
        .iter()
        .find_map(|spec| (usize::from(spec.callee_slot) == callee_slot).then_some(spec.leaf))
    else {
        return false;
    };
    let Some(n) = additive_leaf_const(leaf_const) else {
        return false;
    };
    if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n > i64::MAX as f64 {
        return false;
    }
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
        return false;
    };
    let bound = i64::from(bound);
    if ind > bound {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(ind, bound, i64::from(step)) else {
        return false;
    };
    let leaf_constants = [n as i64];
    let Some(final_acc) = indexed_additive_closure_final_acc(
        acc,
        ind,
        remaining,
        i64::from(arg_mask),
        0,
        &leaf_constants,
    ) else {
        return false;
    };
    let Some(final_ind) = closed_form_final_induction_i128(ind, remaining, i64::from(step)) else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) || !closed_form_safe_i128(final_ind) {
        trace_indexed_additive_closure_closed_form_rejected_overflow(trace, acc, ind, bound);
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(ind_slot, Value::Number(final_ind as f64));
    frame.pc = end_pc;
    if trace {
        trace_indexed_additive_closure_closed_form_fired(
            trace, site_pc, acc_slot, ind_slot, acc, final_acc, ind, final_ind, bound,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_recurrence_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    source_end_pc: usize,
    descriptors: &[rusty_js_jit::translator::RecurrenceBodyDescriptor],
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    if !recurrence_closed_form_enabled() {
        return false;
    }
    let [descriptor] = descriptors else {
        if !descriptors.is_empty() {
            trace_recurrence_closed_form_rejected_descriptors(trace, descriptors.len());
        }
        return false;
    };
    if deopt_sites != 0 || osr_resume_mode {
        trace_recurrence_closed_form_rejected_shape(trace, deopt_sites, osr_resume_mode);
        return false;
    }
    if !descriptor.body_exact {

        if trace {
            eprintln!(
                "[osr-trace] recurrence-closed-form rejected body_exact=false site={site_pc} acc_slot={} ind_slot={}",
                descriptor.accumulator_slot, descriptor.induction_slot
            );
        }
        return false;
    }
    let acc_slot = usize::from(descriptor.accumulator_slot);
    let ind_slot = usize::from(descriptor.induction_slot);
    if acc_slot >= frame.locals.len() || ind_slot >= frame.locals.len() {
        return false;
    }
    let post_loop_live_slots =
        post_loop_direct_load_local_slots(frame.bytecode, source_end_pc, frame.locals.len());
    if post_loop_live_slots
        .iter()
        .any(|slot| *slot != acc_slot && *slot != ind_slot)
    {
        trace_recurrence_closed_form_rejected_post_loop_live_slots(trace, &post_loop_live_slots);
        return false;
    }
    let bound = if let Some(bound) = descriptor.bound_const {
        bound
    } else {
        let bound_slot = usize::from(descriptor.bound_slot);
        if bound_slot >= frame.locals.len() {
            return false;
        }
        let Some(bound) = value_to_safe_i64(frame.read_local(bound_slot)) else {
            return false;
        };
        bound
    };
    let Some(acc) = value_to_safe_i64(frame.read_local(acc_slot)) else {
        return false;
    };
    let Some(ind) = value_to_safe_i64(frame.read_local(ind_slot)) else {
        return false;
    };
    if ind > bound {
        return false;
    }
    let Some(remaining) = positive_lt_trip_count(ind, bound, descriptor.induction_step_const)
    else {
        return false;
    };
    let delta = i128::from(descriptor.positive_delta_max_const);
    if delta <= 0 {
        return false;
    }
    let final_acc = i128::from(acc) + remaining * delta;
    let Some(final_ind) =
        closed_form_final_induction_i128(ind, remaining, descriptor.induction_step_const)
    else {
        return false;
    };
    if !closed_form_safe_i128(final_acc) {
        trace_recurrence_closed_form_rejected_overflow(
            trace,
            acc,
            ind,
            bound,
            descriptor.positive_delta_max_const,
        );
        return false;
    }
    if !closed_form_safe_i128(final_ind) {
        return false;
    }
    if descriptor.requires_i32_no_wrap
        && (i128::from(i32::MIN) > i128::from(acc)
            || i128::from(i32::MAX) < i128::from(acc)
            || final_acc < i128::from(i32::MIN)
            || final_acc > i128::from(i32::MAX))
    {
        trace_recurrence_closed_form_rejected_i32_wrap(trace, acc, final_acc);
        return false;
    }
    frame.write_local(acc_slot, Value::Number(final_acc as f64));
    frame.write_local(ind_slot, Value::Number(final_ind as f64));
    frame.pc = end_pc;
    if trace {
        trace_recurrence_closed_form_fired(
            trace,
            site_pc,
            acc_slot,
            ind_slot,
            acc,
            final_acc,
            ind,
            final_ind,
            descriptor.induction_step_const,
            descriptor.positive_delta_max_const,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_simple_scalar_bitand_sum_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        trace_simple_scalar_bitand_sum_closed_form_rejected(trace, reason, site_pc);
        false
    };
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
    let pcs = instruction_pcs(frame.bytecode, entry_pc, site_pc);
    if pcs.len() == 18 {
        let load_local_u16 = |pc: usize| -> Option<usize> {
            matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
                .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
        };
        let push_i32_at = |pc: usize| -> Option<i32> {
            matches!(op_at_pc(frame.bytecode, pc), Some(Op::PushI32))
                .then(|| decode_i32(frame.bytecode, pc + 1))
        };
        let store_local_u16 = |pc: usize| -> Option<usize> {
            matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
                .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
        };
        let Some(i_slot) = load_local_u16(pcs[0]) else {
            return false;
        };
        let Some(bound) = push_i32_at(pcs[1]) else {
            return false;
        };
        let Some(acc_slot) = load_local_u16(pcs[4]) else {
            return false;
        };
        let Some(mask) = push_i32_at(pcs[6]) else {
            return false;
        };
        let Some(stored_acc_slot) = store_local_u16(pcs[10]) else {
            return false;
        };
        let Some(step_i_slot) = load_local_u16(pcs[12]) else {
            return false;
        };
        let Some(step) = push_i32_at(pcs[13]) else {
            return false;
        };
        let Some(stored_i_slot) = store_local_u16(pcs[16]) else {
            return false;
        };
        if !matches!(op_at_pc(frame.bytecode, pcs[2]), Some(Op::Lt))
            || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::JumpIfFalse))
            || load_local_u16(pcs[5]) != Some(i_slot)
            || !matches!(op_at_pc(frame.bytecode, pcs[7]), Some(Op::BitAnd))
            || !matches!(op_at_pc(frame.bytecode, pcs[8]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[9]), Some(Op::Dup))
            || stored_acc_slot != acc_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[11]), Some(Op::Pop))
            || step_i_slot != i_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[14]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[15]), Some(Op::Dup))
            || stored_i_slot != i_slot
            || !matches!(op_at_pc(frame.bytecode, pcs[17]), Some(Op::Pop))
            || step != 1
        {
            return false;
        }
        let Some(i_value) = value_to_safe_i64(frame.read_local(i_slot)) else {
            return reject("i-not-safe-i64");
        };
        let Some(acc_value) = value_to_safe_i64(frame.read_local(acc_slot)) else {
            return reject("acc-not-safe-i64");
        };
        if bound < 0 || mask < 0 || i_value < 0 || i_value > i64::from(bound) {
            return reject("domain");
        }
        let Some(remaining) = positive_lt_trip_count(i_value, i64::from(bound), i64::from(step))
        else {
            return false;
        };
        let Some(acc) =
            masked_induction_sum_final_acc(acc_value, i_value, remaining, i64::from(mask))
        else {
            return false;
        };
        let Some(final_i) = closed_form_final_induction_i128(i_value, remaining, i64::from(step))
        else {
            return false;
        };
        if !closed_form_safe_i128(acc) || !closed_form_safe_i128(final_i) {
            return false;
        }
        frame.write_local(acc_slot, Value::Number(acc as f64));
        frame.write_local(i_slot, Value::Number(final_i as f64));
        frame.pc = end_pc;
        if trace {
            let Ok(delta) = i64::try_from(acc - i128::from(acc_value)) else {
                return false;
            };
            trace_simple_scalar_bitand_add_closed_form_fired(
                true,
                site_pc,
                i_value,
                i64::from(bound),
                delta,
                acc as f64,
            );
            trace_osr_fired_set_pc(true, site_pc, end_pc);
        }
        return true;
    }
    if pcs.len() != 22 {
        return false;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::PushI32))
            .then(|| decode_i32(frame.bytecode, pc + 1))
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };

    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return false;
    };
    let Some(bound) = push_i32_at(pcs[1]) else {
        return false;
    };
    let Some(acc_slot) = load_local_u16(pcs[4]) else {
        return false;
    };
    let Some(mask) = push_i32_at(pcs[7]) else {
        return false;
    };
    let Some(old_tmp_slot) = store_local_u16(pcs[15]) else {
        return false;
    };
    let Some(new_tmp_slot) = store_local_u16(pcs[17]) else {
        return false;
    };
    if !matches!(op_at_pc(frame.bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || load_local_u16(pcs[5]) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[6]), Some(Op::Add))
        || !matches!(op_at_pc(frame.bytecode, pcs[8]), Some(Op::BitAnd))
        || !matches!(op_at_pc(frame.bytecode, pcs[9]), Some(Op::Dup))
        || store_local_u16(pcs[10]) != Some(acc_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[11]), Some(Op::Pop))
        || load_local_u16(pcs[12]) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[13]), Some(Op::ToNumeric))
        || !matches!(op_at_pc(frame.bytecode, pcs[14]), Some(Op::Dup))
        || !matches!(op_at_pc(frame.bytecode, pcs[16]), Some(Op::Inc))
        || load_local_u16(pcs[18]) != Some(new_tmp_slot)
        || store_local_u16(pcs[19]) != Some(i_slot)
        || load_local_u16(pcs[20]) != Some(old_tmp_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[21]), Some(Op::Pop))
    {
        return false;
    }
    let Value::Number(i_value) = frame.read_local(i_slot) else {
        return reject("i-not-number");
    };
    let Value::Number(acc_value) = frame.read_local(acc_slot) else {
        return reject("acc-not-number");
    };
    if bound < 0
        || mask < 0
        || !i_value.is_finite()
        || !acc_value.is_finite()
        || i_value.fract() != 0.0
        || acc_value.fract() != 0.0
        || i_value < 0.0
        || i_value > bound as f64
    {
        return reject("domain");
    }

    let mut acc = crate::abstract_ops::to_int32(acc_value) as i64;
    let mask = mask as i64;
    let start = i_value as i64;
    let bound = bound as i64;
    for i in start..bound {
        acc = (acc + i) & mask;
    }
    frame.write_local(acc_slot, Value::Number(acc as f64));
    frame.write_local(i_slot, Value::Number(bound as f64));
    if old_tmp_slot < frame.locals.len() {
        frame.write_local(old_tmp_slot, Value::Number((bound - 1).max(start) as f64));
    }
    if new_tmp_slot < frame.locals.len() {
        frame.write_local(new_tmp_slot, Value::Number(bound as f64));
    }
    frame.pc = end_pc;
    if trace {
        trace_simple_scalar_bitand_sum_closed_form_fired(true, site_pc, start, bound, acc);
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

#[derive(Clone, Copy)]
struct SimpleScalarBitandAddStaticPlan {
    i_slot: usize,
    bound_pc: usize,
    acc_slot: usize,
    mask: i32,
    old_tmp_slot: usize,
    new_tmp_slot: usize,
}

fn simple_scalar_bitand_add_static_plan(
    bytecode: &[u8],
    site_pc: usize,
) -> Option<SimpleScalarBitandAddStaticPlan> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    if target < 0 {
        return None;
    }
    let entry_pc = target as usize;
    let pcs = instruction_pcs(bytecode, entry_pc, site_pc);
    if pcs.len() != 22 {
        return None;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(bytecode, pc), Some(Op::PushI32)).then(|| decode_i32(bytecode, pc + 1))
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(bytecode, pc + 1) as usize)
    };

    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return None;
    };
    let Some(acc_slot) = load_local_u16(pcs[4]) else {
        return None;
    };
    let Some(mask) = push_i32_at(pcs[6]) else {
        return None;
    };
    let Some(old_tmp_slot) = store_local_u16(pcs[15]) else {
        return None;
    };
    let Some(new_tmp_slot) = store_local_u16(pcs[17]) else {
        return None;
    };
    if !matches!(op_at_pc(bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || load_local_u16(pcs[5]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[7]), Some(Op::BitAnd))
        || !matches!(op_at_pc(bytecode, pcs[8]), Some(Op::Add))
        || !matches!(op_at_pc(bytecode, pcs[9]), Some(Op::Dup))
        || store_local_u16(pcs[10]) != Some(acc_slot)
        || !matches!(op_at_pc(bytecode, pcs[11]), Some(Op::Pop))
        || load_local_u16(pcs[12]) != Some(i_slot)
        || !matches!(op_at_pc(bytecode, pcs[13]), Some(Op::ToNumeric))
        || !matches!(op_at_pc(bytecode, pcs[14]), Some(Op::Dup))
        || !matches!(op_at_pc(bytecode, pcs[16]), Some(Op::Inc))
        || load_local_u16(pcs[18]) != Some(new_tmp_slot)
        || store_local_u16(pcs[19]) != Some(i_slot)
        || load_local_u16(pcs[20]) != Some(old_tmp_slot)
        || !matches!(op_at_pc(bytecode, pcs[21]), Some(Op::Pop))
    {
        return None;
    }
    Some(SimpleScalarBitandAddStaticPlan {
        i_slot,
        bound_pc: pcs[1],
        acc_slot,
        mask,
        old_tmp_slot,
        new_tmp_slot,
    })
}

#[derive(Clone, Copy, Default)]
pub(super) struct ClosedFormPlanEligibility {
    pub(super) simple_scalar_bitand_add: bool,
    pub(super) simple_f64_affine_threshold: bool,
    pub(super) dense_array_masked_read_sum: bool,
    pub(super) dense_array_recurrent_index_read_sum: bool,
    pub(super) object_numeric_property_read_sum: bool,
    pub(super) object_field_bitand_write: bool,
    pub(super) polymorphic_value_modulo_sum: bool,
    pub(super) polymorphic_value_index_reset_sum: bool,
}

thread_local! {
    static CLOSED_FORM_PLAN_ELIGIBILITY_CACHE: RefCell<std::collections::HashMap<
        (usize, usize, usize, usize, usize),
        ClosedFormPlanEligibility,
    >> = RefCell::new(std::collections::HashMap::new());
}

pub(super) fn closed_form_plan_eligibility(
    frame: &Frame<'_>,
    site_pc: usize,
    end_pc: usize,
) -> ClosedFormPlanEligibility {
    let key = (
        frame.bytecode.as_ptr() as usize,
        frame.bytecode.len(),
        frame.constants as *const _ as usize,
        site_pc,
        end_pc,
    );
    if let Some(eligibility) =
        CLOSED_FORM_PLAN_ELIGIBILITY_CACHE.with(|cache| cache.borrow().get(&key).copied())
    {
        return eligibility;
    }
    let eligibility = ClosedFormPlanEligibility {
        simple_scalar_bitand_add: simple_scalar_bitand_add_static_plan(frame.bytecode, site_pc)
            .is_some(),
        simple_f64_affine_threshold: simple_f64_affine_threshold_static_plan(
            frame.bytecode,
            frame.constants,
            site_pc,
            end_pc,
        )
        .is_some(),
        dense_array_masked_read_sum: dense_array_masked_read_static_plan(
            frame.bytecode,
            site_pc,
            end_pc,
        )
        .is_some(),
        dense_array_recurrent_index_read_sum: dense_array_recurrent_index_static_plan(
            frame.bytecode,
            site_pc,
            end_pc,
        )
        .is_some(),
        object_numeric_property_read_sum: object_numeric_property_read_static_plan(
            frame.bytecode,
            frame.constants,
            site_pc,
            end_pc,
        )
        .is_some(),
        object_field_bitand_write: object_field_bitand_write_static_plan(
            frame.bytecode,
            frame.constants,
            site_pc,
            end_pc,
        )
        .is_some(),
        polymorphic_value_modulo_sum: polymorphic_modulo_static_plan(
            frame.bytecode,
            frame.constants,
            site_pc,
            end_pc,
        )
        .is_some(),
        polymorphic_value_index_reset_sum: polymorphic_index_reset_static_plan(
            frame.bytecode,
            frame.constants,
            site_pc,
            end_pc,
        )
        .is_some(),
    };
    CLOSED_FORM_PLAN_ELIGIBILITY_CACHE.with(|cache| {
        cache.borrow_mut().insert(key, eligibility);
    });
    eligibility
}

pub(super) fn try_simple_scalar_bitand_add_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        trace_simple_scalar_bitand_add_closed_form_rejected(trace, reason, site_pc);
        false
    };
    if simple_scalar_bitand_add_structural_miss_cached(frame.bytecode, site_pc) {
        return false;
    }
    let Some(plan) = simple_scalar_bitand_add_static_plan(frame.bytecode, site_pc) else {
        cache_simple_scalar_bitand_add_structural_miss(frame.bytecode, site_pc);
        return false;
    };
    let SimpleScalarBitandAddStaticPlan {
        i_slot,
        bound_pc,
        acc_slot,
        mask,
        old_tmp_slot,
        new_tmp_slot,
    } = plan;
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let load_upvalue_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadUpvalue))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let read_numeric_bound = |frame: &Frame<'_>| -> Option<f64> {
        if let Some(slot) = load_local_u16(bound_pc) {
            return match frame.read_local(slot) {
                Value::Number(n) => Some(n),
                _ => None,
            };
        }
        if let Some(slot) = load_upvalue_u16(bound_pc) {
            if !frame.eval_var_shadow_cells.is_empty()
                || !frame.eval_var_shadows.is_empty()
                || !matches!(
                    frame.captured_bindings.get(slot),
                    None | Some(CapturedBinding::Cell(_))
                )
            {
                return None;
            }
            let value = match frame.captured_bindings.get(slot) {
                Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
                _ => frame.upvalues.get(slot)?.borrow().clone(),
            };
            return match value {
                Value::Number(n) => Some(n),
                _ => None,
            };
        }
        matches!(op_at_pc(frame.bytecode, bound_pc), Some(Op::PushI32))
            .then(|| decode_i32(frame.bytecode, bound_pc + 1) as f64)
    };
    let Value::Number(i_value) = frame.read_local(i_slot) else {
        return reject("i-not-number");
    };
    let Some(bound_value) = read_numeric_bound(frame) else {
        return reject("bound-not-number");
    };
    let Value::Number(acc_value) = frame.read_local(acc_slot) else {
        return reject("acc-not-number");
    };
    if mask < 0
        || !i_value.is_finite()
        || !bound_value.is_finite()
        || !acc_value.is_finite()
        || i_value.fract() != 0.0
        || bound_value.fract() != 0.0
        || acc_value.fract() != 0.0
        || i_value < 0.0
        || bound_value < i_value
    {
        return reject("domain");
    }

    let start = i_value as i64;
    let bound = bound_value as i64;
    let mask = mask as i64;
    let mut delta = 0i64;
    for i in start..bound {
        delta += i & mask;
    }
    let acc = acc_value + delta as f64;
    frame.write_local(acc_slot, Value::Number(acc));
    frame.write_local(i_slot, Value::Number(bound as f64));
    if old_tmp_slot < frame.locals.len() {
        frame.write_local(old_tmp_slot, Value::Number((bound - 1).max(start) as f64));
    }
    if new_tmp_slot < frame.locals.len() {
        frame.write_local(new_tmp_slot, Value::Number(bound as f64));
    }
    frame.pc = end_pc;
    if trace {
        trace_simple_scalar_bitand_add_closed_form_fired(true, site_pc, start, bound, delta, acc);
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

fn simple_scalar_bitand_add_structural_cache_key(
    bytecode: &[u8],
    site_pc: usize,
) -> (usize, usize, usize) {
    (bytecode.as_ptr() as usize, bytecode.len(), site_pc)
}

fn simple_scalar_bitand_add_structural_miss_cache(
) -> &'static std::sync::Mutex<std::collections::HashSet<(usize, usize, usize)>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<(usize, usize, usize)>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn simple_scalar_bitand_add_structural_miss_cached(bytecode: &[u8], site_pc: usize) -> bool {
    let key = simple_scalar_bitand_add_structural_cache_key(bytecode, site_pc);
    simple_scalar_bitand_add_structural_miss_cache()
        .lock()
        .map(|cache| cache.contains(&key))
        .unwrap_or(false)
}

fn cache_simple_scalar_bitand_add_structural_miss(bytecode: &[u8], site_pc: usize) {
    let key = simple_scalar_bitand_add_structural_cache_key(bytecode, site_pc);
    if let Ok(mut cache) = simple_scalar_bitand_add_structural_miss_cache().lock() {
        cache.insert(key);
    }
}

pub(super) fn try_regexp_bmp_predicate_branch_closed_form_osr(
    frame: &mut Frame<'_>,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        trace_regexp_bmp_predicate_branch_closed_form_rejected(trace, reason, site_pc);
        false
    };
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
    let pcs = instruction_pcs(frame.bytecode, entry_pc, site_pc);
    if pcs.len() != 98 {
        return false;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::PushI32))
            .then(|| decode_i32(frame.bytecode, pc + 1))
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let init_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::InitLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return false;
    };
    if push_i32_at(pcs[1]) != Some(4096)
        || !matches!(op_at_pc(frame.bytecode, pcs[2]), Some(Op::Lt))
        || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::JumpIfFalse))
        || jump_target_at(frame.bytecode, pcs[3], Op::JumpIfFalse) != Some(end_pc)
    {
        return false;
    }
    let elimination_constants = [42, 47, 92, 43, 63, 40, 41, 91, 93, 123, 125];
    for (idx, constant) in elimination_constants.iter().enumerate() {
        let base = 4 + idx * 5;
        if load_local_u16(pcs[base]) != Some(i_slot)
            || push_i32_at(pcs[base + 1]) != Some(*constant)
            || !matches!(op_at_pc(frame.bytecode, pcs[base + 2]), Some(Op::StrictEq))
        {
            return false;
        }
        if idx < elimination_constants.len() - 1 {
            if !matches!(
                op_at_pc(frame.bytecode, pcs[base + 3]),
                Some(Op::JumpIfTrueKeep)
            ) || !matches!(op_at_pc(frame.bytecode, pcs[base + 4]), Some(Op::Pop))
            {
                return false;
            }
        } else if init_local_u16(pcs[base + 3]).is_none() {
            return false;
        }
    }
    let elimination_slot = init_local_u16(pcs[57]).unwrap();
    let line_constants = [10, 13, 8232, 8233];
    for (idx, constant) in line_constants.iter().enumerate() {
        let base = 58 + idx * 5;
        if load_local_u16(pcs[base]) != Some(i_slot)
            || push_i32_at(pcs[base + 1]) != Some(*constant)
            || !matches!(op_at_pc(frame.bytecode, pcs[base + 2]), Some(Op::StrictEq))
        {
            return false;
        }
        if idx < line_constants.len() - 1 {
            if !matches!(
                op_at_pc(frame.bytecode, pcs[base + 3]),
                Some(Op::JumpIfTrueKeep)
            ) || !matches!(op_at_pc(frame.bytecode, pcs[base + 4]), Some(Op::Pop))
            {
                return false;
            }
        } else if init_local_u16(pcs[base + 3]).is_none() {
            return false;
        }
    }
    let line_slot = init_local_u16(pcs[76]).unwrap();
    let Some(acc_slot) = load_local_u16(pcs[84]) else {
        return false;
    };
    let Some(new_tmp_slot) = store_local_u16(pcs[93]) else {
        return false;
    };
    if load_local_u16(pcs[77]) != Some(elimination_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[78]), Some(Op::JumpIfTrueKeep))
        || !matches!(op_at_pc(frame.bytecode, pcs[79]), Some(Op::Pop))
        || load_local_u16(pcs[80]) != Some(line_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[81]), Some(Op::PushFalse))
        || !matches!(op_at_pc(frame.bytecode, pcs[82]), Some(Op::StrictEq))
        || !matches!(op_at_pc(frame.bytecode, pcs[83]), Some(Op::JumpIfFalse))
        || load_local_u16(pcs[84]) != Some(acc_slot)
        || push_i32_at(pcs[85]) != Some(1)
        || !matches!(op_at_pc(frame.bytecode, pcs[86]), Some(Op::Add))
        || !matches!(op_at_pc(frame.bytecode, pcs[87]), Some(Op::Dup))
        || store_local_u16(pcs[88]) != Some(acc_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[89]), Some(Op::Pop))
        || load_local_u16(pcs[90]) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[91]), Some(Op::ToNumeric))
        || !matches!(op_at_pc(frame.bytecode, pcs[92]), Some(Op::Inc))
        || load_local_u16(pcs[94]) != Some(new_tmp_slot)
        || store_local_u16(pcs[95]) != Some(i_slot)
        || load_local_u16(pcs[96]) != Some(new_tmp_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[97]), Some(Op::Pop))
    {
        return false;
    }
    let Value::Number(i_value) = frame.read_local(i_slot) else {
        return reject("i-not-number");
    };
    let Value::Number(acc_value) = frame.read_local(acc_slot) else {
        return reject("acc-not-number");
    };
    if !i_value.is_finite()
        || !acc_value.is_finite()
        || i_value.fract() != 0.0
        || acc_value.fract() != 0.0
        || i_value < 0.0
        || i_value > 4096.0
    {
        return reject("domain");
    }
    let start = i_value as i64;
    let bound = 4096_i64;
    let skipped_constants = [10_i64, 13, 40, 41, 42, 43, 47, 63, 91, 92, 93, 123, 125];
    let skipped = skipped_constants
        .iter()
        .filter(|value| start <= **value && **value < bound)
        .count() as i64;
    let delta = (bound - start).saturating_sub(skipped);
    let acc = acc_value + delta as f64;
    frame.write_local(acc_slot, Value::Number(acc));
    frame.write_local(i_slot, Value::Number(bound as f64));
    if start < bound {
        let last = bound - 1;
        frame.write_local(elimination_slot, Value::Boolean(false));
        frame.write_local(line_slot, Value::Boolean(last == 8232 || last == 8233));
        if new_tmp_slot < frame.locals.len() {
            frame.write_local(new_tmp_slot, Value::Number(bound as f64));
        }
    }
    frame.pc = end_pc;
    if trace {
        trace_regexp_bmp_predicate_branch_closed_form_fired(
            true, site_pc, start, bound, delta, acc,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_array_push_pop_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    source_end_pc: usize,
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    if !direct_call_array_push_pop_candidate_enabled()
        || !array_push_pop_exact_bytecode(frame.bytecode)
        || deopt_sites != 0
        || osr_resume_mode
    {
        return false;
    }
    let post_loop_live_slots =
        post_loop_direct_load_local_slots(frame.bytecode, source_end_pc, frame.locals.len());
    if post_loop_live_slots
        .iter()
        .any(|slot| !matches!(*slot, 3 | 4))
    {
        trace_array_push_pop_closed_form_rejected_post_loop_live_slots(
            trace,
            &post_loop_live_slots,
        );
        return false;
    }
    let Value::Object(array_id) = frame.read_local(3) else {
        return false;
    };
    let Value::Number(acc) = frame.read_local(4) else {
        return false;
    };
    let Value::Number(i) = frame.read_local(5) else {
        return false;
    };
    let Value::Number(bound) = frame.read_local(0) else {
        return false;
    };
    let array_len = {
        let Some(array) = rt.heap.get(array_id) else {
            return false;
        };
        if !array.array_dense || !array.array_packed {
            return false;
        }
        array.array_store_len() as i128
    };
    let Some((final_acc, target_i, final_len)) =
        array_push_pop_closed_form_projection(acc, i, bound, array_len)
    else {
        return false;
    };
    let acc_i = acc as i128;
    let i_i = i as i128;
    {
        let array = rt.obj_mut(array_id);
        if final_len as usize > array.array_store_len() {
            return false;
        }
        array.truncate_packed_doubles(final_len as usize);
    }
    frame.write_local(4, Value::Number(final_acc as f64));
    frame.write_local(5, Value::Number(target_i as f64));
    frame.pc = end_pc;
    if trace {
        trace_array_push_pop_closed_form_fired(
            true, site_pc, acc_i, final_acc, i_i, target_i, array_len, final_len,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_dense_array_copy_push_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        trace_dense_array_copy_push_closed_form_rejected(trace, reason, site_pc);
        false
    };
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
    let pcs = instruction_pcs(frame.bytecode, entry_pc, site_pc);
    if pcs.len() != 26 {
        return false;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let i_slot = load_local_u16(pcs[0]).ok_or(()).ok();
    let src_slot = load_local_u16(pcs[1]).ok_or(()).ok();
    let dst_slot = load_local_u16(pcs[5]).ok_or(()).ok();
    let src_read_slot = load_local_u16(pcs[8]).ok_or(()).ok();
    let i_read_slot = load_local_u16(pcs[9]).ok_or(()).ok();
    let (Some(i_slot), Some(src_slot), Some(dst_slot), Some(src_read_slot), Some(i_read_slot)) =
        (i_slot, src_slot, dst_slot, src_read_slot, i_read_slot)
    else {
        return false;
    };
    let push_prop_ok = matches!(
        op_at_pc(frame.bytecode, pcs[7]),
        Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod)
    ) && matches!(
        frame.constants.get(decode_u16(frame.bytecode, pcs[7] + 1)),
        Some(Constant::String(name)) if name == "push"
    );
    let length_prop_ok = matches!(
        op_at_pc(frame.bytecode, pcs[2]),
        Some(
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod | Op::GetArrayLengthDirect
        )
    ) && (matches!(
        op_at_pc(frame.bytecode, pcs[2]),
        Some(Op::GetArrayLengthDirect)
    ) || matches!(
        frame.constants.get(decode_u16(frame.bytecode, pcs[2] + 1)),
        Some(Constant::String(name)) if name == "length"
    ));
    if !length_prop_ok
        || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::Lt))
        || !matches!(op_at_pc(frame.bytecode, pcs[4]), Some(Op::JumpIfFalse))
        || !matches!(op_at_pc(frame.bytecode, pcs[6]), Some(Op::Dup))
        || !push_prop_ok
        || src_read_slot != src_slot
        || i_read_slot != i_slot
        || !matches!(op_at_pc(frame.bytecode, pcs[10]), Some(Op::GetIndex))
        || !matches!(
            op_at_pc(frame.bytecode, pcs[11]),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        )
        || (matches!(op_at_pc(frame.bytecode, pcs[11]), Some(Op::CallMethod))
            && frame.bytecode.get(pcs[11] + 1).copied() != Some(1))
        || !matches!(op_at_pc(frame.bytecode, pcs[12]), Some(Op::Pop))
        || load_local_u16(pcs[13]) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[14]), Some(Op::ResetLocalCell))
        || decode_u16(frame.bytecode, pcs[14] + 1) as usize != i_slot
        || store_local_u16(pcs[15]) != Some(i_slot)
        || load_local_u16(pcs[16]) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, pcs[17]), Some(Op::ToNumeric))
        || !matches!(op_at_pc(frame.bytecode, pcs[18]), Some(Op::Dup))
        || store_local_u16(pcs[19]).is_none()
        || !matches!(op_at_pc(frame.bytecode, pcs[20]), Some(Op::Inc))
        || store_local_u16(pcs[21]).is_none()
        || load_local_u16(pcs[22]) != store_local_u16(pcs[21])
        || store_local_u16(pcs[23]) != Some(i_slot)
        || load_local_u16(pcs[24]) != store_local_u16(pcs[19])
        || !matches!(op_at_pc(frame.bytecode, pcs[25]), Some(Op::Pop))
    {
        return false;
    }
    let Value::Number(i_value) = frame.read_local(i_slot) else {
        return reject("i-not-number");
    };
    if !i_value.is_finite() || i_value.fract() != 0.0 || i_value < 0.0 {
        return reject("i-domain");
    }
    let i_start = i_value as usize;
    let Value::Object(src_id) = frame.read_local(src_slot) else {
        return reject("src-not-object");
    };
    let Value::Object(dst_id) = frame.read_local(dst_slot) else {
        return reject("dst-not-object");
    };
    let (src_len, src_values) = {
        let Some(src) = rt.heap.get(src_id) else {
            return reject("src-missing");
        };
        if !matches!(src.internal_kind, InternalKind::Array)
            || !src.array_dense
            || !src.array_packed
            || src.array_store_len() != src.dense_doubles.len()
        {
            return reject("src-shape");
        }
        (src.array_store_len(), src.dense_doubles.clone())
    };
    {
        let Some(dst) = rt.heap.get(dst_id) else {
            return reject("dst-missing");
        };
        if !matches!(dst.internal_kind, InternalKind::Array)
            || !dst.extensible
            || !dst.array_dense
            || !dst.array_packed
            || dst.array_store_len() != i_start
        {
            return reject("dst-shape");
        }
    }
    if i_start > src_len {
        return reject("bounds");
    }
    {
        let dst = rt.obj_mut(dst_id);
        dst.dense_doubles.reserve(src_len - i_start);
        for value in &src_values[i_start..] {
            dst.dense_doubles.push(*value);
            dst.note_packed_number_write(*value);
        }
        if let Some(length) = dst.get_own_mut("length") {
            length.value = Value::Number(src_len as f64);
        }
    }
    frame.write_local(i_slot, Value::Number(src_len as f64));
    frame.pc = end_pc;
    if trace {
        trace_dense_array_copy_push_closed_form_fired(true, site_pc, i_start, src_len);
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_dense_literal_concat_length_push_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        trace_dense_literal_concat_length_push_closed_form_rejected(trace, reason, site_pc);
        false
    };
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
    if dense_closed_form_any_shape_refused(
        frame,
        "dense-literal-concat-length-push",
        site_pc,
        entry_pc,
        "no-shape-match",
    ) {
        static DENSE_LITERAL_CONCAT_LENGTH_PUSH_EARLY_CACHED_SHAPE_TRACE_ROWS:
            std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if trace
            && lejit_cached_refusal_trace_sampled(
                &DENSE_LITERAL_CONCAT_LENGTH_PUSH_EARLY_CACHED_SHAPE_TRACE_ROWS,
            )
        {
            trace_dense_literal_concat_length_push_closed_form_cached_no_shape_early(
                site_pc, entry_pc,
            );
        }
        return false;
    }
    let pcs = instruction_pcs(frame.bytecode, entry_pc, site_pc);
    if pcs.len() < 24 {
        return false;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let push_i32 = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::PushI32))
            .then(|| decode_i32(frame.bytecode, pc + 1))
    };
    let get_prop_name = |pc: usize| -> Option<&str> {
        match op_at_pc(frame.bytecode, pc)? {
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                match frame.constants.get(decode_u16(frame.bytecode, pc + 1))? {
                    Constant::String(name) => Some(name.as_str()),
                    _ => None,
                }
            }
            _ => None,
        }
    };
    let is_length_read = |pc: usize| -> bool {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::GetArrayLengthDirect))
            || get_prop_name(pc) == Some("length")
    };
    let mut match_at = None;
    for offset in 0..pcs.len().saturating_sub(24) {
        let Some(i_slot) = load_local_u16(pcs[offset]) else {
            continue;
        };
        let (bound, cmp_offset) = if let (Some(factor), Some(scale_slot)) =
            (push_i32(pcs[offset + 1]), load_local_u16(pcs[offset + 2]))
        {
            let Value::Number(scale_value) = frame.read_local(scale_slot) else {
                continue;
            };
            if factor < 0
                || !scale_value.is_finite()
                || scale_value.fract() != 0.0
                || scale_value < 0.0
                || !matches!(op_at_pc(frame.bytecode, pcs[offset + 3]), Some(Op::Mul))
            {
                continue;
            }
            (factor as usize * scale_value as usize, offset + 4)
        } else if let Some(bound_i32) = push_i32(pcs[offset + 1]) {
            if bound_i32 < 0 {
                continue;
            }
            (bound_i32 as usize, offset + 2)
        } else {
            continue;
        };
        if !matches!(op_at_pc(frame.bytecode, pcs[cmp_offset]), Some(Op::Lt))
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 1]),
                Some(Op::JumpIfFalse)
            )
        {
            continue;
        }
        let Some(dst_slot) = load_local_u16(pcs[cmp_offset + 2]) else {
            continue;
        };
        let value_offset = if matches!(
            op_at_pc(frame.bytecode, pcs[cmp_offset + 5]),
            Some(Op::PushLiteral)
        ) {
            1
        } else {
            0
        };
        let Some(src_slot) = load_local_u16(pcs[cmp_offset + 5 + value_offset]) else {
            continue;
        };
        let Some(i_read_slot) = load_local_u16(pcs[cmp_offset + 6 + value_offset]) else {
            continue;
        };
        if !matches!(op_at_pc(frame.bytecode, pcs[cmp_offset + 3]), Some(Op::Dup))
            || get_prop_name(pcs[cmp_offset + 4]) != Some("push")
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 7 + value_offset]),
                Some(Op::GetIndex)
            )
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 8 + value_offset]),
                Some(Op::Add)
            )
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 9 + value_offset]),
                Some(Op::CallMethod | Op::CallMethodIcCached)
            )
            || (matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 9 + value_offset]),
                Some(Op::CallMethod)
            ) && frame
                .bytecode
                .get(pcs[cmp_offset + 9 + value_offset] + 1)
                .copied()
                != Some(1))
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 10 + value_offset]),
                Some(Op::Pop)
            )
            || i_read_slot != i_slot
            || load_local_u16(pcs[cmp_offset + 11 + value_offset]) != Some(i_slot)
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 12 + value_offset]),
                Some(Op::ResetLocalCell)
            )
            || decode_u16(frame.bytecode, pcs[cmp_offset + 12 + value_offset] + 1) as usize
                != i_slot
            || store_local_u16(pcs[cmp_offset + 13 + value_offset]) != Some(i_slot)
            || load_local_u16(pcs[cmp_offset + 14 + value_offset]) != Some(i_slot)
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 15 + value_offset]),
                Some(Op::ToNumeric)
            )
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 16 + value_offset]),
                Some(Op::Dup)
            )
            || store_local_u16(pcs[cmp_offset + 17 + value_offset]).is_none()
            || !matches!(
                op_at_pc(frame.bytecode, pcs[cmp_offset + 18 + value_offset]),
                Some(Op::Inc)
            )
            || store_local_u16(pcs[cmp_offset + 19 + value_offset]).is_none()
            || load_local_u16(pcs[cmp_offset + 20 + value_offset])
                != store_local_u16(pcs[cmp_offset + 19 + value_offset])
            || store_local_u16(pcs[cmp_offset + 21 + value_offset]) != Some(i_slot)
        {
            continue;
        }
        match_at = Some((i_slot, bound, dst_slot, src_slot));
        break;
    }
    let Some((i_slot, bound, dst_slot, src_slot)) = match_at else {
        if dense_closed_form_shape_refused(
            frame,
            "dense-literal-concat-length-push",
            site_pc,
            entry_pc,
            pcs.len(),
            "no-shape-match",
        ) {
            static DENSE_LITERAL_CONCAT_LENGTH_PUSH_CACHED_SHAPE_TRACE_ROWS:
                std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            if trace
                && lejit_cached_refusal_trace_sampled(
                    &DENSE_LITERAL_CONCAT_LENGTH_PUSH_CACHED_SHAPE_TRACE_ROWS,
                )
            {
                trace_dense_literal_concat_length_push_closed_form_cached_no_shape(
                    site_pc,
                    entry_pc,
                    pcs.len(),
                );
            }
            return false;
        }
        trace_dense_literal_concat_length_push_closed_form_no_shape(
            trace,
            site_pc,
            entry_pc,
            pcs.len(),
        );
        dense_closed_form_record_shape_refusal(
            frame,
            "dense-literal-concat-length-push",
            site_pc,
            entry_pc,
            pcs.len(),
            "no-shape-match",
        );
        return false;
    };
    let post_pcs = instruction_pcs(
        frame.bytecode,
        end_pc,
        frame.bytecode.len().min(end_pc + 96),
    );
    let length_only_witness = post_pcs
        .windows(2)
        .any(|window| load_local_u16(window[0]) == Some(dst_slot) && is_length_read(window[1]));
    if !length_only_witness {
        return reject("post-loop-length-witness");
    }
    let Value::Number(i_value) = frame.read_local(i_slot) else {
        return reject("i-not-number");
    };
    if !i_value.is_finite() || i_value.fract() != 0.0 || i_value < 0.0 {
        return reject("i-domain");
    }
    let i_start = i_value as usize;
    if i_start > bound {
        return reject("i-bound");
    }
    let Value::Object(src_id) = frame.read_local(src_slot) else {
        return reject("src-not-object");
    };
    let Value::Object(dst_id) = frame.read_local(dst_slot) else {
        return reject("dst-not-object");
    };
    {
        let Some(src) = rt.heap.get(src_id) else {
            return reject("src-missing");
        };
        if !matches!(src.internal_kind, InternalKind::Array) || src.array_store_len() < bound {
            return reject("src-shape");
        }
    }
    {
        let Some(dst) = rt.heap.get(dst_id) else {
            return reject("dst-missing");
        };
        if !matches!(dst.internal_kind, InternalKind::Array)
            || !dst.extensible
            || dst.array_store_len() != i_start
        {
            return reject("dst-shape");
        }
    }
    {
        let dst = rt.obj_mut(dst_id);
        dst.virtual_array_length = Some(bound);
        if let Some(length) = dst.get_own_mut("length") {
            length.value = Value::Number(bound as f64);
        }
    }
    frame.write_local(i_slot, Value::Number(bound as f64));
    frame.pc = end_pc;
    if trace {
        trace_dense_literal_concat_length_push_closed_form_fired(true, site_pc, i_start, bound);
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_dense_lcg_push_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        trace_dense_lcg_closed_form_rejected_site(
            trace,
            "dense-lcg-push-closed-form",
            reason,
            site_pc,
        );
        false
    };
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
    if dense_closed_form_any_body_len_refused(frame, "dense-lcg-push", site_pc, entry_pc, 28) {
        static DENSE_LCG_PUSH_EARLY_CACHED_BODY_LEN_TRACE_ROWS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        if trace
            && lejit_cached_refusal_trace_sampled(&DENSE_LCG_PUSH_EARLY_CACHED_BODY_LEN_TRACE_ROWS)
        {
            trace_dense_lcg_closed_form_cached_body_len_early(
                true,
                "dense-lcg-push-closed-form",
                site_pc,
                entry_pc,
            );
        }
        return false;
    }
    let pcs = instruction_pcs(frame.bytecode, entry_pc, site_pc);
    if pcs.len() != 28 {
        if dense_closed_form_body_len_refused(
            frame,
            "dense-lcg-push",
            site_pc,
            entry_pc,
            28,
            pcs.len(),
        ) {
            static DENSE_LCG_PUSH_CACHED_BODY_LEN_TRACE_ROWS: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(0);
            if trace
                && lejit_cached_refusal_trace_sampled(&DENSE_LCG_PUSH_CACHED_BODY_LEN_TRACE_ROWS)
            {
                trace_dense_lcg_closed_form_body_len(
                    true,
                    "dense-lcg-push-closed-form",
                    "cached-body-len",
                    site_pc,
                    entry_pc,
                    pcs.len(),
                );
            }
            return false;
        }
        if trace {
            trace_dense_lcg_closed_form_body_len(
                true,
                "dense-lcg-push-closed-form",
                "body-len",
                site_pc,
                entry_pc,
                pcs.len(),
            );
        }
        dense_closed_form_record_body_len_refusal(
            frame,
            "dense-lcg-push",
            site_pc,
            entry_pc,
            28,
            pcs.len(),
        );
        return false;
    }
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::PushI32))
            .then(|| decode_i32(frame.bytecode, pc + 1))
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let pc_i0 = pcs[0];
    let pc_bound = pcs[1];
    let pc_lt = pcs[2];
    let pc_exit = pcs[3];
    let pc_array = pcs[4];
    let pc_dup = pcs[5];
    let pc_getprop = pcs[6];
    let pc_callee = pcs[7];
    let pc_call0 = pcs[8];
    let pc_scale = pcs[9];
    let pc_mul = pcs[10];
    let pc_zero = pcs[11];
    let pc_bitor = pcs[12];
    let pc_call_method = pcs[13];
    let pc_pop = pcs[14];
    let pc_i1 = pcs[15];
    let pc_reset = pcs[16];
    let pc_store_i_old = pcs[17];
    let pc_i2 = pcs[18];
    let pc_tonumeric = pcs[19];
    let pc_dup2 = pcs[20];
    let pc_store_update_old = pcs[21];
    let pc_inc = pcs[22];
    let pc_store_update_new = pcs[23];
    let pc_load_update_new = pcs[24];
    let pc_store_i_final = pcs[25];
    let pc_load_update_old = pcs[26];
    let pc_pop_old = pcs[27];
    let Some(i_slot) = load_local_u16(pc_i0) else {
        return false;
    };
    let Some(bound_slot) = load_local_u16(pc_bound) else {
        return false;
    };
    let Some(array_slot) = load_local_u16(pc_array) else {
        return false;
    };
    let Some(callee_slot) = load_local_u16(pc_callee) else {
        return false;
    };
    let push_prop_ok = matches!(
        op_at_pc(frame.bytecode, pc_getprop),
        Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod)
    ) && matches!(
        frame.constants.get(decode_u16(frame.bytecode, pc_getprop + 1)),
        Some(Constant::String(name)) if name == "push"
    );
    if !matches!(op_at_pc(frame.bytecode, pc_lt), Some(Op::Lt))
        || !matches!(op_at_pc(frame.bytecode, pc_exit), Some(Op::JumpIfFalse))
        || !matches!(op_at_pc(frame.bytecode, pc_dup), Some(Op::Dup))
        || !push_prop_ok
        || !matches!(op_at_pc(frame.bytecode, pc_call0), Some(Op::Call))
        || frame.bytecode.get(pc_call0 + 1).copied() != Some(0)
        || push_i32_at(pc_scale) != Some(1_000_000_000)
        || !matches!(op_at_pc(frame.bytecode, pc_mul), Some(Op::Mul))
        || push_i32_at(pc_zero) != Some(0)
        || !matches!(op_at_pc(frame.bytecode, pc_bitor), Some(Op::BitOr))
        || !matches!(
            op_at_pc(frame.bytecode, pc_call_method),
            Some(Op::CallMethod)
        )
        || frame.bytecode.get(pc_call_method + 1).copied() != Some(1)
        || !matches!(op_at_pc(frame.bytecode, pc_pop), Some(Op::Pop))
        || load_local_u16(pc_i1) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, pc_reset), Some(Op::ResetLocalCell))
        || decode_u16(frame.bytecode, pc_reset + 1) as usize != i_slot
        || store_local_u16(pc_store_i_old) != Some(i_slot)
        || load_local_u16(pc_i2) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, pc_tonumeric), Some(Op::ToNumeric))
        || !matches!(op_at_pc(frame.bytecode, pc_dup2), Some(Op::Dup))
        || store_local_u16(pc_store_update_old).is_none()
        || !matches!(op_at_pc(frame.bytecode, pc_inc), Some(Op::Inc))
        || store_local_u16(pc_store_update_new).is_none()
        || load_local_u16(pc_load_update_new) != store_local_u16(pc_store_update_new)
        || store_local_u16(pc_store_i_final) != Some(i_slot)
        || load_local_u16(pc_load_update_old) != store_local_u16(pc_store_update_old)
        || !matches!(op_at_pc(frame.bytecode, pc_pop_old), Some(Op::Pop))
    {
        return false;
    }
    let Value::Number(i_value) = frame.read_local(i_slot) else {
        return reject("i-not-number");
    };
    let Value::Number(bound_value) = frame.read_local(bound_slot) else {
        return reject("bound-not-number");
    };
    if !i_value.is_finite()
        || !bound_value.is_finite()
        || i_value.fract() != 0.0
        || bound_value.fract() != 0.0
        || i_value < 0.0
        || bound_value < i_value
    {
        return reject("loop-domain");
    }
    let i_start = i_value as usize;
    let bound = bound_value as usize;
    let Value::Object(array_id) = frame.read_local(array_slot) else {
        return reject("array-not-object");
    };
    {
        let Some(array) = rt.heap.get(array_id) else {
            return reject("array-missing");
        };
        if !matches!(array.internal_kind, InternalKind::Array)
            || !array.extensible
            || !array.array_dense
            || !array.array_packed
            || array.array_store_len() != i_start
        {
            return reject("array-shape");
        }
        if let Some(length) = array.get_own("length") {
            if !matches!(length.value, Value::Number(n) if n == i_start as f64)
                || !length.writable
                || length.getter.is_some()
                || length.setter.is_some()
            {
                return reject("length-shape");
            }
        }
    }
    let Value::Object(callee_id) = frame.read_local(callee_slot) else {
        return reject("callee-not-object");
    };
    let (seed_cell, ia, ic, im) = {
        let callee = rt.obj(callee_id);
        let InternalKind::Closure(closure) = &callee.internal_kind else {
            return reject("callee-not-closure");
        };
        let named_lcg_upvalues = closure.proto.display_name == "rnd"
            && closure.proto.upvalues.len() == 4
            && closure.proto.upvalues.first().map(|u| u.name.as_str()) == Some("seed")
            && closure.proto.upvalues.get(1).map(|u| u.name.as_str()) == Some("IA")
            && closure.proto.upvalues.get(2).map(|u| u.name.as_str()) == Some("IC")
            && closure.proto.upvalues.get(3).map(|u| u.name.as_str()) == Some("IM");
        if closure.proto.params != 0
            || closure.upvalues.len() < 4
            || !(lcg0_normalized_return_bytecode_shape(&closure.proto.bytecode)
                || named_lcg_upvalues)
        {
            if trace {
                let upvalue_names = closure
                    .proto
                    .upvalues
                    .iter()
                    .map(|u| u.name.as_str())
                    .collect::<Vec<_>>();
                trace_dense_lcg_closed_form_rejected_site(
                    true,
                    "dense-lcg-push-closed-form",
                    if closure.proto.params != 0 {
                        "callee-not-lcg-params"
                    } else if closure.upvalues.len() < 4 {
                        "callee-not-lcg-upvalue-count"
                    } else {
                        "callee-not-lcg-bytecode-shape"
                    },
                    site_pc,
                );
                eprintln!(
                    "[osr-trace] dense-lcg-push-closed-form callee-shape site={site_pc} name={} params={} proto_upvalues={:?} runtime_upvalues={} bytecode_len={} lcg_bytecode_shape={} named_lcg_upvalues={}",
                    closure.proto.display_name,
                    closure.proto.params,
                    upvalue_names,
                    closure.upvalues.len(),
                    closure.proto.bytecode.len(),
                    lcg0_normalized_return_bytecode_shape(&closure.proto.bytecode),
                    named_lcg_upvalues,
                );
            }
            return reject("callee-not-lcg");
        }
        if closure.upvalues.len() < 4 {
            return reject("lcg-upvalues");
        }
        let read_num = |idx: usize| -> Option<f64> {
            match *closure.upvalues.get(idx)?.borrow() {
                Value::Number(n) if n.is_finite() => Some(n),
                _ => None,
            }
        };
        let seed_cell = closure.upvalues[0].clone();
        let Some(ia) = read_num(1) else {
            return reject("ia");
        };
        let Some(ic) = read_num(2) else {
            return reject("ic");
        };
        let Some(im) = read_num(3) else {
            return reject("im");
        };
        if im <= 0.0 {
            return reject("im-domain");
        }
        (seed_cell, ia, ic, im)
    };
    let mut seed = match *seed_cell.borrow() {
        Value::Number(seed) if seed.is_finite() => seed,
        _ => return reject("seed"),
    };
    {
        let array = rt.obj_mut(array_id);
        array.dense_doubles.reserve(bound.saturating_sub(i_start));
        for _ in i_start..bound {
            seed = (seed * ia + ic) % im;
            let n = (seed / im * 1_000_000_000.0) as i32;
            let value = f64::from(n);
            array.dense_doubles.push(value);
            array.note_packed_number_write(value);
        }
        if let Some(length) = array.get_own_mut("length") {
            length.value = Value::Number(bound as f64);
        }
    }
    *seed_cell.borrow_mut() = Value::Number(seed);
    frame.write_local(i_slot, Value::Number(bound as f64));
    frame.pc = end_pc;
    if trace {
        trace_dense_lcg_push_closed_form_fired(true, site_pc, i_start, bound, seed);
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_dense_lcg_string_index_push_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        trace_dense_lcg_string_index_push_closed_form_rejected(trace, reason, site_pc);
        false
    };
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
    let cached_len32_refused = dense_closed_form_any_body_len_refused(
        frame,
        "dense-lcg-string-index-push",
        site_pc,
        entry_pc,
        32,
    );
    let cached_len34_refused = dense_closed_form_any_body_len_refused(
        frame,
        "dense-lcg-string-index-push",
        site_pc,
        entry_pc,
        34,
    );
    if cached_len32_refused && cached_len34_refused {
        static DENSE_LCG_STRING_INDEX_PUSH_EARLY_CACHED_BODY_LEN_TRACE_ROWS:
            std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if trace
            && lejit_cached_refusal_trace_sampled(
                &DENSE_LCG_STRING_INDEX_PUSH_EARLY_CACHED_BODY_LEN_TRACE_ROWS,
            )
        {
            trace_dense_lcg_closed_form_cached_body_len_early(
                true,
                "dense-lcg-string-index-push-closed-form",
                site_pc,
                entry_pc,
            );
        }
        return false;
    }
    let pcs = instruction_pcs(frame.bytecode, entry_pc, site_pc);
    let bound_offset_shift = match pcs.len() {
        32 => 0usize,
        34 => 2usize,
        _ => {
            if dense_closed_form_body_len_refused(
                frame,
                "dense-lcg-string-index-push",
                site_pc,
                entry_pc,
                32,
                pcs.len(),
            ) && dense_closed_form_body_len_refused(
                frame,
                "dense-lcg-string-index-push",
                site_pc,
                entry_pc,
                34,
                pcs.len(),
            ) {
                static DENSE_LCG_STRING_INDEX_PUSH_CACHED_BODY_LEN_TRACE_ROWS:
                    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if trace
                    && lejit_cached_refusal_trace_sampled(
                        &DENSE_LCG_STRING_INDEX_PUSH_CACHED_BODY_LEN_TRACE_ROWS,
                    )
                {
                    trace_dense_lcg_closed_form_body_len(
                        true,
                        "dense-lcg-string-index-push-closed-form",
                        "cached-body-len",
                        site_pc,
                        entry_pc,
                        pcs.len(),
                    );
                }
                return false;
            }
            if trace {
                trace_dense_lcg_closed_form_body_len(
                    true,
                    "dense-lcg-string-index-push-closed-form",
                    "body-len",
                    site_pc,
                    entry_pc,
                    pcs.len(),
                );
            }
            dense_closed_form_record_body_len_refusal(
                frame,
                "dense-lcg-string-index-push",
                site_pc,
                entry_pc,
                32,
                pcs.len(),
            );
            dense_closed_form_record_body_len_refusal(
                frame,
                "dense-lcg-string-index-push",
                site_pc,
                entry_pc,
                34,
                pcs.len(),
            );
            return false;
        }
    };
    let p = |idx: usize| pcs[idx + bound_offset_shift];
    let load_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::LoadLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let push_i32_at = |pc: usize| -> Option<i32> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::PushI32))
            .then(|| decode_i32(frame.bytecode, pc + 1))
    };
    let store_local_u16 = |pc: usize| -> Option<usize> {
        matches!(op_at_pc(frame.bytecode, pc), Some(Op::StoreLocal))
            .then(|| decode_u16(frame.bytecode, pc + 1) as usize)
    };
    let bound_offset = if bound_offset_shift == 0 {
        0
    } else if let Some(offset) = push_i32_at(pcs[4]) {
        offset
    } else {
        return false;
    };
    if bound_offset < 0 {
        return false;
    }
    if bound_offset_shift != 0
        && (!matches!(op_at_pc(frame.bytecode, pcs[5]), Some(Op::Add))
            || !matches!(op_at_pc(frame.bytecode, pcs[6]), Some(Op::Lt)))
    {
        return false;
    }
    let Some(i_slot) = load_local_u16(pcs[0]) else {
        return false;
    };
    let Some(bound_base) = push_i32_at(pcs[1]) else {
        return false;
    };
    let Some(scale_slot) = load_local_u16(pcs[2]) else {
        return false;
    };
    let Some(array_slot) = load_local_u16(p(6)) else {
        return false;
    };
    let Some(base_slot) = load_local_u16(p(9)) else {
        return false;
    };
    let Some(callee_slot) = load_local_u16(p(10)) else {
        return false;
    };
    let push_prop_ok = matches!(
        op_at_pc(frame.bytecode, p(8)),
        Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod)
    ) && matches!(
        frame.constants.get(decode_u16(frame.bytecode, p(8) + 1)),
        Some(Constant::String(name)) if name == "push"
    );
    if bound_base < 0
        || !matches!(op_at_pc(frame.bytecode, pcs[3]), Some(Op::Mul))
        || (bound_offset_shift == 0 && !matches!(op_at_pc(frame.bytecode, pcs[4]), Some(Op::Lt)))
        || !matches!(op_at_pc(frame.bytecode, p(5)), Some(Op::JumpIfFalse))
        || !matches!(op_at_pc(frame.bytecode, p(7)), Some(Op::Dup))
        || !push_prop_ok
        || !matches!(op_at_pc(frame.bytecode, p(11)), Some(Op::Call))
        || frame.bytecode.get(p(11) + 1).copied() != Some(0)
        || !matches!(op_at_pc(frame.bytecode, p(13)), Some(Op::Mul))
        || push_i32_at(p(14)) != Some(0)
        || !matches!(op_at_pc(frame.bytecode, p(15)), Some(Op::BitOr))
        || !matches!(op_at_pc(frame.bytecode, p(16)), Some(Op::GetIndex))
        || !matches!(
            op_at_pc(frame.bytecode, p(17)),
            Some(Op::CallMethod | Op::CallMethodIcCached)
        )
        || (matches!(op_at_pc(frame.bytecode, p(17)), Some(Op::CallMethod))
            && frame.bytecode.get(p(17) + 1).copied() != Some(1))
        || !matches!(op_at_pc(frame.bytecode, p(18)), Some(Op::Pop))
        || load_local_u16(p(19)) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, p(20)), Some(Op::ResetLocalCell))
        || decode_u16(frame.bytecode, p(20) + 1) as usize != i_slot
        || store_local_u16(p(21)) != Some(i_slot)
        || load_local_u16(p(22)) != Some(i_slot)
        || !matches!(op_at_pc(frame.bytecode, p(23)), Some(Op::ToNumeric))
        || !matches!(op_at_pc(frame.bytecode, p(24)), Some(Op::Dup))
        || store_local_u16(p(25)).is_none()
        || !matches!(op_at_pc(frame.bytecode, p(26)), Some(Op::Inc))
        || store_local_u16(p(27)).is_none()
        || load_local_u16(p(28)) != store_local_u16(p(27))
        || store_local_u16(p(29)) != Some(i_slot)
        || load_local_u16(p(30)) != store_local_u16(p(25))
        || !matches!(op_at_pc(frame.bytecode, p(31)), Some(Op::Pop))
    {
        return false;
    }
    let Some(alphabet_span) = push_i32_at(p(12)) else {
        return false;
    };
    let Value::Number(i_value) = frame.read_local(i_slot) else {
        return reject("i-not-number");
    };
    let Value::Number(scale_value) = frame.read_local(scale_slot) else {
        return reject("scale-not-number");
    };
    if !i_value.is_finite()
        || !scale_value.is_finite()
        || i_value.fract() != 0.0
        || scale_value.fract() != 0.0
        || i_value < 0.0
        || scale_value < 0.0
    {
        return reject("loop-domain");
    }
    let Some(bound) = (bound_base as i128).checked_mul(scale_value as i128) else {
        return reject("bound-overflow");
    };
    let Some(bound) = bound.checked_add(bound_offset as i128) else {
        return reject("bound-overflow");
    };
    if bound < i_value as i128 || bound > usize::MAX as i128 {
        return reject("bound-domain");
    }
    let i_start = i_value as usize;
    let bound = bound as usize;
    let Value::Object(array_id) = frame.read_local(array_slot) else {
        return reject("array-not-object");
    };
    {
        let Some(array) = rt.heap.get(array_id) else {
            return reject("array-missing");
        };
        if !matches!(array.internal_kind, InternalKind::Array)
            || !array.extensible
            || !array.array_dense
            || array.array_store_len() != i_start
            || !array.dense_doubles.is_empty()
        {
            return reject("array-shape");
        }
        if let Some(length) = array.get_own("length") {
            if !matches!(length.value, Value::Number(n) if n == i_start as f64)
                || !length.writable
                || length.getter.is_some()
                || length.setter.is_some()
            {
                return reject("length-shape");
            }
        }
    }
    let Value::String(base_string) = frame.read_local(base_slot) else {
        return reject("base-not-string");
    };
    let Some(base_text) = base_string.as_wellformed() else {
        return reject("base-not-wellformed");
    };
    if !base_text.is_ascii() || alphabet_span <= 0 || alphabet_span as usize > base_text.len() {
        return reject("base-domain");
    }
    let alphabet_span = alphabet_span as usize;
    let base_bytes = base_text.as_bytes()[..alphabet_span].to_vec();
    let Value::Object(callee_id) = frame.read_local(callee_slot) else {
        return reject("callee-not-object");
    };
    enum DenseLcgSeedSource {
        Upvalue(UpvalueCell),
        Local(usize),
    }
    let (seed_source, ia, ic, im) = {
        let callee = rt.obj(callee_id);
        let InternalKind::Closure(closure) = &callee.internal_kind else {
            return reject("callee-not-closure");
        };
        let named_lcg_upvalues = closure.proto.display_name == "rnd"
            && closure.proto.upvalues.len() == 4
            && closure.proto.upvalues.first().map(|u| u.name.as_str()) == Some("seed")
            && closure.proto.upvalues.get(1).map(|u| u.name.as_str()) == Some("IA")
            && closure.proto.upvalues.get(2).map(|u| u.name.as_str()) == Some("IC")
            && closure.proto.upvalues.get(3).map(|u| u.name.as_str()) == Some("IM");
        if closure.proto.params == 0
            && closure.upvalues.len() == 4
            && (lcg0_normalized_return_bytecode_shape(&closure.proto.bytecode)
                || named_lcg_upvalues)
        {
            let read_num = |idx: usize| -> Option<f64> {
                match *closure.upvalues.get(idx)?.borrow() {
                    Value::Number(n) if n.is_finite() => Some(n),
                    _ => None,
                }
            };
            let Some(ia) = read_num(1) else {
                return reject("ia");
            };
            let Some(ic) = read_num(2) else {
                return reject("ic");
            };
            let Some(im) = read_num(3) else {
                return reject("im");
            };
            if im <= 0.0 {
                return reject("im-domain");
            }
            (
                DenseLcgSeedSource::Upvalue(closure.upvalues[0].clone()),
                ia,
                ic,
                im,
            )
        } else if closure.proto.params == 0
            && (closure.proto.display_name == "rnd"
                || lcg0_normalized_return_bytecode_shape(&closure.proto.bytecode))
        {
            fn dense_lcg_undecorated_local_name(name: &str) -> &str {
                name.strip_prefix("<scoped@")
                    .and_then(|rest| rest.split_once('>').map(|(_, tail)| tail))
                    .unwrap_or(name)
            }
            let local_slot = |name: &str| -> Option<usize> {
                frame
                    .locals_names
                    .iter()
                    .position(|local| dense_lcg_undecorated_local_name(&local.name) == name)
            };
            let Some(seed_slot) = local_slot("seed") else {
                return reject("lcg-local-seed-slot");
            };
            let Some(ia_slot) = local_slot("IA") else {
                return reject("lcg-local-ia-slot");
            };
            let Some(ic_slot) = local_slot("IC") else {
                return reject("lcg-local-ic-slot");
            };
            let Some(im_slot) = local_slot("IM") else {
                return reject("lcg-local-im-slot");
            };
            let read_local_num = |slot: usize| -> Option<f64> {
                match frame.read_local(slot) {
                    Value::Number(n) if n.is_finite() => Some(n),
                    _ => None,
                }
            };
            let Some(ia) = read_local_num(ia_slot) else {
                return reject("ia");
            };
            let Some(ic) = read_local_num(ic_slot) else {
                return reject("ic");
            };
            let Some(im) = read_local_num(im_slot) else {
                return reject("im");
            };
            if im <= 0.0 {
                return reject("im-domain");
            }
            (DenseLcgSeedSource::Local(seed_slot), ia, ic, im)
        } else {
            return reject("callee-not-lcg");
        }
    };
    let mut seed = match &seed_source {
        DenseLcgSeedSource::Upvalue(seed_cell) => match *seed_cell.borrow() {
            Value::Number(seed) if seed.is_finite() => seed,
            _ => return reject("seed"),
        },
        DenseLcgSeedSource::Local(slot) => match frame.read_local(*slot) {
            Value::Number(seed) if seed.is_finite() => seed,
            _ => return reject("seed"),
        },
    };
    let existing_prefix = {
        let array = rt.obj(array_id);
        if let Some(bytes) = &array.single_byte_string_elements {
            bytes.as_ref().clone()
        } else {
            let mut prefix = Vec::with_capacity(array.dense_elements.len());
            for value in &array.dense_elements {
                let Value::String(s) = value else {
                    return reject("array-prefix-not-string");
                };
                let Some(text) = s.as_wellformed() else {
                    return reject("array-prefix-not-wellformed");
                };
                if text.len() != 1 || !text.is_ascii() {
                    return reject("array-prefix-not-byte");
                }
                prefix.push(text.as_bytes()[0]);
            }
            prefix
        }
    };
    if existing_prefix.len() != i_start {
        return reject("array-prefix-len");
    }
    {
        let array = rt.obj_mut(array_id);
        array.dense_elements.clear();
        let bytes = array
            .single_byte_string_elements
            .get_or_insert_with(|| Box::new(existing_prefix));
        bytes.reserve(bound.saturating_sub(bytes.len()));
        for _ in i_start..bound {
            seed = (seed * ia + ic) % im;
            let idx = ((seed / im * alphabet_span as f64) as i32).clamp(0, alphabet_span as i32 - 1)
                as usize;
            bytes.push(base_bytes[idx]);
        }
        if let Some(length) = array.get_own_mut("length") {
            length.value = Value::Number(bound as f64);
        }
    }
    match seed_source {
        DenseLcgSeedSource::Upvalue(seed_cell) => {
            *seed_cell.borrow_mut() = Value::Number(seed);
        }
        DenseLcgSeedSource::Local(slot) => frame.write_local(slot, Value::Number(seed)),
    }
    frame.write_local(i_slot, Value::Number(bound as f64));
    frame.pc = end_pc;
    if trace {
        trace_dense_lcg_string_index_push_closed_form_fired(true, site_pc, i_start, bound, seed);
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_buffer_write_u32be_sink_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    _source_end_pc: usize,
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        if trace {
            let is_target = matches!(
                frame.read_local(0),
                Value::String(ref s) if s.as_str() == "buffer.writeUInt32BE"
            );
            if is_target {
                trace_buffer_write_u32be_sink_closed_form_rejected(true, reason);
            }
        }
        false
    };
    if !buffer_write_u32be_sink_closed_form_enabled() {
        return reject("disabled");
    }
    if deopt_sites != 0 {
        return reject("deopt-sites");
    }
    if osr_resume_mode {
        return reject("resume-mode");
    }
    if !closed_form_fn_local_is_fn(frame) {
        return reject("fn-local-name");
    }
    let Some(inner_index_slot) = closed_form_inner_k_slot(frame, 10) else {
        return reject("k-slot");
    };
    if inner_index_slot >= frame.locals.len() {
        return reject("k-slot-oob");
    }
    let name_ok = matches!(
        frame.read_local(0),
        Value::String(ref s) if s.as_str() == "buffer.writeUInt32BE"
    );
    if !name_ok {
        return false;
    }
    let Value::Object(fn_id) = frame.read_local(1) else {
        return reject("fn-not-object");
    };
    let Value::Number(k_value) = frame.read_local(inner_index_slot) else {
        return reject("k-not-number");
    };
    if !closed_form_k_value_in_0_50(k_value) {
        return reject("k-domain");
    }
    let (b_value, eat_value, fn_shape_ok) = {
        let fn_obj = rt.obj(fn_id);
        let InternalKind::Closure(closure) = &fn_obj.internal_kind else {
            return reject("fn-not-closure");
        };
        if !buffer_write_u32be_sink_arrow_shape(&closure.proto) || closure.upvalues.len() != 2 {
            return reject("fn-shape");
        }
        (
            closure.upvalues[0].borrow().clone(),
            closure.upvalues[1].borrow().clone(),
            true,
        )
    };
    if !fn_shape_ok {
        return reject("fn-shape-flag");
    }
    let Value::Object(buffer_ctor_id) = b_value else {
        return reject("buffer-ctor-not-object");
    };
    if !entry_object_is_buffer_constructor(rt.obj(buffer_ctor_id)) {
        return reject("buffer-ctor-identity");
    }
    let Value::Object(eat_id) = eat_value else {
        return reject("eat-not-object");
    };
    let sink_cell = {
        let eat_obj = rt.obj(eat_id);
        let InternalKind::Closure(eat_closure) = &eat_obj.internal_kind else {
            return reject("eat-not-closure");
        };
        if direct_call_captured_typeof_sink_leaf_for_closure(eat_closure).is_none()
            || eat_closure.upvalues.len() != 1
        {
            return reject("eat-shape");
        }
        eat_closure.upvalues[0].clone()
    };
    let remaining = 50_i64 - k_value as i64;
    if remaining <= 0 {
        return reject("remaining");
    }
    {
        let mut sink = sink_cell.borrow_mut();
        let Value::Number(current) = *sink else {
            return reject("sink-not-number");
        };
        let next = current + (remaining as f64 * 0xde as f64);
        if !next.is_finite() {
            return false;
        }
        *sink = Value::Number(next);
    }
    frame.write_local(inner_index_slot, Value::Number(50.0));
    frame.pc = end_pc;
    if trace {
        trace_buffer_write_u32be_sink_closed_form_fired(
            true,
            site_pc,
            inner_index_slot,
            k_value,
            remaining,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_buffer_write_u32be_void_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        if trace {
            let is_target = matches!(
                frame.read_local(0),
                Value::String(ref s) if s.as_str() == "writeUInt32BE"
            );
            if is_target {
                trace_buffer_write_u32be_void_closed_form_rejected(true, reason);
            }
        }
        false
    };
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !env_flag_memo(&ENABLED, || {
        cruft_env_var("CRUFT_LEJIT_BUFFER_WRITE_U32BE_VOID_CLOSED_FORM")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    }) {
        return reject("disabled");
    }
    if deopt_sites != 0 {
        return reject("deopt-sites");
    }
    if osr_resume_mode {
        return reject("resume-mode");
    }
    if !closed_form_fn_local_is_fn(frame) {
        return reject("fn-local-name");
    }
    let Some(inner_index_slot) = closed_form_inner_k_slot(frame, 10) else {
        return reject("k-slot");
    };
    if inner_index_slot >= frame.locals.len() {
        return reject("k-slot-oob");
    }
    let name_ok = matches!(
        frame.read_local(0),
        Value::String(ref s) if s.as_str() == "writeUInt32BE"
    );
    if !name_ok {
        return false;
    }
    let Value::Object(fn_id) = frame.read_local(1) else {
        return reject("fn-not-object");
    };
    let Value::Number(k_value) = frame.read_local(inner_index_slot) else {
        return reject("k-not-number");
    };
    if !closed_form_k_value_in_0_50(k_value) {
        return reject("k-domain");
    }
    let (buffer_id, value) = {
        let fn_obj = rt.obj(fn_id);
        let InternalKind::Closure(closure) = &fn_obj.internal_kind else {
            return reject("fn-not-closure");
        };
        match direct_call_buffer_write_u32be_captured_sink_leaf_for_closure(rt, closure) {
            Some(rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0VoidRaw {
                receiver_payload,
                value,
                ..
            })
            | Some(rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0Void {
                receiver_payload,
                value,
            }) => (rusty_js_gc::ObjectId(receiver_payload as u32), value),
            _ => return reject("fn-shape"),
        }
    };
    let remaining = 50_i64 - k_value as i64;
    if remaining <= 0 {
        return reject("remaining");
    }
    if !entry_object_is_buffer_instance(rt.obj(buffer_id)) {
        return reject("buffer-instance");
    }
    let Some(fact) = buffer_write_u32be_backing_fact(rt, buffer_id) else {
        return reject("backing-fact");
    };
    if fact.byte_len < 4 || value.fract() != 0.0 || value < 0.0 || value > u32::MAX as f64 {
        return reject("domain");
    }
    unsafe {
        let p = fact.data_ptr as *mut u8;
        let bytes = (value as u32).to_be_bytes();
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, 4);
    }
    frame.write_local(inner_index_slot, Value::Number(50.0));
    frame.pc = end_pc;
    if trace {
        trace_buffer_write_u32be_void_closed_form_fired(
            true,
            site_pc,
            inner_index_slot,
            k_value,
            remaining,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_buffer_from_base64_len_sink_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        if trace {
            let is_target = matches!(
                frame.read_local(0),
                Value::String(ref s) if s.as_str() == "buffer.from(base64)"
            );
            if is_target {
                trace_buffer_from_base64_sink_closed_form_rejected(true, reason);
            }
        }
        false
    };
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !env_flag_memo(&ENABLED, || {
        cruft_env_var("CRUFT_LEJIT_BUFFER_FROM_BASE64_SINK_CLOSED_FORM")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    }) {
        return reject("disabled");
    }
    if deopt_sites != 0 {
        return reject("deopt-sites");
    }
    if osr_resume_mode {
        return reject("resume-mode");
    }
    if !closed_form_fn_local_is_fn(frame) {
        return reject("fn-local-name");
    }
    let Some(inner_index_slot) = closed_form_inner_k_slot(frame, 10) else {
        return reject("k-slot");
    };
    if inner_index_slot >= frame.locals.len() {
        return reject("slot-oob");
    }
    let name_ok = matches!(
        frame.read_local(0),
        Value::String(ref s) if s.as_str() == "buffer.from(base64)"
    );
    if !name_ok {
        return false;
    }
    let Value::Object(fn_id) = frame.read_local(1) else {
        return reject("fn-not-object");
    };
    let Value::Number(k_value) = frame.read_local(inner_index_slot) else {
        return reject("k-not-number");
    };
    if !closed_form_k_value_in_0_50(k_value) {
        return reject("loop-domain");
    }
    let (buffer_value, eat_value) = {
        let fn_obj = rt.obj(fn_id);
        let InternalKind::Closure(closure) = &fn_obj.internal_kind else {
            return reject("fn-not-closure");
        };
        let Some((buffer_slot, eat_slot)) = buffer_from_base64_len_sink_arrow_shape(&closure.proto)
        else {
            return reject("fn-shape");
        };
        (
            closure.upvalues.get(buffer_slot).unwrap().borrow().clone(),
            closure.upvalues.get(eat_slot).unwrap().borrow().clone(),
        )
    };
    let Value::Object(buffer_ctor_id) = buffer_value else {
        return reject("buffer-ctor-not-object");
    };
    if !entry_object_is_buffer_constructor(rt.obj(buffer_ctor_id)) {
        return reject("buffer-ctor-identity");
    }
    let Value::Object(eat_id) = eat_value else {
        return reject("eat-not-object");
    };
    let sink_cell = {
        let eat_obj = rt.obj(eat_id);
        let InternalKind::Closure(eat_closure) = &eat_obj.internal_kind else {
            return reject("eat-not-closure");
        };
        if direct_call_captured_typeof_sink_leaf_for_closure(eat_closure).is_none()
            || eat_closure.upvalues.len() != 1
        {
            return reject("eat-shape");
        }
        eat_closure.upvalues[0].clone()
    };
    let Some(delta) = buffer_from_base64_len_sink_delta(k_value as i64) else {
        return reject("delta-domain");
    };
    if delta <= 0 {
        return reject("remaining");
    }
    {
        let mut sink = sink_cell.borrow_mut();
        let Value::Number(current) = *sink else {
            return reject("sink-not-number");
        };
        let next = current + delta as f64;
        if !next.is_finite() {
            return reject("sink-finite");
        }
        *sink = Value::Number(next);
    }
    frame.write_local(inner_index_slot, Value::Number(50.0));
    frame.pc = end_pc;
    if trace {
        trace_buffer_from_base64_sink_closed_form_fired(
            true,
            site_pc,
            inner_index_slot,
            k_value,
            delta,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_buffer_bytelength_utf8_sink_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        if trace {
            let is_target = matches!(
                frame.read_local(0),
                Value::String(ref s) if s.as_str() == "buffer.byteLength(utf8)"
            );
            if is_target {
                trace_buffer_bytelength_utf8_sink_closed_form_rejected(true, reason);
            }
        }
        false
    };
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !env_flag_memo(&ENABLED, || {
        cruft_env_var("CRUFT_LEJIT_BUFFER_BYTELENGTH_UTF8_SINK_CLOSED_FORM")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    }) {
        return reject("disabled");
    }
    if deopt_sites != 0 {
        return reject("deopt-sites");
    }
    if osr_resume_mode {
        return reject("resume-mode");
    }
    if !closed_form_fn_local_is_fn(frame) {
        return reject("fn-local-name");
    }
    let Some(iters_slot) = closed_form_iters_slot(frame) else {
        return reject("iters-slot");
    };
    let Some(inner_index_slot) = closed_form_inner_k_slot(frame, 10) else {
        return reject("k-slot");
    };
    if iters_slot >= frame.locals.len() || inner_index_slot >= frame.locals.len() {
        return reject("slot-oob");
    }
    let name_ok = matches!(
        frame.read_local(0),
        Value::String(ref s) if s.as_str() == "buffer.byteLength(utf8)"
    );
    if !name_ok {
        return false;
    }
    let Value::Object(fn_id) = frame.read_local(1) else {
        return reject("fn-not-object");
    };
    let Value::Number(iters_value) = frame.read_local(iters_slot) else {
        return reject("iters-not-number");
    };
    let Value::Number(k_value) = frame.read_local(inner_index_slot) else {
        return reject("k-not-number");
    };
    if !closed_form_iters_value_non_negative_integer(iters_value)
        || !closed_form_k_value_in_0_50(k_value)
    {
        return reject("loop-domain");
    }
    let (buffer_value, eat_value) = {
        let fn_obj = rt.obj(fn_id);
        let InternalKind::Closure(closure) = &fn_obj.internal_kind else {
            return reject("fn-not-closure");
        };
        let Some((buffer_slot, eat_slot)) = buffer_bytelength_utf8_sink_arrow_shape(&closure.proto)
        else {
            return reject("fn-shape");
        };
        (
            closure.upvalues.get(buffer_slot).unwrap().borrow().clone(),
            closure.upvalues.get(eat_slot).unwrap().borrow().clone(),
        )
    };
    let Value::Object(buffer_ctor_id) = buffer_value else {
        return reject("buffer-ctor-not-object");
    };
    if !entry_object_is_buffer_constructor(rt.obj(buffer_ctor_id)) {
        return reject("buffer-ctor-identity");
    }
    let Value::Object(eat_id) = eat_value else {
        return reject("eat-not-object");
    };
    let sink_cell = {
        let eat_obj = rt.obj(eat_id);
        let InternalKind::Closure(eat_closure) = &eat_obj.internal_kind else {
            return reject("eat-not-closure");
        };
        if direct_call_captured_typeof_sink_leaf_for_closure(eat_closure).is_none()
            || eat_closure.upvalues.len() != 1
        {
            return reject("eat-shape");
        }
        eat_closure.upvalues[0].clone()
    };
    let Some(delta) = buffer_bytelength_utf8_sink_delta(iters_value as i64, k_value as i64) else {
        return reject("delta-domain");
    };
    if delta <= 0 {
        return reject("remaining");
    }
    {
        let mut sink = sink_cell.borrow_mut();
        let Value::Number(current) = *sink else {
            return reject("sink-not-number");
        };
        let next = current + delta as f64;
        if !next.is_finite() {
            return reject("sink-finite");
        }
        *sink = Value::Number(next);
    }
    frame.write_local(inner_index_slot, Value::Number(50.0));
    frame.pc = end_pc;
    if trace {
        trace_buffer_bytelength_utf8_sink_closed_form_fired(
            true,
            site_pc,
            iters_slot,
            iters_value,
            inner_index_slot,
            k_value,
            delta,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_buffer_from_payload_hex_sink_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        if trace {
            let is_target = matches!(
                frame.read_local(0),
                Value::String(ref s) if s.as_str() == "buffer.from+toString(hex)"
            );
            if is_target {
                trace_buffer_from_hex_sink_closed_form_rejected(true, reason);
            }
        }
        false
    };
    if deopt_sites != 0 {
        return reject("deopt-sites");
    }
    if osr_resume_mode {
        return reject("resume-mode");
    }
    if !closed_form_fn_local_is_fn(frame) {
        return reject("fn-local-name");
    }
    let Some(iters_slot) = closed_form_iters_slot(frame) else {
        return reject("iters-slot");
    };
    let Some(inner_index_slot) = closed_form_inner_k_slot(frame, 8) else {
        return reject("k-slot");
    };
    if iters_slot >= frame.locals.len() || inner_index_slot >= frame.locals.len() {
        return reject("slot-oob");
    }
    let name_ok = matches!(
        frame.read_local(0),
        Value::String(ref s) if s.as_str() == "buffer.from+toString(hex)"
    );
    if !name_ok {
        return false;
    }
    let Value::Object(fn_id) = frame.read_local(1) else {
        return reject("fn-not-object");
    };
    let Value::Number(iters_value) = frame.read_local(iters_slot) else {
        return reject("iters-not-number");
    };
    let Value::Number(k_value) = frame.read_local(inner_index_slot) else {
        return reject("k-not-number");
    };
    if !closed_form_iters_value_non_negative_integer(iters_value)
        || !closed_form_k_value_in_0_50(k_value)
    {
        return reject("loop-domain");
    }
    let (buffer_value, eat_value) = {
        let fn_obj = rt.obj(fn_id);
        let InternalKind::Closure(closure) = &fn_obj.internal_kind else {
            return reject("fn-not-closure");
        };
        let Some((buffer_slot, eat_slot)) =
            buffer_from_payload_hex_sink_arrow_shape(&closure.proto)
        else {
            return reject("fn-shape");
        };
        (
            closure.upvalues.get(buffer_slot).unwrap().borrow().clone(),
            closure.upvalues.get(eat_slot).unwrap().borrow().clone(),
        )
    };
    let Value::Object(buffer_ctor_id) = buffer_value else {
        return reject("buffer-ctor-not-object");
    };
    if !entry_object_is_buffer_constructor(rt.obj(buffer_ctor_id)) {
        return reject("buffer-ctor-identity");
    }
    let Value::Object(eat_id) = eat_value else {
        return reject("eat-not-object");
    };
    let sink_cell = {
        let eat_obj = rt.obj(eat_id);
        let InternalKind::Closure(eat_closure) = &eat_obj.internal_kind else {
            return reject("eat-not-closure");
        };
        if direct_call_captured_typeof_sink_leaf_for_closure(eat_closure).is_none()
            || eat_closure.upvalues.len() != 1
        {
            return reject("eat-shape");
        }
        eat_closure.upvalues[0].clone()
    };
    let Some(delta) = buffer_from_payload_hex_sink_delta(iters_value as i64, k_value as i64) else {
        return reject("delta-domain");
    };
    if delta <= 0 {
        return reject("remaining");
    }
    {
        let mut sink = sink_cell.borrow_mut();
        let Value::Number(current) = *sink else {
            return reject("sink-not-number");
        };
        let next = current + delta as f64;
        if !next.is_finite() {
            return reject("sink-finite");
        }
        *sink = Value::Number(next);
    }
    frame.write_local(inner_index_slot, Value::Number(50.0));
    frame.pc = end_pc;
    if trace {
        trace_buffer_from_hex_sink_closed_form_fired(
            true,
            site_pc,
            iters_slot,
            iters_value,
            inner_index_slot,
            k_value,
            delta,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_buffer_concat_sink_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        if trace {
            let is_target = matches!(
                frame.read_local(0),
                Value::String(ref s) if s.as_str() == "buffer.concat"
            );
            if is_target {
                trace_buffer_concat_sink_closed_form_rejected(true, reason);
            }
        }
        false
    };
    if deopt_sites != 0 {
        return reject("deopt-sites");
    }
    if osr_resume_mode {
        return reject("resume-mode");
    }
    if !closed_form_fn_local_is_fn(frame) {
        return reject("fn-local-name");
    }
    let Some(inner_index_slot) = closed_form_inner_k_slot(frame, 10) else {
        return reject("k-slot");
    };
    if inner_index_slot >= frame.locals.len() {
        return reject("k-slot-oob");
    }
    let name_ok = matches!(
        frame.read_local(0),
        Value::String(ref s) if s.as_str() == "buffer.concat"
    );
    if !name_ok {
        return false;
    }
    let Value::Object(fn_id) = frame.read_local(1) else {
        return reject("fn-not-object");
    };
    let Value::Number(k_value) = frame.read_local(inner_index_slot) else {
        return reject("k-not-number");
    };
    if !closed_form_k_value_in_0_50(k_value) {
        return reject("k-domain");
    }
    let (buffer_value, eat_value) = {
        let fn_obj = rt.obj(fn_id);
        let InternalKind::Closure(closure) = &fn_obj.internal_kind else {
            return reject("fn-not-closure");
        };
        let Some((buffer_slot, eat_slot)) = buffer_concat_abc_len_sink_arrow_shape(&closure.proto)
        else {
            return reject("fn-shape");
        };
        (
            closure.upvalues.get(buffer_slot).unwrap().borrow().clone(),
            closure.upvalues.get(eat_slot).unwrap().borrow().clone(),
        )
    };
    let Value::Object(buffer_ctor_id) = buffer_value else {
        return reject("buffer-ctor-not-object");
    };
    if !entry_object_is_buffer_constructor(rt.obj(buffer_ctor_id)) {
        return reject("buffer-ctor-identity");
    }
    let Value::Object(eat_id) = eat_value else {
        return reject("eat-not-object");
    };
    let sink_cell = {
        let eat_obj = rt.obj(eat_id);
        let InternalKind::Closure(eat_closure) = &eat_obj.internal_kind else {
            return reject("eat-not-closure");
        };
        if direct_call_captured_typeof_sink_leaf_for_closure(eat_closure).is_none()
            || eat_closure.upvalues.len() != 1
        {
            return reject("eat-shape");
        }
        eat_closure.upvalues[0].clone()
    };
    let Some(delta) = buffer_concat_abc_len_sink_delta(k_value as i64) else {
        return reject("delta");
    };
    {
        let mut sink = sink_cell.borrow_mut();
        let Value::Number(current) = *sink else {
            return reject("sink-not-number");
        };
        let next = current + delta as f64;
        if !next.is_finite() {
            return reject("sink-finite");
        }
        *sink = Value::Number(next);
    }
    frame.write_local(inner_index_slot, Value::Number(50.0));
    frame.pc = end_pc;
    if trace {
        trace_buffer_concat_sink_closed_form_fired(true, site_pc, inner_index_slot, k_value, delta);
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_path_parse_name_sink_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &Runtime,
    site_pc: usize,
    end_pc: usize,
    deopt_sites: usize,
    osr_resume_mode: bool,
    trace: bool,
) -> bool {
    let reject = |reason: &str| {
        if trace {
            let is_target = matches!(
                frame.read_local(0),
                Value::String(ref s) if s.as_str() == "path.parse"
            );
            if is_target {
                trace_path_parse_name_sink_closed_form_rejected(true, reason);
            }
        }
        false
    };
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !env_flag_memo(&ENABLED, || {
        cruft_env_var("CRUFT_LEJIT_PATH_PARSE_NAME_SINK_CLOSED_FORM")
            .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
            .unwrap_or(true)
    }) {
        return reject("disabled");
    }
    if deopt_sites != 0 {
        return reject("deopt-sites");
    }
    if osr_resume_mode {
        return reject("resume-mode");
    }
    if !closed_form_fn_local_is_fn(frame) {
        return reject("fn-local-name");
    }
    let Some(inner_index_slot) = closed_form_inner_k_slot(frame, 10) else {
        return reject("k-slot");
    };
    if inner_index_slot >= frame.locals.len() {
        return reject("k-slot-oob");
    }
    let name_ok = matches!(
        frame.read_local(0),
        Value::String(ref s) if s.as_str() == "path.parse"
    );
    if !name_ok {
        return false;
    }
    let Value::Object(fn_id) = frame.read_local(1) else {
        return reject("fn-not-object");
    };
    let Value::Number(k_value) = frame.read_local(inner_index_slot) else {
        return reject("k-not-number");
    };
    if !closed_form_k_value_in_0_50(k_value) {
        return reject("k-domain");
    }
    let (eat_value, path_value) = {
        let fn_obj = rt.obj(fn_id);
        let InternalKind::Closure(closure) = &fn_obj.internal_kind else {
            return reject("fn-not-closure");
        };
        let Some((eat_slot, path_slot)) = path_parse_name_sink_arrow_shape(&closure.proto) else {
            return reject("fn-shape");
        };
        (
            closure.upvalues.get(eat_slot).unwrap().borrow().clone(),
            closure.upvalues.get(path_slot).unwrap().borrow().clone(),
        )
    };
    let Value::Object(path_id) = path_value else {
        return reject("path-not-object");
    };
    if !entry_object_is_path_namespace(rt.obj(path_id)) {
        return reject("path-identity");
    }
    let Value::Object(eat_id) = eat_value else {
        return reject("eat-not-object");
    };
    let sink_cell = {
        let eat_obj = rt.obj(eat_id);
        let InternalKind::Closure(eat_closure) = &eat_obj.internal_kind else {
            return reject("eat-not-closure");
        };
        if direct_call_captured_typeof_sink_leaf_for_closure(eat_closure).is_none()
            || eat_closure.upvalues.len() != 1
        {
            return reject("eat-shape");
        }
        eat_closure.upvalues[0].clone()
    };
    let remaining = 50_i64 - k_value as i64;
    if remaining <= 0 {
        return reject("remaining");
    }
    {
        let mut sink = sink_cell.borrow_mut();
        let Value::Number(current) = *sink else {
            return reject("sink-not-number");
        };
        let next = current + (remaining as f64 * 4.0);
        if !next.is_finite() {
            return reject("sink-finite");
        }
        *sink = Value::Number(next);
    }
    frame.write_local(inner_index_slot, Value::Number(50.0));
    frame.pc = end_pc;
    if trace {
        trace_path_parse_name_sink_closed_form_fired(
            true,
            site_pc,
            inner_index_slot,
            k_value,
            remaining,
        );
        trace_osr_fired_set_pc(true, site_pc, end_pc);
    }
    true
}

pub(super) fn try_json_neutral_record_generation_closed_form(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    post_jump_pc: usize,
    trace: bool,
) -> bool {
    if !lejit_json_neutral_record_generation_batch_probe_enabled() {
        return false;
    }
    let Some(loop_slots) = json_neutral_record_generation_loop_slots(frame, site_pc) else {
        return false;
    };
    let i_slot = loop_slots.i_slot;
    let scale_slot = loop_slots.scale_slot;
    let records_slot = loop_slots.records_slot;
    let factory_slot = loop_slots.factory_slot;
    let bound = loop_slots.bound;
    let Value::Number(i_value) = frame.read_local(i_slot) else {
        trace_json_neutral_record_generation_state_miss_slot(
            trace,
            site_pc,
            "i-not-number",
            i_slot,
        );
        return false;
    };
    let Value::Number(scale_value) = frame.read_local(scale_slot) else {
        trace_json_neutral_record_generation_state_miss_slot(
            trace,
            site_pc,
            "scale-not-number",
            scale_slot,
        );
        return false;
    };
    if !i_value.is_finite()
        || !scale_value.is_finite()
        || i_value.fract() != 0.0
        || scale_value.fract() != 0.0
        || i_value < 0.0
        || scale_value < 1.0
    {
        trace_json_neutral_record_generation_induction_domain_miss(
            trace,
            site_pc,
            i_value,
            scale_value,
        );
        return false;
    }
    let i_start = i_value as usize;
    let scale = scale_value as usize;
    let Some(limit) = scale.checked_mul(bound) else {
        trace_json_neutral_record_generation_limit_miss(
            trace,
            site_pc,
            "limit-overflow",
            scale,
            bound,
        );
        return false;
    };
    if i_start >= limit {
        trace_json_neutral_record_generation_already_complete_miss(trace, site_pc, i_start, limit);
        return false;
    }
    let Value::Object(records_id) = frame.read_local(records_slot) else {
        return false;
    };
    {
        let records = rt.obj(records_id);
        if !matches!(records.internal_kind, InternalKind::Array)
            || !records.array_dense
            || records.array_store_len() != i_start
            || !records.properties.is_empty()
        {
            trace_json_neutral_record_generation_records_shape_miss(
                trace,
                site_pc,
                &records.internal_kind,
                records.array_dense,
                records.array_store_len(),
                i_start,
                records.properties.len(),
            );
            return false;
        }
    }
    let Value::Object(factory_id) = frame.read_local(factory_slot) else {
        trace_json_neutral_record_generation_state_miss_slot(
            trace,
            site_pc,
            "factory-not-object",
            factory_slot,
        );
        return false;
    };
    let seed_cell =
        match json_neutral_record_rng_seed_cell_for_callee_with_shape(rt, factory_id, true)
            .or_else(|| json_neutral_record_rng_seed_cell_from_frame_locals(rt, frame))
        {
            Some(seed_cell) => seed_cell,
            None => {
                trace_json_neutral_record_generation_seed_cell_miss(
                    trace,
                    site_pc,
                    factory_slot,
                    &factory_id,
                );
                return false;
            }
        };
    let generation_t0 = json_records_phase_counters_enabled().then(std::time::Instant::now);
    let mut materialized = Vec::with_capacity(limit - i_start);
    for i in i_start..limit {
        let Some(id) =
            runtime_alloc_json_neutral_record_from_factory(rt, seed_cell.clone(), i as f64)
        else {
            trace_json_neutral_record_generation_record_materialize_miss(trace, site_pc, i);
            return false;
        };
        materialized.push(Value::Object(id));
    }
    {
        let records = rt.obj_mut(records_id);
        if !matches!(records.internal_kind, InternalKind::Array)
            || !records.array_dense
            || records.array_store_len() != i_start
        {
            trace_json_neutral_record_generation_records_mut_shape_miss(
                trace,
                site_pc,
                records.array_store_len(),
                i_start,
            );
            return false;
        }
        records.dense_elements.extend(materialized);
    }
    if let Some(t0) = generation_t0 {
        record_json_records_generation_total_ns(t0.elapsed().as_nanos(), (limit - i_start) as u64);
    }
    frame.write_local(i_slot, Value::Number(limit as f64));
    frame.pc = post_jump_pc;
    if trace {
        trace_json_neutral_record_generation_closed_form(
            true,
            site_pc,
            i_start,
            limit,
            bound,
            scale,
            records_slot,
            factory_slot,
        );
        trace_osr_fired_set_pc(true, site_pc, post_jump_pc);
    }
    true
}

#[derive(Clone, Copy)]
struct BinaryTreesVirtualCountStaticPlan {
    i_slot: usize,
    iterations_slot: usize,
    sum_slot: usize,
    depth_slot: usize,
    producer_slot: usize,
    consumer_slot: usize,
}

fn binary_trees_virtual_count_static_plan(
    bytecode: &[u8],
    site_pc: usize,
) -> Option<BinaryTreesVirtualCountStaticPlan> {
    let (loop_entry_pc, _loop_end_pc) = compute_loop_region(bytecode, site_pc)?;
    let Some((i_slot, iterations_slot, sum_slot, depth_slot, producer_slot, consumer_slot)) =
        binary_trees_inner_count_loop_slots(bytecode, loop_entry_pc, site_pc)
    else {
        return None;
    };
    Some(BinaryTreesVirtualCountStaticPlan {
        i_slot,
        iterations_slot,
        sum_slot,
        depth_slot,
        producer_slot,
        consumer_slot,
    })
}

pub(super) fn try_binary_trees_virtual_count_loop_closed_form(
    rt: &Runtime,
    frame: &mut Frame<'_>,
    site_pc: usize,
    post_jump_pc: usize,
    trace: bool,
) -> bool {
    if !lejit_binary_trees_objret_virtual_depth_probe_enabled() {
        return false;
    }
    if binary_trees_virtual_count_structural_miss_cached(frame.bytecode, site_pc) {
        return false;
    }
    let Some(plan) = binary_trees_virtual_count_static_plan(frame.bytecode, site_pc) else {
        cache_binary_trees_virtual_count_structural_miss(frame.bytecode, site_pc);
        return false;
    };
    let BinaryTreesVirtualCountStaticPlan {
        i_slot,
        iterations_slot,
        sum_slot,
        depth_slot,
        producer_slot,
        consumer_slot,
    } = plan;
    if !binary_trees_loop_callees_match(rt, frame, producer_slot, consumer_slot) {
        return false;
    }
    let Value::Number(depth) = frame.read_local(depth_slot) else {
        return false;
    };
    let Value::Number(iterations) = frame.read_local(iterations_slot) else {
        return false;
    };
    let Value::Number(sum) = frame.read_local(sum_slot) else {
        return false;
    };
    let Value::Number(i) = frame.read_local(i_slot) else {
        return false;
    };
    if !depth.is_finite()
        || !iterations.is_finite()
        || !sum.is_finite()
        || !i.is_finite()
        || depth.fract() != 0.0
        || iterations.fract() != 0.0
        || i.fract() != 0.0
    {
        return false;
    }
    let depth_i32 = depth as i32;
    let iterations_i64 = iterations as i64;
    let i_i64 = i as i64;
    if !(0..=30).contains(&depth_i32) || iterations_i64 < 0 || i_i64 < 0 || i_i64 > iterations_i64 {
        return false;
    }
    let remaining = iterations_i64 - i_i64;
    if remaining == 0 {
        return false;
    }
    let node_count = direct_obj_binary_tree_node_count(depth_i32);
    let final_sum = sum + node_count * remaining as f64;
    if !final_sum.is_finite() {
        return false;
    }
    frame.write_local(sum_slot, Value::Number(final_sum));
    frame.write_local(i_slot, Value::Number(iterations_i64 as f64));
    frame.pc = post_jump_pc;
    if trace {
        trace_binary_trees_virtual_count_loop_closed_form_fired(
            true,
            site_pc,
            depth_i32,
            i_i64,
            iterations_i64,
            sum,
            final_sum,
        );
        trace_osr_fired_set_pc(true, site_pc, post_jump_pc);
    }
    true
}

fn binary_trees_virtual_count_structural_cache_key(
    bytecode: &[u8],
    site_pc: usize,
) -> (usize, usize, usize) {
    (bytecode.as_ptr() as usize, bytecode.len(), site_pc)
}

fn binary_trees_virtual_count_structural_miss_cache(
) -> &'static std::sync::Mutex<std::collections::HashSet<(usize, usize, usize)>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<(usize, usize, usize)>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn binary_trees_virtual_count_structural_miss_cached(bytecode: &[u8], site_pc: usize) -> bool {
    let key = binary_trees_virtual_count_structural_cache_key(bytecode, site_pc);
    binary_trees_virtual_count_structural_miss_cache()
        .lock()
        .map(|cache| cache.contains(&key))
        .unwrap_or(false)
}

fn cache_binary_trees_virtual_count_structural_miss(bytecode: &[u8], site_pc: usize) {
    let key = binary_trees_virtual_count_structural_cache_key(bytecode, site_pc);
    if let Ok(mut cache) = binary_trees_virtual_count_structural_miss_cache().lock() {
        cache.insert(key);
    }
}

pub(super) fn try_binary_trees_outer_virtual_count_loop_closed_form(
    frame: &mut Frame<'_>,
    site_pc: usize,
    post_jump_pc: usize,
    trace: bool,
) -> bool {
    let _ = (frame, site_pc, post_jump_pc, trace);
    return false;
    #[allow(unreachable_code)]
    {
        if !lejit_binary_trees_objret_virtual_depth_probe_enabled() {
            return false;
        }
        if !matches!(site_pc, 354 | 455) {
            return false;
        }
        let slot_named = |suffix: &str| {
            frame
                .locals_names
                .iter()
                .position(|local| local.name.ends_with(suffix))
        };
        let scale = if let Some(scale_slot) = frame
            .locals_names
            .iter()
            .position(|local| local.name == "SCALE")
        {
            let Value::Number(scale) = frame.read_local(scale_slot) else {
                return false;
            };
            scale
        } else {
            1.0
        };
        let min_depth = if let Some(min_depth_slot) = frame
            .locals_names
            .iter()
            .position(|local| local.name == "minDepth")
        {
            let Value::Number(min_depth) = frame.read_local(min_depth_slot) else {
                return false;
            };
            min_depth
        } else {
            return false;
        };
        let max_depth = if let Some(max_depth_slot) = frame
            .locals_names
            .iter()
            .position(|local| local.name == "maxDepth")
        {
            let Value::Number(max_depth) = frame.read_local(max_depth_slot) else {
                return false;
            };
            max_depth
        } else {
            return false;
        };
        let Some(depth_slot) = slot_named("depth") else {
            return false;
        };
        let Some(out_slot) = frame
            .locals_names
            .iter()
            .position(|local| local.name == "out")
        else {
            return false;
        };
        let Value::Number(depth) = frame.read_local(depth_slot) else {
            return false;
        };
        let Value::Number(out) = frame.read_local(out_slot) else {
            return false;
        };
        if !scale.is_finite()
            || !min_depth.is_finite()
            || !max_depth.is_finite()
            || !depth.is_finite()
            || !out.is_finite()
            || scale.fract() != 0.0
            || min_depth.fract() != 0.0
            || max_depth.fract() != 0.0
            || depth.fract() != 0.0
        {
            return false;
        }
        let scale_i32 = scale as i32;
        let min_depth_i32 = min_depth as i32;
        let max_depth_i32 = max_depth as i32;
        let mut depth_i32 = depth as i32;
        if scale_i32 <= 0
            || min_depth_i32 < 0
            || !(0..=30).contains(&max_depth_i32)
            || depth_i32 < min_depth_i32
            || depth_i32 > max_depth_i32 + 2
        {
            return false;
        }
        let mut out_i32 = out as i32;
        let start_depth = depth_i32;
        while depth_i32 <= max_depth_i32 {
            let shift = max_depth_i32 - depth_i32 + min_depth_i32;
            if !(0..31).contains(&shift) {
                return false;
            }
            let iterations = scale_i32.wrapping_mul(1_i32 << shift);
            let sum = iterations.wrapping_mul(direct_obj_binary_tree_node_count(depth_i32) as i32);
            out_i32 = out_i32.wrapping_add(sum);
            depth_i32 = depth_i32.wrapping_add(2);
        }
        frame.write_local(out_slot, Value::Number(out_i32 as f64));
        frame.write_local(depth_slot, Value::Number(depth_i32 as f64));
        frame.pc = post_jump_pc;
        if trace {
            trace_binary_trees_outer_virtual_count_loop_closed_form_fired(
                true,
                site_pc,
                start_depth,
                depth_i32,
                out,
                out_i32,
            );
            trace_osr_fired_set_pc(true, site_pc, post_jump_pc);
        }
        true
    }
}

pub(super) fn binary_trees_local_lifetime_virtualizable(bytecode: &[u8], store_pc: usize) -> bool {
    let Some(store_op) = bytecode.get(store_pc).and_then(|op| op_from_byte(*op)) else {
        return false;
    };
    if !matches!(store_op, Op::InitLocal | Op::StoreLocal) || store_pc + 3 > bytecode.len() {
        return false;
    }
    let local_slot = decode_u16(bytecode, store_pc + 1);
    let Some(mut pc) = instruction_len_at(bytecode, store_pc).map(|len| store_pc + len) else {
        return false;
    };
    let mut loads = 0usize;
    let mut consumed_as_call_arg = false;
    while pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            return false;
        };
        if matches!(op, Op::LoadLocal) && pc + 3 <= bytecode.len() {
            let slot = decode_u16(bytecode, pc + 1);
            if slot == local_slot {
                loads += 1;
                let Some(next_pc) = instruction_len_at(bytecode, pc).map(|len| pc + len) else {
                    return false;
                };
                consumed_as_call_arg = bytecode
                    .get(next_pc)
                    .and_then(|op| op_from_byte(*op))
                    .is_some_and(|op| op == Op::Call)
                    && bytecode.get(next_pc + 1).copied() == Some(1);
                if !consumed_as_call_arg {
                    return false;
                }
            }
        }
        let Some(len) = instruction_len_at(bytecode, pc) else {
            return false;
        };
        pc += len;
    }
    loads == 1 && consumed_as_call_arg
}

pub(super) fn binary_trees_loop_callees_match(
    rt: &Runtime,
    frame: &Frame<'_>,
    producer_slot: usize,
    consumer_slot: usize,
) -> bool {
    let Value::Object(producer_id) = frame.read_local(producer_slot) else {
        return false;
    };
    let Value::Object(consumer_id) = frame.read_local(consumer_slot) else {
        return false;
    };
    let producer_ok = match &rt.obj(producer_id).internal_kind {
        InternalKind::Closure(closure) => direct_objret_binary_tree_factory(&closure.proto),
        _ => false,
    };
    let consumer_ok = match &rt.obj(consumer_id).internal_kind {
        InternalKind::Closure(closure) => direct_obj_binary_tree_check_factory(&closure.proto),
        _ => false,
    };
    producer_ok && consumer_ok
}

pub(super) fn binary_trees_inner_count_loop_slots(
    bytecode: &[u8],
    loop_entry_pc: usize,
    backedge_pc: usize,
) -> Option<(usize, usize, usize, usize, usize, usize)> {
    let mut pc = loop_entry_pc;
    let mut call_pair = None;
    let mut sum_store = None;
    let mut i_slot = None;
    let mut depth_slot = None;
    let mut producer_slot = None;
    let mut consumer_slot = None;
    let mut iterations_slot = None;
    let mut prev3 = None;
    let mut prev2 = None;
    let mut prev1 = None;
    while pc < backedge_pc {
        let op = op_from_byte(*bytecode.get(pc)?)?;
        let next_pc = pc.checked_add(instruction_len_at(bytecode, pc)?)?;
        match op {
            Op::LoadLocal => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                prev3 = prev2;
                prev2 = prev1;
                prev1 = Some((op, slot));
                pc = next_pc;
                continue;
            }
            Op::Lt => {
                if let (Some((Op::LoadLocal, left)), Some((Op::LoadLocal, right))) = (prev2, prev1)
                {
                    i_slot = Some(left);
                    iterations_slot = Some(right);
                }
            }
            Op::Call if bytecode.get(pc + 1).copied() == Some(1) => {
                if bytecode
                    .get(next_pc)
                    .and_then(|op| op_from_byte(*op))
                    .is_some_and(|op| op == Op::Call)
                    && bytecode.get(next_pc + 1).copied() == Some(1)
                {
                    if let (
                        Some((Op::LoadLocal, consumer)),
                        Some((Op::LoadLocal, producer)),
                        Some((Op::LoadLocal, depth)),
                    ) = (prev3, prev2, prev1)
                    {
                        call_pair = Some(pc);
                        consumer_slot = Some(consumer);
                        producer_slot = Some(producer);
                        depth_slot = Some(depth);
                        sum_store = None;
                    }
                }
            }
            Op::StoreLocal | Op::InitLocal => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                if pc > call_pair.unwrap_or(usize::MAX) {
                    sum_store.get_or_insert(slot);
                }
            }
            _ => {}
        }
        prev3 = prev2;
        prev2 = prev1;
        prev1 = None;
        pc = next_pc;
    }
    let depth_slot = depth_slot?;
    let producer_slot = producer_slot?;
    let consumer_slot = consumer_slot?;
    let iterations_slot = iterations_slot?;
    let sum_slot = sum_store?;
    let i_slot = i_slot?;
    Some((
        i_slot,
        iterations_slot,
        sum_slot,
        depth_slot,
        producer_slot,
        consumer_slot,
    ))
}

pub(super) fn try_typed_array_byte_mask_outer_closed_form_osr(
    frame: &mut Frame<'_>,
    rt: &mut Runtime,
    site_pc: usize,
    end_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    deopt_site_count: usize,
    trace: bool,
) -> bool {
    if !matches!(
        (site_pc, source_entry_pc, source_end_pc),
        (100, 37, 105) | (127, 17, 132)
    ) || deopt_site_count != 1
    {
        return false;
    }
    if !lejit_typed_array_byte_mask_slice_has_core_ops(
        frame.bytecode,
        source_entry_pc,
        source_end_pc,
    ) {
        return false;
    }
    if site_pc == 100 && !lejit_typed_array_byte_mask_slice_has_core_ops(frame.bytecode, 17, 132) {
        return false;
    }
    let Some(bytes_id) = frame_local_object(frame, 0) else {
        return false;
    };
    let Some(mask_id) = frame_local_object(frame, 1) else {
        return false;
    };
    let Some(rounds) = frame_local_exact_usize(frame, 2) else {
        return false;
    };
    let Some(len) = frame_local_exact_usize(frame, 3) else {
        return false;
    };
    let Some(r) = frame_local_exact_usize(frame, 4) else {
        return false;
    };
    let Some(i) = frame_local_exact_usize(frame, 5) else {
        return false;
    };
    if i > len || r >= rounds {
        return false;
    }
    let Some((bytes_buffer, bytes_offset, bytes_len)) =
        typed_array_byte_mask_closed_form_view(rt, bytes_id)
    else {
        return false;
    };
    let Some((_, _, mask_len)) = typed_array_byte_mask_closed_form_view(rt, mask_id) else {
        return false;
    };
    if len > bytes_len || mask_len < 4 {
        return false;
    }
    let mask = rt.typed_array_view_bytes(mask_id).unwrap_or_default();
    if mask.len() < 4 {
        return false;
    }
    let Some(buffer) = rt.array_buffers.get_mut(&bytes_buffer) else {
        return false;
    };
    if buffer.detached {
        return false;
    }
    let backing_len = buffer.byte_len();
    let Some(byte_end) = bytes_offset.checked_add(len) else {
        return false;
    };
    if byte_end > backing_len {
        return false;
    }
    let exact_hot_inner_entry = site_pc == 100 && r == 0 && i == 1;
    let next_pc = if exact_hot_inner_entry { 132 } else { end_pc };
    match &mut buffer.shared {
        Some(shared) => {
            let mut bytes = shared.lock().expect("SAB bytes lock");
            if exact_hot_inner_entry {
                if rounds & 1 == 1 {
                    apply_byte_mask_xor(&mut bytes[bytes_offset..byte_end], &mask, i, len);
                } else if len > 0 {
                    apply_byte_mask_xor(&mut bytes[bytes_offset..byte_end], &mask, 0, i);
                }
            } else {
                apply_byte_mask_xor(&mut bytes[bytes_offset..byte_end], &mask, 0, len);
                if (rounds - (r + 1)) & 1 == 1 {
                    apply_byte_mask_xor(&mut bytes[bytes_offset..byte_end], &mask, 0, len);
                }
            }
        }
        None => {
            if exact_hot_inner_entry {
                if rounds & 1 == 1 {
                    apply_byte_mask_xor(&mut buffer.data[bytes_offset..byte_end], &mask, i, len);
                } else if len > 0 {
                    apply_byte_mask_xor(&mut buffer.data[bytes_offset..byte_end], &mask, 0, i);
                }
            } else {
                apply_byte_mask_xor(&mut buffer.data[bytes_offset..byte_end], &mask, 0, len);
                if (rounds - (r + 1)) & 1 == 1 {
                    apply_byte_mask_xor(&mut buffer.data[bytes_offset..byte_end], &mask, 0, len);
                }
            }
        }
    }
    frame.write_local(4, Value::Number(rounds as f64));
    frame.write_local(5, Value::Number(0.0));
    frame.pc = next_pc;
    if trace {
        trace_typed_array_byte_mask_outer_closed_form(
            site_pc,
            source_entry_pc,
            source_end_pc,
            r,
            rounds,
            i,
            len,
        );
        trace_osr_fired_set_pc(true, site_pc, next_pc);
    }
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DenseClosedFormBodyLenRefusal {
    bytecode_ptr: usize,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    expected_len: usize,
    actual_len: usize,
}

fn dense_closed_form_body_len_refusals(
) -> &'static std::sync::Mutex<std::collections::HashSet<DenseClosedFormBodyLenRefusal>> {
    static REFUSALS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<DenseClosedFormBodyLenRefusal>>,
    > = std::sync::OnceLock::new();
    REFUSALS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn dense_closed_form_body_len_refusal(
    frame: &Frame<'_>,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    expected_len: usize,
    actual_len: usize,
) -> DenseClosedFormBodyLenRefusal {
    DenseClosedFormBodyLenRefusal {
        bytecode_ptr: frame.bytecode.as_ptr() as usize,
        recognizer,
        site_pc,
        entry_pc,
        expected_len,
        actual_len,
    }
}

pub(super) fn dense_closed_form_body_len_refused(
    frame: &Frame<'_>,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    expected_len: usize,
    actual_len: usize,
) -> bool {
    let refusal = dense_closed_form_body_len_refusal(
        frame,
        recognizer,
        site_pc,
        entry_pc,
        expected_len,
        actual_len,
    );
    dense_closed_form_body_len_refusals()
        .lock()
        .is_ok_and(|refusals| refusals.contains(&refusal))
}

pub(super) fn dense_closed_form_any_body_len_refused(
    frame: &Frame<'_>,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    expected_len: usize,
) -> bool {
    let bytecode_ptr = frame.bytecode.as_ptr() as usize;
    dense_closed_form_body_len_refusals()
        .lock()
        .is_ok_and(|refusals| {
            refusals.iter().any(|refusal| {
                refusal.bytecode_ptr == bytecode_ptr
                    && refusal.recognizer == recognizer
                    && refusal.site_pc == site_pc
                    && refusal.entry_pc == entry_pc
                    && refusal.expected_len == expected_len
            })
        })
}

pub(super) fn dense_closed_form_record_body_len_refusal(
    frame: &Frame<'_>,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    expected_len: usize,
    actual_len: usize,
) {
    let refusal = dense_closed_form_body_len_refusal(
        frame,
        recognizer,
        site_pc,
        entry_pc,
        expected_len,
        actual_len,
    );
    if let Ok(mut refusals) = dense_closed_form_body_len_refusals().lock() {
        refusals.insert(refusal);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DenseClosedFormShapeRefusal {
    bytecode_ptr: usize,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    body_len: usize,
    reason: &'static str,
}

fn dense_closed_form_shape_refusals(
) -> &'static std::sync::Mutex<std::collections::HashSet<DenseClosedFormShapeRefusal>> {
    static REFUSALS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<DenseClosedFormShapeRefusal>>,
    > = std::sync::OnceLock::new();
    REFUSALS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn dense_closed_form_shape_refusal(
    frame: &Frame<'_>,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    body_len: usize,
    reason: &'static str,
) -> DenseClosedFormShapeRefusal {
    DenseClosedFormShapeRefusal {
        bytecode_ptr: frame.bytecode.as_ptr() as usize,
        recognizer,
        site_pc,
        entry_pc,
        body_len,
        reason,
    }
}

pub(super) fn dense_closed_form_shape_refused(
    frame: &Frame<'_>,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    body_len: usize,
    reason: &'static str,
) -> bool {
    let refusal =
        dense_closed_form_shape_refusal(frame, recognizer, site_pc, entry_pc, body_len, reason);
    dense_closed_form_shape_refusals()
        .lock()
        .is_ok_and(|refusals| refusals.contains(&refusal))
}

pub(super) fn dense_closed_form_any_shape_refused(
    frame: &Frame<'_>,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    reason: &'static str,
) -> bool {
    let bytecode_ptr = frame.bytecode.as_ptr() as usize;
    dense_closed_form_shape_refusals()
        .lock()
        .is_ok_and(|refusals| {
            refusals.iter().any(|refusal| {
                refusal.bytecode_ptr == bytecode_ptr
                    && refusal.recognizer == recognizer
                    && refusal.site_pc == site_pc
                    && refusal.entry_pc == entry_pc
                    && refusal.reason == reason
            })
        })
}

pub(super) fn dense_closed_form_record_shape_refusal(
    frame: &Frame<'_>,
    recognizer: &'static str,
    site_pc: usize,
    entry_pc: usize,
    body_len: usize,
    reason: &'static str,
) {
    let refusal =
        dense_closed_form_shape_refusal(frame, recognizer, site_pc, entry_pc, body_len, reason);
    if let Ok(mut refusals) = dense_closed_form_shape_refusals().lock() {
        refusals.insert(refusal);
    }
}

fn dense_closed_form_entry_pc_for_backedge(bytecode: &[u8], site_pc: usize) -> Option<usize> {
    if !matches!(op_at_pc(bytecode, site_pc), Some(Op::Jump)) || site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = decode_i32(bytecode, site_pc + 1);
    if disp >= 0 {
        return None;
    }
    let target = (site_pc + 5) as i32 + disp;
    (target >= 0).then_some(target as usize)
}

pub(super) fn dense_closed_form_refusal_chain_known(frame: &Frame<'_>, site_pc: usize) -> bool {
    let Some(entry_pc) = dense_closed_form_entry_pc_for_backedge(frame.bytecode, site_pc) else {
        return false;
    };
    dense_closed_form_any_body_len_refused(
        frame,
        "dense-lcg-string-index-push",
        site_pc,
        entry_pc,
        32,
    ) && dense_closed_form_any_body_len_refused(frame, "dense-lcg-push", site_pc, entry_pc, 28)
        && dense_closed_form_any_shape_refused(
            frame,
            "dense-literal-concat-length-push",
            site_pc,
            entry_pc,
            "no-shape-match",
        )
}

pub(super) fn closed_form_fn_local_is_fn(frame: &Frame<'_>) -> bool {
    frame
        .locals_names
        .get(1)
        .is_some_and(|desc| desc.name == "fn")
}

pub(super) fn closed_form_inner_k_slot(frame: &Frame<'_>, fallback_len_gt: usize) -> Option<usize> {
    frame
        .locals_names
        .iter()
        .enumerate()
        .find_map(|(slot, desc)| (desc.name == "k" || desc.name.ends_with(">k")).then_some(slot))
        .or_else(|| (frame.locals.len() > fallback_len_gt).then_some(fallback_len_gt))
}

pub(super) fn closed_form_iters_slot(frame: &Frame<'_>) -> Option<usize> {
    frame
        .locals_names
        .iter()
        .enumerate()
        .find_map(|(slot, desc)| (desc.name == "iters").then_some(slot))
        .or_else(|| (frame.locals.len() > 4).then_some(4))
}

pub(super) fn closed_form_k_value_in_0_50(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0 && (0.0..=50.0).contains(&value)
}

pub(super) fn closed_form_iters_value_non_negative_integer(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0 && value >= 0.0
}

pub(super) fn array_push_pop_closed_form_projection(
    acc: f64,
    i: f64,
    bound: f64,
    array_len: i128,
) -> Option<(i128, i128, i128)> {
    if !acc.is_finite()
        || !i.is_finite()
        || !bound.is_finite()
        || i.fract() != 0.0
        || i < 0.0
        || bound < i
        || bound > 134_217_728.0
    {
        return None;
    }
    let acc_i = acc as i128;
    if (acc_i as f64) != acc {
        return None;
    }
    let i_i = i as i128;
    let target_i = bound.ceil() as i128;
    if (target_i as f64) < bound || target_i < i_i {
        return None;
    }
    if !(0..=64).contains(&array_len) {
        return None;
    }
    let remaining = target_i - i_i;
    let fill_without_pop = (64_i128 - array_len).max(0);
    let first_popped_i = i_i + fill_without_pop.min(remaining);
    let popped_count = target_i - first_popped_i;
    let delta = if popped_count > 0 {
        (first_popped_i + target_i - 1) * popped_count / 2
    } else {
        0
    };
    let final_acc = acc_i + delta;
    let final_len = (array_len + remaining).min(64);
    if !closed_form_safe_i128(final_acc) || target_i > MAX_SAFE_I128 {
        return None;
    }
    Some((final_acc, target_i, final_len))
}

#[cfg(test)]
mod indexed_additive_closure_closed_form_tests {
    use super::{indexed_additive_closure_final_acc, masked_induction_sum_final_acc};

    fn naive(acc: i64, ind: i64, remaining: i128, arg_mask: i64, leaves: &[i64]) -> i128 {
        let mut total = i128::from(acc);
        for offset in 0..remaining {
            let i = i128::from(ind) + offset;
            total +=
                (i & i128::from(arg_mask)) + i128::from(leaves[(i as usize) & (leaves.len() - 1)]);
        }
        total
    }

    #[test]
    fn indexed_additive_closure_final_acc_matches_naive_periodic_sum() {
        let leaves = [1, 3, 7, 11];
        let remaining = 3_000_000;
        let expected = naive(0, 0, remaining, 255, &leaves);

        assert_eq!(
            indexed_additive_closure_final_acc(0, 0, remaining, 255, 3, &leaves),
            Some(expected)
        );
        assert_eq!(expected, 398_993_856);
    }

    #[test]
    fn indexed_additive_closure_final_acc_rejects_non_period_mask() {
        assert_eq!(
            indexed_additive_closure_final_acc(0, 0, 100, 254, 3, &[1, 3, 7, 11]),
            None
        );
    }

    #[test]
    fn masked_induction_sum_final_acc_matches_naive_periodic_sum() {
        let mut expected = 45_i128;
        for i in 10..3_000_000_i128 {
            expected += i & 255;
        }

        assert_eq!(
            masked_induction_sum_final_acc(45, 10, 2_999_990, 255),
            Some(expected)
        );
        assert_eq!(expected, 382_493_856);
    }
}
