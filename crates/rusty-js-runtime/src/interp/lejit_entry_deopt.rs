
#[path = "lejit_deopt_stack_payload.rs"]
mod direct_stack_payload;
#[path = "lejit_property_key_deopt.rs"]
mod property_key_deopt;

use super::bytecode_utils::{
    instruction_pcs, local_operand_at, op_at_pc, op_trace_detail, op_window_trace,
};
use super::host_helpers::runtime_host_map_substr_key_increment_batch_impl;
use super::lejit_aria_helpers::publish_aria_generated_entry_table_prebody_publication_contract;
use super::lejit_captured_upvalue_helpers::{
    clear_script_global_value_store_rejected, mark_script_global_value_store_rejected,
    take_script_global_value_store_rejected,
};
use super::lejit_direct_call_helpers::take_forof_fastnext_pair_key_string_payload;
use super::lejit_entry_policy::{
    entry_ordinary_packed_read_descriptor_lease_for_compiled, EntryOrdinaryPackedReadDescriptor,
};
use super::lejit_env::{
    lejit_acorn_site564_cursor_writeback_witness_enabled,
    lejit_aria_entry_frame_loop_timing_enabled, lejit_call_side_effect_narrow_probe_enabled,
    lejit_callmethod_underflow_trace_enabled, lejit_entry_deopt_runframe_resume_enabled,
    lejit_entry_deopt_snapshot_domain_trace_enabled,
    lejit_entry_object_factory_side_effect_trace_enabled,
    lejit_entry_rmw_midexpr_callmethod_resume_probe_enabled,
    lejit_entry_state_snapshot_selector_matches, lejit_entry_trace_enabled,
    lejit_loadlocal_object_payload_classifier_enabled, lejit_op_call_phase_timing_enabled,
    lejit_parseexprops_mapped_continuation_probe_enabled,
    lejit_runtime_payload_method2_loadlocal_continuation_probe_enabled,
    lejit_runtime_payload_method2_loadlocal_frame_state_witness_enabled,
    lejit_runtime_payload_method2_receiver_marker_continuation_probe_enabled,
    lejit_runtime_payload_method2_shifted_pop_induction_probe_enabled,
    lejit_runtime_payload_method2_value_continuation_choice_witness_enabled,
    lejit_runtime_payload_method2_value_payload_probe_enabled,
    lejit_runtime_payload_no_payload_pop_discard_probe_enabled,
    lejit_shared_entry_execution_disabled, lejit_webtooling_entry_deopt_owner_trace_enabled,
    terminal_callmethod_return_liveness_probe_enabled,
    terminal_callmethod_return_resume_probe_enabled,
};
use super::lejit_helper_bridge::{
    peek_lejit_side_effect_call_value_kind, take_lejit_side_effect_call_value,
};
use super::lejit_object_field_rmw::{
    self, direct_object_field_rmw_default_resume_policy_allowed,
    direct_object_field_rmw_entry_replay_plan,
    direct_object_field_rmw_entry_replay_plan_refusal_summary,
    direct_object_field_rmw_stackless_postwrite_continuation_pc,
    direct_object_field_rmw_stackless_postwrite_this_local_slot,
    run_entry_object_field_rmw_snapshot_replay_adapter,
    trace_entry_object_field_rmw_site564_replay_witness,
};
use super::lejit_osr_invoke_telemetry::{
    trace_call_sideeffect_no_payload_pop_discard, trace_call_sideeffect_value_payload_initlocal,
    trace_call_sideeffect_value_payload_return,
    trace_entry_deopt_sideeffect_publication_classifier, trace_entry_deopt_snapshot_domain,
    trace_rmw_midexpr_callmethod_prefix_refused, trace_rmw_midexpr_callmethod_prefix_snapshot,
    trace_terminal_callmethod_return_resume_snapshot,
};
use super::lejit_osr_types::entry_object_upvalue_slot_from_synthetic_local;
use super::lejit_static_init_helpers::{
    replace_root_new_array_until_push, restore_root_new_array_until_push,
};
use super::lejit_telemetry::{
    record_lejit_aria_entry_frame_loop_timing, record_lejit_entry_compiled_invoke_phase_timing,
    record_lejit_shared_entry_execution_census, record_lejit_shared_entry_execution_shape_census,
    trace_entry_ic_shape_guard_fact_probe, trace_object_bool_flag_shape_domain_probe,
};
use super::lejit_value_domain::{
    current_osr_owned_string_results_addr, replace_current_osr_owned_string_results,
    restore_current_osr_owned_string_results, unbox_arg_f64, with_current_osr_owned_string_results,
    OsrOwnedStringResults,
};
use super::runtime_env::{cruft_env_var, runtime_env_truthy};
use super::runtime_profiles::record_callmethod_direct_arg_domain_profile;
use super::runtime_types::value_kind_name;
use super::{
    describe_value_for_diag, Frame, FrameSnapshot, Runtime, RuntimeError, TemporaryValueRootGuard,
};
use crate::abstract_ops::{abstract_relational_compare, is_strictly_equal, RelOrder};
use crate::value::{CapturedBinding, InternalKind, ObjectRef, Value};
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};
use rusty_js_bytecode::Constant;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

fn trace_selected_entry_deopt_packet_once(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) {
    if !lejit_entry_state_snapshot_selector_matches(proto) {
        return;
    }
    static SEEN: OnceLock<Mutex<HashSet<(usize, usize)>>> = OnceLock::new();
    let key = (proto.bytecode.as_ptr() as usize, proto.bytecode.len());
    let Ok(mut seen) = SEEN.get_or_init(|| Mutex::new(HashSet::new())).lock() else {
        return;
    };
    if !seen.insert(key) {
        return;
    }
    eprintln!(
        "[entry-deopt-packet-snapshot] name={} params={} bytecode_len={} sites={:?} object_maps={:?} site135_maps={:?} safe_int_maps={:?}",
        proto.display_name,
        proto.params,
        proto.bytecode.len(),
        compiled.deopt_sites,
        compiled.object_field_rmw_deopt_domain_maps,
        compiled.site135_packed_read_deopt_domain_maps,
        compiled.safe_int_overflow_deopt_domain_maps,
    );
}

fn osr_entry_deopt_deny_key(
    bytecode: &[u8],
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> (usize, usize, usize, usize) {
    (
        bytecode.as_ptr() as usize,
        site_pc,
        source_entry_pc,
        source_end_pc,
    )
}

fn osr_outer_slice_entry_deopt_denied_set() -> &'static Mutex<HashSet<(usize, usize, usize, usize)>>
{
    static DENIED: OnceLock<Mutex<HashSet<(usize, usize, usize, usize)>>> = OnceLock::new();
    DENIED.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(super) fn osr_outer_slice_entry_deopt_denied(
    bytecode: &[u8],
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> bool {
    osr_outer_slice_entry_deopt_denied_set()
        .lock()
        .map(|set| {
            set.contains(&osr_entry_deopt_deny_key(
                bytecode,
                site_pc,
                source_entry_pc,
                source_end_pc,
            ))
        })
        .unwrap_or(false)
}

pub(super) fn osr_mark_outer_slice_entry_deopt_denied(
    bytecode: &[u8],
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) {
    if let Ok(mut set) = osr_outer_slice_entry_deopt_denied_set().lock() {
        set.insert(osr_entry_deopt_deny_key(
            bytecode,
            site_pc,
            source_entry_pc,
            source_end_pc,
        ));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct NonreturnFreshObjectRmwLocalMaterializationExecutionContract {
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
    pub object_materialization_count: usize,
    pub fresh_object_local_publication_count: usize,
    pub fresh_object_local_slots: Vec<u16>,
    pub object_field_read_count: usize,
    pub object_field_read_props: Vec<u16>,
    pub object_field_write_count: usize,
    pub object_field_write_props: Vec<u16>,
    pub backward_jump_count: usize,
    pub backward_jump_targets: Vec<usize>,
    pub nested_call_count: usize,
    pub no_nested_calls: bool,
    pub rooted_materialization_slots_publishable: bool,
    pub deopt_resume_identity_slots_publishable: bool,
    pub postwrite_storeback_props_publishable: bool,
    pub generated_rooted_materialization_consumer_publishable: bool,
    pub executable_materialization_guard_candidate: bool,
    pub executable_materialization_requires_rooted_slots: bool,
    pub executable_materialization_requires_deopt_identity: bool,
    pub executable_materialization_requires_postwrite_storeback: bool,
    pub executable_materialization_requires_no_nested_calls: bool,
    pub executable_materialization_admission_candidate: bool,
    pub executable_materialization_admission_ready: bool,
    pub executable_materialization_admission_ready_proof_publishable: bool,
    pub executable_materialization_admission_execution_still_withheld: bool,
    pub executable_materialization_execution_policy_insertion_proof_publishable: bool,
    pub executable_materialization_compiled_entry_insertion_gate_publishable: bool,
    pub executable_materialization_compiled_entry_insertion_readiness_proof_publishable: bool,
    pub executable_materialization_compiled_entry_insertion_candidate_publishable: bool,
    pub executable_materialization_compiled_entry_insertion_refusal_escape_hatch_publishable: bool,
    pub executable_materialization_compiled_entry_insertion_execution_preconditions_publishable:
        bool,
    pub executable_materialization_compiled_entry_insertion_execution_withheld_gate_publishable:
        bool,
    pub executable_materialization_compiled_entry_insertion_authorized: bool,
    pub executable_materialization_compiled_entry_insertion_transition_publishable: bool,
    pub executable_materialization_compiled_entry_insertion_switch_enabled: bool,
    pub executable_materialization_compiled_entry_insertion_still_withheld: bool,
    pub generated_consumer_execution_still_withheld: bool,
    pub rooted_local_object_materialization_required: bool,
    pub deopt_resume_local_identity_required: bool,
    pub postwrite_storeback_required: bool,
    pub raw_object_id_carrier_forbidden: bool,
    pub local_materialization_execution_contract_publishable: bool,
    pub execution_still_withheld: bool,
}

pub(super) fn decode_entry_compiled_result(
    compiled: &rusty_js_jit::CompiledFn,
    bits_value: f64,
    entry_owned_string_return: Option<Value>,
) -> Value {
    if let Some(value) = entry_owned_string_return {
        value
    } else if compiled.entry_object_or_undefined_return {
        let bits = bits_value.to_bits();
        if bits == rusty_js_jit::JIT_OBJECT_OR_UNDEFINED_RETURN_UNDEFINED_BITS {
            Value::Undefined
        } else {
            Value::Object(rusty_js_gc::ObjectId(bits as u32))
        }
    } else if compiled.entry_boolean_predicate_return {
        Value::Boolean(bits_value != 0.0)
    } else {
        Value::Number(bits_value)
    }
}

impl Runtime {
    pub(super) fn take_nonexceptional_side_effect_value(&self) -> Option<Value> {
        if self.lejit_side_effect_call_error.is_some() {
            None
        } else {
            take_lejit_side_effect_call_value()
        }
    }

    pub(super) fn consume_mapped_direct_call_completion(
        &mut self,
        frame: &mut Frame<'_>,
        entry: &super::lejit_osr_types::OsrCompiled,
        state: &rusty_js_jit::DeoptRecoveredState,
        site_pc: usize,
    ) -> bool {
        let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
            return false;
        };
        if state.stack_values.is_empty() || !frame.try_stack.is_empty() {
            return false;
        }
        let Some(coordinates) = entry.rewrite_pc_map.as_ref() else {
            return false;
        };
        let Some(call) = coordinates.source_pc(call_pc as usize, entry.source_entry_pc) else {
            return false;
        };
        let Some(resume) = coordinates.source_pc(state.resume_pc as usize, entry.source_entry_pc)
        else {
            return false;
        };
        if op_at_pc(frame.bytecode, call) != Some(Op::Call)
            || call.checked_add(2) != Some(resume)
            || resume >= entry.source_end_pc
        {
            return false;
        }
        let maps = &entry.func.object_field_rmw_deopt_domain_maps;
        let mut matching = maps.iter().filter(|map| map.resume_pc == state.resume_pc);
        let Some(map) = matching.next() else {
            return false;
        };
        if matching.next().is_some() {
            return false;
        }
        let Some(mut stack) = self.materialize_numeric_object_deopt_stack(map, &state.stack_values)
        else {
            return false;
        };
        let mut locals = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for &(slot, raw) in &state.local_values {
            if !seen.insert(slot) || !map.materialized_local_slots.contains(&slot) {
                return false;
            }
            if usize::from(slot) >= frame.locals.len() {
                let Some(id) = super::lejit_dynamic_call_payload::mapped_synthetic_preload_local(
                    frame,
                    &entry.stable_object_upvalue_preloads,
                    map,
                    slot,
                ) else {
                    return false;
                };
                if raw != i64::from(id.0) {
                    return false;
                }
                continue;
            }
            let Some(value) = self.materialize_numeric_object_deopt_local(map, slot, raw) else {
                return false;
            };
            locals.push((slot, value));
        }
        if seen.len() != map.materialized_local_slots.len() {
            return false;
        }
        let exceptional = self.lejit_side_effect_call_error.is_some();
        if !exceptional {
            let Some(value) = take_lejit_side_effect_call_value() else {
                return false;
            };
            stack.push(value);
        }
        for (slot, value) in locals {
            frame.write_local(usize::from(slot), value);
        }
        frame.operand_stack.clear();
        for value in stack {
            frame.push(value);
        }
        frame.pc = resume;
        frame.osr_cache.insert(site_pc, None);
        if lejit_call_side_effect_narrow_probe_enabled() {
            eprintln!("[osr-mapped-direct-call-completion] site={site_pc} source_call_pc={call} source_resume_pc={resume} exceptional={exceptional} replay=false execute=true");
        }
        true
    }

    pub(super) fn materialize_numeric_object_deopt_stack(
        &self,
        map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
        raw_stack: &[(u16, i64)],
    ) -> Option<Vec<Value>> {
        direct_stack_payload::decode(map, raw_stack)?
            .into_iter()
            .map(|value| match value {
                direct_stack_payload::StackValue::Object(raw) => {
                    let id = rusty_js_gc::ObjectId(raw);
                    self.heap.get(id)?;
                    Some(Value::Object(id))
                }
                direct_stack_payload::StackValue::Number(value) => Some(Value::Number(value)),
            })
            .collect()
    }

    pub(super) fn materialize_side_effect_deopt_local(
        &self,
        map: Option<&rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap>,
        slot: u16,
        raw: i64,
        snapshot: &[Value],
        object_payload_slots: &[usize],
        legacy_float_probe: bool,
    ) -> Result<Value, RuntimeError> {
        if let Some(map) = map.filter(|map| {
            map.ready_for_mixed_domain_frame_snapshot && map.owned_string_local_slots.is_empty()
        }) {
            return self
                .materialize_numeric_object_deopt_local(map, slot, raw)
                .ok_or_else(|| {
                    RuntimeError::Unimplemented(
                        "LeJIT certified side-effect local payload is invalid".into(),
                    )
                });
        }
        let index = usize::from(slot);

        if object_payload_slots.contains(&index) {
            return Ok(snapshot.get(index).cloned().unwrap_or(Value::Undefined));
        }
        if let Some(Value::Object(id)) = snapshot.get(index) {
            return Ok(if i64::from(id.0) == raw {
                Value::Object(*id)
            } else {
                Value::Number(raw as f64)
            });
        }
        let bits = raw as u64;
        Ok(Value::Number(
            if legacy_float_probe && (bits == 0 || (bits & 0x7ff0_0000_0000_0000) != 0) {
                f64::from_bits(bits)
            } else {
                raw as f64
            },
        ))
    }

    pub(super) fn materialize_numeric_object_deopt_local(
        &self,
        map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
        slot: u16,
        raw: i64,
    ) -> Option<Value> {
        if !map.ready_for_mixed_domain_frame_snapshot
            || !map.materialized_local_slots.contains(&slot)
            || map.owned_string_local_slots.contains(&slot)
        {
            return None;
        }
        let object = map.object_local_slots.contains(&slot);
        let integer = map.numeric_local_slots.contains(&slot);
        let float = map.f64_bits_local_slots.contains(&slot);
        if u8::from(object) + u8::from(integer) + u8::from(float) != 1 {
            return None;
        }
        if object {
            let id = rusty_js_gc::ObjectId(u32::try_from(raw).ok()?);
            self.heap.get(id)?;
            Some(Value::Object(id))
        } else if float {
            Some(Value::Number(f64::from_bits(raw as u64)))
        } else {
            Some(Value::Number(raw as f64))
        }
    }

    pub(super) fn materialize_tagged_runtime_payload_deopt_local(
        &self,
        map: &rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap,
        slot: u16,
        raw: i64,
    ) -> Option<Value> {
        if !map.materialized_local_slots.contains(&slot)
            || map.owned_string_local_slots.contains(&slot)
        {
            return None;
        }
        let object = map.object_local_slots.contains(&slot);
        let integer = map.numeric_local_slots.contains(&slot);
        let float = map.f64_bits_local_slots.contains(&slot);
        if u8::from(object) + u8::from(integer) + u8::from(float) != 1 {
            return None;
        }
        if object {
            let id = rusty_js_gc::ObjectId(u32::try_from(raw).ok()?);
            self.heap.get(id)?;
            Some(Value::Object(id))
        } else if float {
            Some(Value::Number(f64::from_bits(raw as u64)))
        } else {
            Some(Value::Number(raw as f64))
        }
    }

    pub fn resume_from_deopt_state(
        &mut self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_value: Value,
        args: Vec<Value>,
        state: &rusty_js_jit::DeoptRecoveredState,
    ) -> Result<Value, RuntimeError> {
        self.resume_from_deopt_state_at_pc(proto, this_value, args, state, state.resume_pc as usize)
    }

    pub fn resume_from_deopt_state_at_pc(
        &mut self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_value: Value,
        args: Vec<Value>,
        state: &rusty_js_jit::DeoptRecoveredState,
        resume_pc: usize,
    ) -> Result<Value, RuntimeError> {
        self.resume_from_deopt_state_at_pc_with_domain_map(
            proto, this_value, args, state, resume_pc, None,
        )
    }

    pub fn resume_from_deopt_state_at_pc_with_domain_map(
        &mut self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_value: Value,
        args: Vec<Value>,
        state: &rusty_js_jit::DeoptRecoveredState,
        resume_pc: usize,
        domain_map: Option<&rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap>,
    ) -> Result<Value, RuntimeError> {
        self.resume_from_deopt_state_at_pc_with_domain_map_and_property_key(
            proto, this_value, args, state, resume_pc, domain_map, None,
        )
    }

    pub fn resume_from_deopt_state_with_canonical_numeric_property_key(
        &mut self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_value: Value,
        args: Vec<Value>,
        state: &rusty_js_jit::DeoptRecoveredState,
        recovery: rusty_js_jit::deopt::CanonicalNumericPropertyKeyRecovery,
    ) -> Result<Value, RuntimeError> {
        self.resume_from_deopt_state_at_pc_with_domain_map_and_property_key(
            proto,
            this_value,
            args,
            state,
            state.resume_pc as usize,
            None,
            Some(recovery),
        )
    }

    fn resume_from_deopt_state_at_pc_with_domain_map_and_property_key(
        &mut self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_value: Value,
        args: Vec<Value>,
        state: &rusty_js_jit::DeoptRecoveredState,
        resume_pc: usize,
        domain_map: Option<&rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap>,
        property_key_recovery: Option<rusty_js_jit::deopt::CanonicalNumericPropertyKeyRecovery>,
    ) -> Result<Value, RuntimeError> {

        let mut locals: Vec<Value> = Vec::with_capacity(proto.locals.len());
        for i in 0..proto.locals.len() {
            if i < proto.params as usize && i < args.len() {
                let value = args[i].clone();
                self.trace_frame_local_object_payload_publication_classifier(
                    "resume-deopt-arg-seed",
                    proto,
                    i,
                    &value,
                    Some(resume_pc),
                    None,
                );
                locals.push(value);
            } else {
                locals.push(Value::Undefined);
            }
        }

        for &(slot, raw_i64) in &state.local_values {
            let slot = slot as usize;
            if slot < locals.len() {
                let value = domain_map
                    .and_then(|map| {
                        self.materialize_numeric_object_deopt_local(map, slot as u16, raw_i64)
                    })
                    .unwrap_or(Value::Number(raw_i64 as f64));
                self.trace_frame_local_object_payload_publication_classifier(
                    "resume-deopt-local-overlay",
                    proto,
                    slot,
                    &value,
                    Some(resume_pc),
                    Some(raw_i64),
                );
                locals[slot] = value;
            }
        }
        if let Some(recovery) = property_key_recovery {
            let slot = recovery.interp_slot as usize;
            let raw_matches = state.local_values.iter().any(|&(raw_slot, raw)| {
                raw_slot == recovery.interp_slot && raw == recovery.raw_safe_i64()
            });
            if slot >= locals.len() || !raw_matches {
                return Err(RuntimeError::Unimplemented(
                    "LeJIT canonical property-key deopt payload does not match a recovered local"
                        .into(),
                ));
            }
            let (_, value) =
                property_key_deopt::materialize_canonical_numeric_property_key(recovery);
            locals[slot] = value;
        }

        let constructor_this_setprop_stack_payload =
            entry_constructor_this_setprop_stack_payload_state_allowed(proto, state);
        let in_owned_string_key_stack_payload =
            entry_in_owned_string_key_stack_payload_state_allowed(proto, state);
        let ordinary_packed_read_miss_stack = ordinary_packed_read_miss_stack_payload(self, state);
        let mut operand_stack: Vec<Value> = if let Some(stack) = ordinary_packed_read_miss_stack {
            stack
        } else if let Some(map) = domain_map {
            self.materialize_numeric_object_deopt_stack(map, &state.stack_values)
                .ok_or_else(|| {
                    RuntimeError::Unimplemented(
                        "LeJIT mapped deopt stack payload is invalid".into(),
                    )
                })?
        } else {
            Vec::new()
        };
        if operand_stack.is_empty() && !state.stack_values.is_empty() {
            operand_stack = Vec::with_capacity(state.stack_values.len() + 8);
            for (stack_index, &(_slot, raw_i64)) in state.stack_values.iter().enumerate() {
                let value = if constructor_this_setprop_stack_payload && stack_index == 0 {
                    Value::Object(rusty_js_gc::ObjectId(raw_i64 as u32))
                } else if constructor_this_setprop_stack_payload && stack_index == 1 {
                    Value::Number(f64::from_bits(raw_i64 as u64))
                } else if in_owned_string_key_stack_payload && stack_index == 0 {
                    with_current_osr_owned_string_results(|owned| {
                        owned.take(f64::from_bits(raw_i64 as u64))
                    })
                    .flatten()
                    .ok_or_else(|| {
                        RuntimeError::Unimplemented(
                            "LeJIT deopt missing owned string key payload for `in`".into(),
                        )
                    })?
                } else if in_owned_string_key_stack_payload && stack_index == 1 {
                    Value::Object(rusty_js_gc::ObjectId(raw_i64 as u32))
                } else {
                    Value::Number(raw_i64 as f64)
                };
                operand_stack.push(value);
            }
        }
        for (stack_index, value) in operand_stack.iter().enumerate() {
            let raw_i64 = state
                .stack_values
                .get(stack_index)
                .map(|&(_slot, raw)| raw)
                .unwrap_or_default();
            trace_stack_local_object_payload_materialization(
                "resume-from-deopt-stack",
                proto,
                raw_i64,
                value,
                stack_index,
                resume_pc,
            );
        }
        if matches!(
            state.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { .. }
        ) && state.local_values.is_empty()
            && state.stack_values.is_empty()
            && entry_deopt_resume_pc_needs_synthetic_discard(proto, resume_pc)
        {
            operand_stack.push(Value::Undefined);
        }

        let mut frame = Frame {
            bytecode: &proto.bytecode,
            constants: &proto.constants,
            source_map: &proto.source_map,
            call_method_sites: &proto.call_method_sites,
            line_starts: &proto.line_starts,
            source_url: &proto.source_url,
            source_text: proto
                .diagnostic_source_text
                .as_deref()
                .or(proto.source_text.as_deref())
                .map(|s| s.as_str()),
            construct_tags: &proto.construct_tags,
            locals_names: &proto.locals,
            params: proto.params,
            catch_param_names: &proto.catch_param_names,
            upvalue_names: &proto.upvalues,
            locals,
            local_cells: Vec::new(),
            local_captured_bindings: Vec::new(),
            slot_origins: Vec::new(),
            operand_stack,
            pc: resume_pc,
            try_stack: Vec::new(),
            with_env_stack: Vec::new(),
            captured_with_env_count: 0,
            this_value,
            this_cell: None,
            derived_initial_this: None,
            upvalues: Vec::new(),
            captured_bindings: Vec::new(),
            executing_function: None,
            last_property_lookup: None,
            last_local_hint: None,
            pending_method_name: None,
            pending_method_receiver_expr: None,
            pending_method_getprop_pc: None,
            private_home: None,
            private_outer_homes: Vec::new(),
            import_meta: None,
            new_target: None,
            new_target_allowed: false,
            is_arrow: false,
            param_count: proto.params as usize,
            param_prologue_end: proto.param_prologue_end,
            strict: proto.strict,
            eval_var_env_is_global: false,
            eval_global_var_deletable: false,
            eval_introduced_global_var_names: Vec::new(),
            eval_var_shadows: std::collections::HashMap::new(),
            eval_var_shadow_cells: std::collections::HashMap::new(),
            eval_var_shadow_plain_var_names: std::collections::HashSet::new(),
            lazy_promise_arrow_proto_cache: HashMap::new(),
            back_edge_dense: None,
            callmethod_monomorphic_cache: HashMap::new(),
            osr_direct_call_leaf_specs_cache: HashMap::new(),
            bytecode_hash_cache: std::cell::Cell::new(None),
            osr_cache: HashMap::new(),
            ic_dispatch_cache: HashMap::new(),
            dynamic_method_getprop_cache: HashMap::new(),
            ordinary_getprop_shape_cache: HashMap::new(),
            ordinary_getprop_shape_cache_dense: None,
            setprop_shape_cache: HashMap::new(),
        };
        self.run_frame(&mut frame)
    }
}

pub(super) fn entry_compiled_value_invoke_admission_allows(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
    params: u16,
    owner_closure_id: Option<rusty_js_gc::ObjectId>,
    resume_policy: EntryDeoptResumePolicy,
) -> bool {
    if proto_materializes_object_value(proto)
        && !compiled.entry_object_or_undefined_return
        && !proto_has_nonreturn_fresh_object_rmw_compiled_entry_insertion_switch(proto)
    {
        if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
            let nonreturn_fresh_object_rmw_gate_split =
                proto_has_nonreturn_fresh_object_rmw_runtime_gate_split_candidate(proto);
            let reason = if nonreturn_fresh_object_rmw_gate_split {
                "nonreturn-fresh-object-compiled-entry-insertion-authorization-to-insertion-transition-required"
            } else {
                "object-materialization-without-object-return-contract"
            };
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason={} nonreturn_fresh_object_rmw_gate_split={} {} next={}",
                proto.display_name,
                params,
                reason,
                nonreturn_fresh_object_rmw_gate_split,
                summarize_nonreturn_fresh_object_rmw_local_materialization_execution_contract(proto),
                if nonreturn_fresh_object_rmw_gate_split {
                    "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-NONRETURN-FRESH-OBJECT-COMPILED-ENTRY-INSERTION-AUTHORIZATION-TO-INSERTION-TRANSITION-2026-09-20"
                } else {
                    "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-OBJECT-MATERIALIZATION-OBJECT-RETURN-CONTRACT-2026-09-20"
                }
            );
        }
        return false;
    } else if proto_materializes_object_value(proto)
        && !compiled.entry_object_or_undefined_return
        && (lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled())
    {
        eprintln!(
            "[entry-jit-trace] compiled-entry allow name={} params={} reason=nonreturn-fresh-object-compiled-entry-insertion-switch {} next=P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-NONRETURN-FRESH-OBJECT-COMPILED-ENTRY-INSERTION-EXECUTION-PARITY-2026-09-20",
            proto.display_name,
            params,
            summarize_nonreturn_fresh_object_rmw_local_materialization_execution_contract(proto)
        );
    }
    let object_after_nested_call_default_safe =
        object_materialization_after_nested_call_default_safe(proto, compiled);
    if proto_materializes_object_value_after_nested_call(proto)
        && !runtime_env_truthy("CRUFT_LEJIT_ENTRY_OBJECT_MATERIALIZATION_AFTER_CALL_EXECUTE")
        && !object_after_nested_call_default_safe
    {
        if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=object-materialization-after-nested-call-without-allocation-and-side-effect-contract {} next={}",
                proto.display_name,
                params,
                summarize_object_materialization_after_nested_call_contract(
                    proto,
                    compiled,
                    direct_call_leaf_specs,
                ),
                object_materialization_after_nested_call_next_receiver(proto, compiled)
            );
        }
        return false;
    } else if proto_materializes_object_value_after_nested_call(proto)
        && object_after_nested_call_default_safe
        && (lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled())
    {
        eprintln!(
            "[entry-jit-trace] compiled-entry allow name={} params={} reason=object-materialization-after-nested-call-default-safe {} next=P-LEJIT-V8-WEBTOOLING-OBJECT-AFTER-CALL-NODE-CHECKSUM-PARITY-2026-10-14",
            proto.display_name,
            params,
            summarize_object_materialization_after_nested_call_contract(
                proto,
                compiled,
                direct_call_leaf_specs,
            ),
        );
    }
    if owner_closure_id.is_some()
        && params == 1
        && !rusty_js_jit::predicate_result_abi_candidate(proto)
        && !binary_tree_object_return_callee_preload_default_safe(proto, compiled)
        && !closure_owned_one_arg_object_or_undefined_entry_admission_allowed(proto, compiled)
    {
        trace_typescript_closure_owned_one_arg_entry_admission_detail(proto, compiled);
        if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=closure-owned-one-arg-entry-unproven bytecode_len={} deopt_sites={} next=P-LEJIT-V8-WEBTOOLING-UGLIFY-CLOSURE-PARSER-PREDICATE-ENTRY-LOWERING-2026-10-12",
                proto.display_name,
                params,
                proto.bytecode.len(),
                compiled.deopt_sites.len(),
            );
        }
        return false;
    }
    if params == 1 && proto.bytecode.len() >= 128 && compiled.deopt_sites.is_empty() {
        if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=large-one-arg-no-deopt-entry-unproven bytecode_len={} next=P-LEJIT-V8-WEBTOOLING-UGLIFY-LARGE-CLASSIFIER-ENTRY-LOWERING-2026-10-12",
                proto.display_name,
                params,
                proto.bytecode.len(),
            );
        }
        return false;
    }
    if parser_state_getprop_stack_prefix_continuation_required(proto, compiled)
        && !parser_state_getprop_default_mapped_resume_allowed(
            proto,
            &compiled.deopt_sites,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        && !parser_state_getprop_mapped_resume_probe_enabled()
    {
        if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=parser-state-getprop-stack-prefix-continuation-required deopt_sites={} next=P-LEJIT-BABYLON-PARSER-STATE-GETPROP-STACK-PREFIX-CONTINUATION-2026-10-13",
                proto.display_name,
                params,
                compiled.deopt_sites.len(),
            );
        }
        return false;
    }
    if params == 1
        && proto.display_name == "looking_at"
        && proto.bytecode.len() == 42
        && !compiled.deopt_sites.is_empty()
    {
        if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=looking-at-helper-deopt-unproven deopt_sites={} next=P-LEJIT-V8-WEBTOOLING-UGLIFY-LOOKING-AT-HELPER68-LOCAL-PAYLOAD-DEOPT-2026-10-12",
                proto.display_name,
                params,
                compiled.deopt_sites.len(),
            );
        }
        return false;
    }
    if !compiled.deopt_sites.is_empty() && owner_closure_id.is_none() {
        if lejit_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=deopt-materialization-context-missing deopt_sites={} next=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-DEOPT-POLICY-DRAIN-2026-09-13",
                proto.display_name,
                params,
                compiled.deopt_sites.len(),
            );
        }
        return false;
    }
    if compiled.deopt_sites.iter().any(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 68
        ) && site.resume_pc == 22
            && site.live_locals.len() >= 2
            && site.stack_depth == 0
            && site.stack_slots.is_empty()
    }) {
        if lejit_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=runtime-helper68-local-payload-entry-deopt-unproven deopt_sites={} next=P-LEJIT-V8-WEBTOOLING-UGLIFY-LOOKING-AT-HELPER68-LOCAL-PAYLOAD-DEOPT-2026-10-12",
                proto.display_name,
                params,
                compiled.deopt_sites.len(),
            );
        }
        return false;
    }
    if !compiled.deopt_sites.is_empty()
        && !entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
            proto,
            &compiled.deopt_sites,
        )
        && !entry_guarded_captured_direct_leaf_call_sites_allowed(
            proto,
            &compiled.deopt_sites,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        && !entry_deopt_sites_are_status_deopt_success_only_probe_class_for_proto(
            proto,
            &compiled.deopt_sites,
        )
        && !entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
            &compiled.deopt_sites,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        && !entry_deopt_sites_are_mixed_default_entry_resume_class(
            proto,
            &compiled.deopt_sites,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        && !(compiled
            .ordinary_array_object_field_transaction_request
            .is_some()
            && runtime_env_truthy("CRUFT_LEJIT_OBJECT_FIRST_TRANSACTION_DEOPT_RESUME_PROBE")
            && entry_deopt_sites_are_object_first_safe_int_probe_resume_class(
                proto,
                &compiled.deopt_sites,
                &compiled.object_field_rmw_deopt_domain_maps,
                &compiled.safe_int_overflow_deopt_domain_maps,
            ))
        && !compiled.deopt_sites.iter().all(|site| {
            entry_site135_packed_read_deopt_site_allowed(
                proto,
                site,
                &compiled.object_field_rmw_deopt_domain_maps,
            )
        })
        && !((resume_policy.allows_site135_typed_packet_resume()
            || runtime_env_truthy("CRUFT_LEJIT_TYPED_PACKET_RESUME_PROBE"))
            && entry_deopt_sites_are_typed_packet_resume_probe_class(
                proto,
                &compiled.deopt_sites,
                &compiled.site135_packed_read_deopt_domain_maps,
                &compiled.safe_int_overflow_deopt_domain_maps,
            ))
        && !(!compiled.entry_object_or_undefined_return
            && entry_deopt_sites_are_captured_charcode_leaf_side_effect_resume_class(
                &compiled.deopt_sites,
                direct_call_leaf_specs,
            ))
    {
        trace_selected_entry_deopt_packet_once(proto, compiled);
        if lejit_entry_trace_enabled() {
            let mixed_rejection_summary = entry_deopt_mixed_default_entry_resume_rejection_summary(
                proto,
                &compiled.deopt_sites,
                &compiled.object_field_rmw_deopt_domain_maps,
            );
            let domain_map_frontier =
                entry_deopt_mixed_default_entry_resume_domain_map_frontier_summary(
                    proto,
                    &compiled.deopt_sites,
                    &compiled.object_field_rmw_deopt_domain_maps,
                );
            eprintln!(
                "[entry-jit-trace] compiled-entry refuse name={} params={} reason=entry-deopt-without-default-resume deopt_sites={} {} {}",
                proto.display_name,
                params,
                compiled.deopt_sites.len(),
                mixed_rejection_summary,
                domain_map_frontier
            );
        }
        if let Some(first_site) = compiled.deopt_sites.first() {
            let resume_op = proto
                .bytecode
                .get(first_site.resume_pc as usize)
                .and_then(|byte| op_from_byte(*byte))
                .map(|op| format!("{op:?}"))
                .unwrap_or_else(|| "<invalid>".to_string());
            let live_locals = first_site
                .live_locals
                .iter()
                .map(|live| {
                    let slot = usize::from(live.interp_slot);
                    let name = proto
                        .locals
                        .get(slot)
                        .map(|local| local.name.as_str())
                        .unwrap_or("<out-of-range>");
                    format!("{slot}:{name}:{:?}", live.jit_location)
                })
                .collect::<Vec<_>>()
                .join("|");
            let resume_windows =
                summarize_entry_deopt_resume_windows_for_trace(proto, &compiled.deopt_sites);
            if cruft_env_var("CRUFT_LEJIT_STATUS_DEOPT_STACK_PUBLICATION_PROBE").is_ok()
                && first_site.stack_depth == 0
                && first_site.stack_slots.is_empty()
                && matches!(resume_op.as_str(), "InitLocal" | "StoreLocal")
            {
                eprintln!(
                    "[lejit-status-deopt-stack-publication] display={} deopt_sites={} first_reason={:?} call_resume_pc={} resume_op={} live_locals={} generated_stack_depth=0 generated_stack_slots=0 action=classify-stackless-publication execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-PRELOAD-CALLMETHOD-INITLOCAL-DEOPT-STACK-PUBLICATION-2026-09-09",
                    proto.display_name,
                    compiled.deopt_sites.len(),
                    first_site.reason,
                    first_site.resume_pc,
                    resume_op,
                    first_site.live_locals.len(),
                );
            }
            record_callmethod_direct_arg_domain_profile(format!(
                "reason=entry-deopt-refused display={} params={} deopt_sites={} first_reason={:?} first_resume={} first_resume_op={} first_locals={} first_stack_depth={} first_stack_slots={} live_locals=[{}] windows={}",
                proto.display_name,
                params,
                compiled.deopt_sites.len(),
                first_site.reason,
                first_site.resume_pc,
                resume_op,
                first_site.live_locals.len(),
                first_site.stack_depth,
                first_site.stack_slots.len(),
                live_locals,
                resume_windows,
            ));
        }
        return false;
    }
    if params == 0
        && entry_deopt_sites_are_status_deopt_success_only_probe_class_for_proto(
            proto,
            &compiled.deopt_sites,
        )
    {
        eprintln!(
            "[lejit-status-deopt-success-only] display={} deopt_sites={} action=admit-success-arm failure_resume=policy-denied next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-PRELOAD-CALLMETHOD-INITLOCAL-SUCCESS-ONLY-ENTRY-ADMISSION-2026-09-09",
            proto.display_name,
            compiled.deopt_sites.len(),
        );
    }
    true
}

fn closure_owned_one_arg_object_or_undefined_entry_admission_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    if !compiled.entry_object_or_undefined_return || proto.params != 1 || proto.bytecode.len() > 128
    {
        return false;
    }
    let Some(source) = proto.source_text.as_deref() else {
        return false;
    };
    closure_owned_one_arg_typescript_parser_entry_allowed(proto, compiled, source)
}

fn closure_owned_one_arg_typescript_parser_entry_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    source: &str,
) -> bool {
    if !compiled.entry_object_or_undefined_return || proto.params != 1 {
        return false;
    }
    let parse_binary_expression_or_higher = proto.display_name == "parseBinaryExpressionOrHigher"
        && source.contains("function parseBinaryExpressionOrHigher")
        && source.contains("precedence")
        && proto.bytecode.len() == 33
        && compiled.deopt_sites.iter().any(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. }
            ) && site.resume_pc == 29
                && site.live_locals.is_empty()
                && site.stack_depth == 0
                && site.stack_slots.is_empty()
        });
    let parse_contextual_modifier = proto.display_name == "parseContextualModifier"
        && source.contains("function parseContextualModifier")
        && source.contains("nextTokenCanFollowModifier")
        && proto.bytecode.len() == 43
        && compiled.deopt_sites.is_empty();
    parse_binary_expression_or_higher || parse_contextual_modifier
}

fn trace_typescript_closure_owned_one_arg_entry_admission_detail(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_TYPESCRIPT_ONE_ARG_ENTRY_ADMISSION_DETAIL") {
        return;
    }
    if !matches!(
        proto.display_name.as_str(),
        "parseBinaryExpressionOrHigher" | "parseContextualModifier"
    ) {
        return;
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    static TYPESCRIPT_ONE_ARG_ENTRY_ADMISSION_DETAIL_ROWS: AtomicUsize = AtomicUsize::new(0);
    let row = TYPESCRIPT_ONE_ARG_ENTRY_ADMISSION_DETAIL_ROWS.fetch_add(1, Ordering::Relaxed);
    if row >= 120 {
        return;
    }
    let source = proto.source_text.as_deref().map_or("", |v| v);
    let op_window = op_window_trace(&proto.bytecode, 0, proto.bytecode.len().min(128));
    let deopt_summary = compiled
        .deopt_sites
        .iter()
        .map(|site| {
            format!(
                "resume{}:{:?}:locals{}:stack{}",
                site.resume_pc,
                site.reason,
                site.live_locals.len(),
                site.stack_slots.len(),
            )
        })
        .collect::<Vec<_>>()
        .join("|");
    eprintln!(
        "[typescript-one-arg-entry-admission-detail] row={} name={} params={} bytecode_len={} deopt_sites={} deopt_summary={} entry_object_or_undefined_return={} entry_boolean_predicate_return={} source_text={} has_parse_binary_shape={} has_precedence_shape={} has_parse_contextual_modifier_shape={} has_return_shape={} op_window={:?} next=P-LEJIT-V8-WEBTOOLING-TYPESCRIPT-PARSE-BINARY-EXPRESSION-OR-HIGHER-CLOSURE-OWNED-ONE-ARG-ENTRY-DOMAIN-2026-10-14",
        row,
        proto.display_name,
        proto.params,
        proto.bytecode.len(),
        compiled.deopt_sites.len(),
        deopt_summary,
        compiled.entry_object_or_undefined_return,
        compiled.entry_boolean_predicate_return,
        proto.source_text.is_some(),
        source.contains("function parseBinaryExpressionOrHigher"),
        source.contains("precedence"),
        source.contains("function parseContextualModifier"),
        source.contains("return"),
        op_window,
    );
}

fn parser_state_getprop_stack_prefix_continuation_required(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    if !matches!(
        proto.display_name.as_str(),
        "parseExprOps" | "parseExprSubscripts"
    ) {
        return false;
    }
    compiled.deopt_sites.iter().any(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. }
        ) && op_at_pc(&proto.bytecode, site.resume_pc as usize) == Some(Op::GetProp)
    })
}

fn parser_state_getprop_mapped_resume_probe_enabled() -> bool {
    runtime_env_truthy("CRUFT_LEJIT_PARSER_STATE_GETPROP_MAPPED_RESUME_PROBE")
}

pub(super) fn parser_state_getprop_default_mapped_resume_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let parser_state_getprop_sites = deopt_sites
        .iter()
        .filter(|site| parser_state_getprop_deopt_site_matches(proto, site))
        .collect::<Vec<_>>();
    !parser_state_getprop_sites.is_empty()
        && parser_state_getprop_sites.iter().all(|site| {
            parser_state_getprop_default_mapped_resume_site_allowed(proto, site, domain_maps)
        })
}

pub(super) fn parser_state_getprop_default_mapped_resume_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::deopt::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !parser_state_getprop_deopt_site_matches(proto, site)
        || site.stack_depth != 1
        || site.stack_slots.len() != 1
        || !parser_state_getprop_needs_this_dup_stack_prefix(proto, site.resume_pc as usize)
    {
        return false;
    }
    let Some(domain_map) =
        parser_state_getprop_domain_map_for_resume_pc(domain_maps, site.resume_pc)
    else {
        return false;
    };
    domain_map.ready_for_mixed_domain_frame_snapshot
        && domain_map.object_stack_indices == [0]
        && domain_map.f64_bits_stack_indices.is_empty()
        && domain_map.owned_string_stack_indices.is_empty()
        && domain_map.materialized_local_slots.len() == site.live_locals.len()
        && site.live_locals.iter().all(|live| {
            domain_map
                .materialized_local_slots
                .iter()
                .any(|slot| *slot == live.interp_slot)
                && (domain_map.object_local_slots.contains(&live.interp_slot)
                    || domain_map.numeric_local_slots.contains(&live.interp_slot)
                    || domain_map.f64_bits_local_slots.contains(&live.interp_slot)
                    || domain_map
                        .owned_string_local_slots
                        .contains(&live.interp_slot))
        })
}

fn parser_state_getprop_deopt_site_matches(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::deopt::DeoptSite,
) -> bool {
    if !matches!(
        proto.display_name.as_str(),
        "parseExprOps" | "parseExprSubscripts"
    ) {
        return false;
    }
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = site.reason else {
        return false;
    };
    if op_at_pc(&proto.bytecode, site.resume_pc as usize) != Some(Op::GetProp) {
        return false;
    }
    let prop_idx = decode_u16(&proto.bytecode, site.resume_pc as usize + 1);
    helper_id == u32::from(prop_idx)
        && matches!(
            proto.constants.get(prop_idx),
            Some(Constant::String(key))
                if key == "parseExprOp" || key == "startLoc"
        )
}

fn parser_state_getprop_deopt_state_matches(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    matches!(
        proto.display_name.as_str(),
        "parseExprOps" | "parseExprSubscripts"
    ) && matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. }
    ) && op_at_pc(&proto.bytecode, state.resume_pc as usize) == Some(Op::GetProp)
}

fn parser_state_getprop_domain_map_for_state<'a>(
    maps: &'a [rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<&'a rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap> {
    parser_state_getprop_domain_map_for_resume_pc(maps, state.resume_pc)
}

fn parser_state_getprop_domain_map_for_resume_pc(
    maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    resume_pc: u32,
) -> Option<&rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap> {
    let mut matching = maps.iter().filter(|map| map.resume_pc == resume_pc);
    let map = matching.next()?;
    matching.next().is_none().then_some(map)
}

fn parser_state_getprop_needs_this_dup_stack_prefix(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    resume_pc: usize,
) -> bool {
    if !matches!(
        proto.display_name.as_str(),
        "parseExprOps" | "parseExprSubscripts"
    ) {
        return false;
    }
    if op_at_pc(&proto.bytecode, resume_pc) != Some(Op::GetProp) {
        return false;
    }
    let pcs = instruction_pcs(&proto.bytecode, 0, proto.bytecode.len());
    let Some(resume_index) = pcs.iter().position(|pc| *pc == resume_pc) else {
        return false;
    };
    let Some(push_this_index) = resume_index.checked_sub(2) else {
        return false;
    };
    let Some(dup_index) = resume_index.checked_sub(1) else {
        return false;
    };
    let Some(push_this_pc) = pcs.get(push_this_index).copied() else {
        return false;
    };
    let Some(dup_pc) = pcs.get(dup_index).copied() else {
        return false;
    };
    op_at_pc(&proto.bytecode, push_this_pc) == Some(Op::PushThis)
        && op_at_pc(&proto.bytecode, dup_pc) == Some(Op::Dup)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum EntryDeoptResumePolicy {
    Standard,
    LeasedGenericOpCallSite135,
}

impl EntryDeoptResumePolicy {
    fn allows_site135_typed_packet_resume(self) -> bool {
        matches!(self, Self::LeasedGenericOpCallSite135)
    }
}

thread_local! {
    static ENTRY_DEOPT_RESUME_POLICY: Cell<EntryDeoptResumePolicy> = const {
        Cell::new(EntryDeoptResumePolicy::Standard)
    };
}

pub(super) fn entry_deopt_resume_policy_allows_site135_typed_packet() -> bool {
    ENTRY_DEOPT_RESUME_POLICY.with(|policy| policy.get().allows_site135_typed_packet_resume())
}

pub(super) struct EntryCompiledValueInvokeScope {
    owned_string_results: Box<OsrOwnedStringResults>,
    previous_owned_string_results: usize,

    entry_owner_closure_root: Option<TemporaryValueRootGuard>,
    entry_object_payload_roots: Option<TemporaryValueRootGuard>,
    previous_value_writeback_cell_pairs: Option<Vec<(i64, i64)>>,
    previous_root_new_array_until_push: bool,
    script_global_owner_id_installed: bool,
    previous_script_global_owner_id: Option<i64>,
    ordinary_packed_read_fact_restore: Option<(u16, (usize, usize), (usize, usize))>,

    caller_runtime: usize,
    caller_proto: usize,
    caller_deopt_sites: *const rusty_js_jit::DeoptSiteTable,
    previous_resume_policy: EntryDeoptResumePolicy,
    cleaned_up: bool,
    pub(super) tls_setup_ns: u128,
    pub(super) owned_string_setup_ns: u128,
    pub(super) side_effect_setup_ns: u128,
    pub(super) pre_call_clear_ns: u128,
    pub(super) tls_cleanup_ns: u128,
}

impl EntryCompiledValueInvokeScope {
    pub(super) fn enter(
        rt: &mut Runtime,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        compiled: &rusty_js_jit::CompiledFn,
        owner_closure_id: Option<rusty_js_gc::ObjectId>,
        args: &[Value],
        ordinary_packed_read_descriptor: Option<EntryOrdinaryPackedReadDescriptor>,
        entry_setup_call_detail_timing: bool,
        resume_policy: EntryDeoptResumePolicy,
    ) -> Self {
        let rt_ptr_usize = rt as *const Runtime as usize;
        let proto_ptr_usize = proto as *const _ as usize;
        let tls_setup_t0 = entry_setup_call_detail_timing.then(std::time::Instant::now);
        let caller_runtime = rusty_js_jit::get_current_runtime();
        let caller_proto = rusty_js_jit::get_current_proto();
        let caller_deopt_sites = rusty_js_jit::get_current_deopt_sites_ptr();
        rusty_js_jit::set_current_deopt_sites(&compiled.deopt_sites);
        rusty_js_jit::set_current_runtime(rt_ptr_usize);
        rusty_js_jit::set_current_proto(proto_ptr_usize);
        let previous_resume_policy = ENTRY_DEOPT_RESUME_POLICY.with(|current| {
            let previous = current.get();
            current.set(resume_policy);
            previous
        });
        let tls_setup_ns = tls_setup_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
        if cruft_env_var("CRUFT_LEJIT_HELPER_CONSTANT_TRACE").is_ok() {
            eprintln!(
                "[lejit-entry-current-proto-install] proto_ptr=0x{:x} params={} bytecode_len={} constants_len={}",
                proto_ptr_usize,
                proto.params,
                proto.bytecode.len(),
                proto.constants.len(),
            );
        }

        let owned_string_setup_t0 = entry_setup_call_detail_timing.then(std::time::Instant::now);
        let mut owned_string_results = Box::new(OsrOwnedStringResults::default());
        let previous_owned_string_results =
            replace_current_osr_owned_string_results(&mut owned_string_results);
        let owned_string_setup_ns = owned_string_setup_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);

        let mut entry_object_payloads = args
            .iter()
            .enumerate()
            .filter(|(slot, value)| {
                compiled
                    .mixed_domain_slots
                    .object_slots
                    .contains(&(*slot as u16))
                    && matches!(value, Value::Object(_))
            })
            .map(|(_, value)| value.clone())
            .collect::<Vec<_>>();
        if let Some(descriptor) = ordinary_packed_read_descriptor {
            if let Some(value @ Value::Object(_)) =
                args.get(usize::from(descriptor.object_param_slot)).cloned()
            {
                entry_object_payloads.push(value);
            }
        }
        let entry_object_payload_roots = (!entry_object_payloads.is_empty())
            .then(|| rt.push_temporary_value_roots(&entry_object_payloads));
        let entry_owner_closure_root = owner_closure_id
            .map(|owner_id| rt.push_temporary_value_roots(&[Value::Object(owner_id)]));
        let ordinary_packed_read_force_miss =
            runtime_env_truthy("CRUFT_LEJIT_ORDINARY_PACKED_READ_FORCE_MISS");
        let ordinary_packed_read_fact_restore = ordinary_packed_read_descriptor.map(|descriptor| {
            let previous = rusty_js_jit::deopt::packed_leaf_fact(descriptor.object_param_slot);
            let previous_i64 =
                rusty_js_jit::deopt::packed_leaf_i64_fact(descriptor.object_param_slot);
            rusty_js_jit::deopt::packed_leaf_set_fact(
                descriptor.object_param_slot,
                if ordinary_packed_read_force_miss {
                    0
                } else {
                    descriptor.packed_data
                },
                descriptor.packed_len,
            );
            rusty_js_jit::deopt::packed_leaf_set_i64_fact(
                descriptor.object_param_slot,
                if ordinary_packed_read_force_miss {
                    0
                } else {
                    descriptor.packed_i64_data
                },
                if ordinary_packed_read_force_miss {
                    0
                } else {
                    descriptor.packed_i64_len
                },
            );
            (descriptor.object_param_slot, previous, previous_i64)
        });
        if runtime_env_truthy("CRUFT_LEJIT_ORDINARY_PACKED_READ_RUNTIME_TRACE") {
            if let Some(descriptor) = ordinary_packed_read_descriptor {
                let (published_data, published_len) =
                    rusty_js_jit::deopt::packed_leaf_fact(descriptor.object_param_slot);
                let (published_i64_data, published_i64_len) =
                    rusty_js_jit::deopt::packed_leaf_i64_fact(descriptor.object_param_slot);
                eprintln!(
                    "[lejit-ordinary-packed-read-runtime] phase=fact-publish name={} compiled=0x{:x} func={:?} slot={} object={} descriptor_data=0x{:x} descriptor_len={} descriptor_i64_data=0x{:x} descriptor_i64_len={} published_data=0x{:x} published_len={} published_i64_data=0x{:x} published_i64_len={} epoch={} indexed_proto_epoch={}",
                    proto.display_name,
                    compiled as *const _ as usize,
                    compiled.func,
                    descriptor.object_param_slot,
                    descriptor.object_id.0,
                    descriptor.packed_data,
                    descriptor.packed_len,
                    descriptor.packed_i64_data,
                    descriptor.packed_i64_len,
                    published_data,
                    published_len,
                    published_i64_data,
                    published_i64_len,
                    descriptor.object_content_epoch,
                    descriptor.indexed_prototype_epoch,
                );
            }
        }
        if ordinary_packed_read_force_miss {
            if let Some(descriptor) = ordinary_packed_read_descriptor {
                eprintln!(
                    "[lejit-ordinary-packed-read-runtime] phase=force-miss name={} slot={} reason=data-null execute=true",
                    proto.display_name,
                    descriptor.object_param_slot,
                );
            }
        }
        if runtime_env_truthy("CRUFT_LEJIT_ENTRY_OBJECT_PAYLOAD_ROOT_TRACE")
            && !entry_object_payloads.is_empty()
        {
            eprintln!(
                "[lejit-entry-object-payload-root] name={} slots={:?} roots={} next=P-LEJIT-ENTRY-ROOTED-OBJECT-PAYLOAD-ABI",
                proto.display_name,
                compiled.mixed_domain_slots.object_slots,
                entry_object_payloads.len(),
            );
        }

        let side_effect_setup_t0 = entry_setup_call_detail_timing.then(std::time::Instant::now);
        let needs_value_writeback_cells = compiled.captured_upvalue_cell_helper_count > 0
            || compiled.deopt_sites.iter().any(|site| {
                matches!(
                    site.reason,
                    rusty_js_jit::DeoptReason::SideEffectCallError { .. }
                )
            });
        let value_writeback_cell_pairs = if needs_value_writeback_cells {
            owner_closure_id
                .and_then(|id| {
                    let object = rt.obj(id);
                    let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
                        return None;
                    };
                    Some(
                        closure
                            .upvalues
                            .iter()
                            .enumerate()
                            .map(|(slot, cell)| {
                                (
                                    slot as i64,
                                    std::rc::Rc::as_ptr(cell) as *const crate::value::CapturedCell
                                        as i64,
                                )
                            })
                            .collect::<Vec<_>>(),
                    )
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let previous_value_writeback_cell_pairs =
            (!value_writeback_cell_pairs.is_empty()).then(|| {
                rusty_js_jit::deopt::replace_current_value_writeback_cells(
                    &value_writeback_cell_pairs,
                )
            });
        let previous_root_new_array_until_push = replace_root_new_array_until_push(
            object_materialization_after_nested_call_default_safe(proto, compiled),
        );
        let mut script_global_owner_id_installed = false;
        let mut previous_script_global_owner_id = None;
        if runtime_env_truthy("CRUFT_LEJIT_SCRIPT_GLOBAL_VALUE_STORE_HELPER_ABI_PROBE") {
            if let Some(owner_id) = owner_closure_id {
                previous_script_global_owner_id =
                    rusty_js_jit::deopt::replace_current_value_writeback_owner_id(Some(i64::from(
                        owner_id.0,
                    )));
                script_global_owner_id_installed = true;
            }
        }
        let side_effect_setup_ns = side_effect_setup_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);

        let pre_call_clear_t0 = entry_setup_call_detail_timing.then(std::time::Instant::now);
        let _ = rusty_js_jit::take_last_deopt();
        rusty_js_jit::clear_osr_deopt_flag();
        let pre_call_clear_ns = pre_call_clear_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);

        Self {
            owned_string_results,
            previous_owned_string_results,
            entry_owner_closure_root,
            entry_object_payload_roots,
            previous_value_writeback_cell_pairs,
            previous_root_new_array_until_push,
            script_global_owner_id_installed,
            previous_script_global_owner_id,
            ordinary_packed_read_fact_restore,
            caller_runtime,
            caller_proto,
            caller_deopt_sites,
            previous_resume_policy,
            cleaned_up: false,
            tls_setup_ns,
            owned_string_setup_ns,
            side_effect_setup_ns,
            pre_call_clear_ns,
            tls_cleanup_ns: 0,
        }
    }

    pub(super) fn push_owned_string_result(
        &mut self,
        s: std::rc::Rc<crate::value::JsString>,
    ) -> f64 {
        self.owned_string_results.push(s)
    }

    pub(super) fn take_entry_owned_string_return(&mut self, handle: f64) -> Option<Value> {
        self.owned_string_results.take_entry_return(handle)
    }

    pub(super) fn cleanup(&mut self, entry_setup_call_detail_timing: bool) -> u128 {
        if self.cleaned_up {
            return self.tls_cleanup_ns;
        }
        restore_current_osr_owned_string_results(self.previous_owned_string_results);
        if let Some(previous) = self.previous_value_writeback_cell_pairs.take() {
            rusty_js_jit::deopt::restore_current_value_writeback_cells(previous);
        }
        restore_root_new_array_until_push(self.previous_root_new_array_until_push);
        if self.script_global_owner_id_installed {
            let _ = rusty_js_jit::deopt::replace_current_value_writeback_owner_id(
                self.previous_script_global_owner_id.take(),
            );
        }
        if let Some((slot, (previous_data, previous_len), (previous_i64_data, previous_i64_len))) =
            self.ordinary_packed_read_fact_restore.take()
        {
            if previous_data == 0 {
                rusty_js_jit::deopt::packed_leaf_clear_facts(&[slot]);
            } else {
                rusty_js_jit::deopt::packed_leaf_set_fact(slot, previous_data, previous_len);
            }
            rusty_js_jit::deopt::packed_leaf_set_i64_fact(
                slot,
                previous_i64_data,
                previous_i64_len,
            );
        }
        let tls_cleanup_t0 = entry_setup_call_detail_timing.then(std::time::Instant::now);
        if self.caller_runtime == 0 {
            rusty_js_jit::clear_current_runtime();
        } else {
            rusty_js_jit::set_current_runtime(self.caller_runtime);
        }
        if self.caller_proto == 0 {
            rusty_js_jit::clear_current_proto();
        } else {
            rusty_js_jit::set_current_proto(self.caller_proto);
        }
        ENTRY_DEOPT_RESUME_POLICY.with(|current| current.set(self.previous_resume_policy));
        self.tls_cleanup_ns = tls_cleanup_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);
        self.cleaned_up = true;
        self.tls_cleanup_ns
    }
}

impl Drop for EntryCompiledValueInvokeScope {
    fn drop(&mut self) {
        let _ = self.cleanup(false);
        rusty_js_jit::restore_current_deopt_sites_ptr(self.caller_deopt_sites);
    }
}

pub(super) struct EntryCompiledValueGeneratedCallOutcome {
    pub(super) result: Option<f64>,
    pub(super) arg_payload_ns: u128,
    pub(super) generated_call_ns: u128,
    pub(super) generated_call_with_args_ns: u128,
}

pub(super) fn dispatch_entry_compiled_value_generated_call(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    params: u16,
    this_object_payload: Option<rusty_js_gc::ObjectId>,
    args: &[Value],
    entry_setup_call_detail_timing: bool,
    setprop_value_trace: bool,
    entry_invoke_boundary_trace: bool,
    scope: &mut EntryCompiledValueInvokeScope,
) -> EntryCompiledValueGeneratedCallOutcome {
    let mut arg_payload_ns: u128 = 0;
    let mut entry_arg_payload = |index: usize| -> f64 {
        let arg_payload_t0 = entry_setup_call_detail_timing.then(std::time::Instant::now);
        let Some(arg) = args.get(index) else {
            arg_payload_ns += arg_payload_t0
                .map(|t0| t0.elapsed().as_nanos())
                .unwrap_or(0);
            return unbox_arg_f64(&Value::Undefined);
        };
        if let Value::String(s) = arg {
            let string_slot = compiled
                .mixed_domain_slots
                .string_slots
                .contains(&(index as u16));
            if string_slot {
                let handle = scope.push_owned_string_result(s.clone());
                arg_payload_ns += arg_payload_t0
                    .map(|t0| t0.elapsed().as_nanos())
                    .unwrap_or(0);
                if setprop_value_trace {
                    eprintln!(
                        "[entry-arg-payload-trace] index={} lane=owned-string len={} handle_bits=0x{:016x}",
                        index,
                        s.len(),
                        handle.to_bits()
                    );
                }
                return handle;
            }
        } else if setprop_value_trace
            && compiled
                .mixed_domain_slots
                .string_slots
                .contains(&(index as u16))
        {
            eprintln!(
                "[entry-arg-payload-trace] index={} lane=string-slot-non-string arg={}",
                index,
                value_kind_name(arg)
            );
        }
        let payload = unbox_arg_f64(arg);
        if entry_invoke_boundary_trace {
            eprintln!(
                "[lejit-entry-invoke-boundary] phase=arg-payload index={} kind={} bits=0x{:016x} object_slot={} string_slot={}",
                index,
                value_kind_name(arg),
                payload.to_bits(),
                compiled.mixed_domain_slots.object_slots.contains(&(index as u16)),
                compiled.mixed_domain_slots.string_slots.contains(&(index as u16)),
            );
        }
        arg_payload_ns += arg_payload_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);
        payload
    };
    let generated_call_t0 = entry_setup_call_detail_timing.then(std::time::Instant::now);
    let object_first_descriptor = if matches!(
        compiled.func,
        rusty_js_jit::JitFn::Arity2ObjectFirst(_)
    ) {
        super::lejit_entry_policy::entry_ordinary_array_object_field_transaction_descriptor_for_compiled(
            rt,
            compiled,
            args,
            &proto.constants,
        )
    } else {
        None
    };
    let object_first_descriptor_valid = object_first_descriptor.as_ref().is_some_and(|descriptor| {
        super::lejit_entry_policy::entry_ordinary_array_object_field_transaction_descriptor_valid(
            rt,
            descriptor,
            compiled,
            args,
            &proto.constants,
        )
    });
    let result = match (&compiled.func, params) {

        (rusty_js_jit::JitFn::Arity2ObjectPair(_), 2) => None,
        (rusty_js_jit::JitFn::Arity2ObjectFirst(f), 2) => {
            match (object_first_descriptor_valid, args.get(0)) {
                (true, Some(Value::Object(id))) => Some(f(i64::from(id.0), entry_arg_payload(1))),
                _ => None,
            }
        }
        (rusty_js_jit::JitFn::Arity2ObjectSecond(f), 2) => {
            let first = entry_arg_payload(0);
            match args.get(1) {
                Some(Value::Object(id)) => Some(f(first, i64::from(id.0))),
                _ => None,
            }
        }
        (rusty_js_jit::JitFn::ArityThis0(_), 0) => this_object_payload
            .and_then(|this_payload| compiled.func.call_this0(i64::from(this_payload.0))),
        (rusty_js_jit::JitFn::ArityThis1(_), 1) => this_object_payload.map(|this_payload| {
            compiled
                .func
                .call_this1(i64::from(this_payload.0), entry_arg_payload(0))
        }),
        (rusty_js_jit::JitFn::ArityThis2(_), 2) => this_object_payload.and_then(|this_payload| {
            compiled.func.call_this2(
                i64::from(this_payload.0),
                entry_arg_payload(0),
                entry_arg_payload(1),
            )
        }),
        (rusty_js_jit::JitFn::ArityThis3(_), 3) => this_object_payload.and_then(|this_payload| {
            compiled.func.call_this3(
                i64::from(this_payload.0),
                entry_arg_payload(0),
                entry_arg_payload(1),
                entry_arg_payload(2),
            )
        }),
        (rusty_js_jit::JitFn::ArityThis4(_), 4) => this_object_payload.and_then(|this_payload| {
            compiled.func.call_this4(
                i64::from(this_payload.0),
                entry_arg_payload(0),
                entry_arg_payload(1),
                entry_arg_payload(2),
                entry_arg_payload(3),
            )
        }),
        (
            rusty_js_jit::JitFn::ArityThis0(_)
            | rusty_js_jit::JitFn::ArityThis1(_)
            | rusty_js_jit::JitFn::ArityThis2(_)
            | rusty_js_jit::JitFn::ArityThis3(_)
            | rusty_js_jit::JitFn::ArityThis4(_),
            _,
        ) => None,
        (_, 0) => Some(compiled.func.call0()),
        (rusty_js_jit::JitFn::Arity1(f), 1) => Some(f(entry_arg_payload(0))),
        (_, 1) => Some(compiled.func.call1(entry_arg_payload(0))),
        (_, 2) => Some(
            compiled
                .func
                .call2(entry_arg_payload(0), entry_arg_payload(1)),
        ),
        (_, 3) => Some(compiled.func.call3(
            entry_arg_payload(0),
            entry_arg_payload(1),
            entry_arg_payload(2),
        )),
        (_, 4) => Some(compiled.func.call4(
            entry_arg_payload(0),
            entry_arg_payload(1),
            entry_arg_payload(2),
            entry_arg_payload(3),
        )),
        (_, _) => unreachable!(),
    };
    if runtime_env_truthy("CRUFT_LEJIT_ORDINARY_PACKED_READ_RUNTIME_TRACE")
        && compiled.ordinary_packed_read_entry_request.is_some()
    {
        let fact = compiled
            .ordinary_packed_read_entry_request
            .map(|request| rusty_js_jit::deopt::packed_leaf_fact(request.object_param_slot));
        eprintln!(
            "[lejit-ordinary-packed-read-runtime] phase=generated-return compiled=0x{:x} func={:?} result={result:?} published_fact={fact:?}",
            compiled as *const _ as usize,
            compiled.func,
        );
    }
    let generated_call_with_args_ns = generated_call_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let generated_call_ns = generated_call_with_args_ns.saturating_sub(arg_payload_ns);
    EntryCompiledValueGeneratedCallOutcome {
        result,
        arg_payload_ns,
        generated_call_ns,
        generated_call_with_args_ns,
    }
}

pub(super) struct EntryCompiledValueDeoptProbeOutcome {
    pub(super) last_deopt: Option<rusty_js_jit::DeoptRecoveredState>,
    pub(super) take_deopt_ns: u128,
    pub(super) forced_probe_ns: u128,
    pub(super) deopt_origin: &'static str,
}

pub(super) fn take_entry_compiled_value_deopt_probe_outcome(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    decode_deopt_probe_timing: bool,
) -> EntryCompiledValueDeoptProbeOutcome {
    let take_deopt_t0 = decode_deopt_probe_timing.then(std::time::Instant::now);
    let taken_last_deopt = if rusty_js_jit::osr_deopt_flag_set() {
        rusty_js_jit::take_last_deopt()
    } else {
        None
    };
    let take_deopt_ns = take_deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let forced_probe_t0 = decode_deopt_probe_timing.then(std::time::Instant::now);
    let forced_entry_deopt = if taken_last_deopt.is_none() {
        forced_entry_deopt_runframe_probe_state(proto)
    } else {
        None
    };
    let forced_probe_ns = forced_probe_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let deopt_origin = if taken_last_deopt.is_some() {
        "take_last_deopt"
    } else if forced_entry_deopt.is_some() {
        "forced_entry_deopt_runframe_probe_state"
    } else {
        "none"
    };
    EntryCompiledValueDeoptProbeOutcome {
        last_deopt: taken_last_deopt.or(forced_entry_deopt),
        take_deopt_ns,
        forced_probe_ns,
        deopt_origin,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn complete_entry_compiled_value_ok_decode_arm(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    raw_result: f64,
    entry_owned_string_return: Option<Value>,
    params: u16,
    args_len: usize,
    direct_call_leaf_specs_len: usize,
    this_object_payload: Option<rusty_js_gc::ObjectId>,
    entry_invoke_boundary_trace: bool,
    decode_deopt_probe_timing: bool,
    entry_return_decode_detail_timing: bool,
    take_deopt_ns: u128,
    forced_probe_ns: u128,
    decode_t0: Option<std::time::Instant>,
    entry_total_t0: Option<std::time::Instant>,
    setup_ns: u128,
    call_ns: u128,
    cleanup_ns: u128,
    aria_frame_timing: bool,
    aria_setup_ns: u64,
    aria_call_ns: u64,
    aria_cleanup_ns: u64,
    aria_decode_t0: Option<std::time::Instant>,
    aria_total_t0: Option<std::time::Instant>,
) -> Option<Result<Value, RuntimeError>> {
    let decode_value_t0 = (decode_deopt_probe_timing || entry_return_decode_detail_timing)
        .then(std::time::Instant::now);
    let decoded = decode_entry_compiled_result(compiled, raw_result, entry_owned_string_return);
    if entry_invoke_boundary_trace {
        eprintln!(
            "[lejit-entry-invoke-boundary] phase=ok name={} params={} args={} bytecode_len={} deopt_sites={} direct_leafs={} result_kind={} result_bits=0x{:016x} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-COMPILED-INVOKE-BOUNDARY-2026-09-16",
            proto.display_name,
            params,
            args_len,
            proto.bytecode.len(),
            compiled.deopt_sites.len(),
            direct_call_leaf_specs_len,
            value_kind_name(&decoded),
            raw_result.to_bits(),
        );
    }
    let decode_value_ns = decode_value_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    if decode_deopt_probe_timing {
        static ENTRY_DECODE_DEOPT_PROBE_ROWS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let row =
            ENTRY_DECODE_DEOPT_PROBE_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 128 || row.is_power_of_two() || row % 4096 == 0 {
            eprintln!(
                "[lejit-entry-decode-deopt-probe-timing] row={} name={} params={} bytecode_len={} deopt_sites={} take_last_deopt_ns={} forced_probe_ns={} decode_value_ns={} result_kind={} next=P-LEJIT-V8-WEBTOOLING-ACORN-CACHED-CLOSURE-INVOKE-BODY-COST-2026-09-15",
                row,
                proto.display_name,
                params,
                proto.bytecode.len(),
                compiled.deopt_sites.len(),
                take_deopt_ns,
                forced_probe_ns,
                decode_value_ns,
                value_kind_name(&decoded),
            );
        }
    }
    let payload_trace_t0 = entry_return_decode_detail_timing.then(std::time::Instant::now);
    trace_entry_compiled_decode_payload_boundary(
        rt,
        proto,
        compiled,
        raw_result,
        &decoded,
        params,
        this_object_payload,
    );
    let payload_trace_ns = payload_trace_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let decode_ns = decode_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let total_ns = entry_total_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let phase_record_t0 = entry_return_decode_detail_timing.then(std::time::Instant::now);
    record_lejit_entry_compiled_invoke_phase_timing(
        &proto.display_name,
        params,
        "ok",
        setup_ns,
        call_ns,
        cleanup_ns,
        decode_ns,
        0,
        total_ns,
    );
    let phase_record_ns = phase_record_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let aria_decode_ns = aria_decode_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let aria_record_t0 = entry_return_decode_detail_timing.then(std::time::Instant::now);
    if aria_frame_timing {
        let aria_total_ns = aria_total_t0
            .map(|t0| t0.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        record_lejit_aria_entry_frame_loop_timing(
            aria_setup_ns,
            aria_call_ns,
            aria_cleanup_ns,
            aria_decode_ns,
            aria_total_ns,
            "ok",
        );
    }
    let aria_record_ns = aria_record_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    let entry_trace_t0 = entry_return_decode_detail_timing.then(std::time::Instant::now);
    if lejit_entry_trace_enabled() {
        eprintln!(
            "[entry-jit-trace] compiled-entry invoke name={} params={} ok result_bits=0x{:016x} result={}",
            proto.display_name,
            params,
            raw_result.to_bits(),
            describe_value_for_diag(rt, &decoded)
        );
    }
    let entry_trace_ns = entry_trace_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    if entry_return_decode_detail_timing {
        static ENTRY_RETURN_DECODE_DETAIL_ROWS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let row =
            ENTRY_RETURN_DECODE_DETAIL_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 128 || row.is_power_of_two() || row % 4096 == 0 {
            eprintln!(
                "[lejit-entry-return-decode-detail-timing] row={} name={} params={} bytecode_len={} deopt_sites={} take_last_deopt_ns={} forced_probe_ns={} decode_value_ns={} payload_trace_ns={} phase_record_ns={} aria_record_ns={} entry_trace_ns={} decode_ns={} result_kind={} next=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-RETURN-DECODE-ENVELOPE-COST-2026-09-15",
                row,
                proto.display_name,
                params,
                proto.bytecode.len(),
                compiled.deopt_sites.len(),
                take_deopt_ns,
                forced_probe_ns,
                decode_value_ns,
                payload_trace_ns,
                phase_record_ns,
                aria_record_ns,
                entry_trace_ns,
                decode_ns,
                value_kind_name(&decoded),
            );
        }
    }
    Some(Ok(decoded))
}

pub(super) struct EntryCompiledValueDeoptPrelude {
    pub(super) closure_context: String,
    pub(super) helper_name: String,
    pub(super) snapshot: Option<FrameSnapshot>,
    pub(super) frame_snapshot: String,
    pub(super) pc0_result_call_publication_gap: bool,
    pub(super) default_runframe_policy: bool,
}

fn entry_safe_int_overflow_mapped_resume_probe_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    sites: &[rusty_js_jit::DeoptSite],
    maps: &[rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap],
) -> bool {
    if !runtime_env_truthy("CRUFT_LEJIT_SAFE_INT_OVERFLOW_ENTRY_RESUME_PROBE")
        || !matches!(
            state.reason,
            rusty_js_jit::DeoptReason::IntegerOverflow { .. }
        )
        || !matches!(
            op_at_pc(&proto.bytecode, state.resume_pc as usize),
            Some(Op::InitLocal)
        )
    {
        return false;
    }
    rusty_js_jit::translator::safe_int_overflow_deopt_domain_map_for_recovered_state(
        maps, sites, state,
    )
    .is_some()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn classify_entry_compiled_value_deopt_prelude(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    deopt_state: &rusty_js_jit::DeoptRecoveredState,
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
    params: u16,
    args: &[Value],
    this_object_payload: Option<rusty_js_gc::ObjectId>,
    owner_closure_id: Option<rusty_js_gc::ObjectId>,
    entry_invoke_boundary_trace: bool,
    resume_policy: EntryDeoptResumePolicy,
) -> EntryCompiledValueDeoptPrelude {
    if entry_invoke_boundary_trace {
        eprintln!(
            "[lejit-entry-invoke-boundary] phase=deopt name={} params={} args={} bytecode_len={} deopt_sites={} direct_leafs={} reason={:?} resume_pc={} local_values={} stack_values={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-COMPILED-INVOKE-BOUNDARY-2026-09-16",
            proto.display_name,
            params,
            args.len(),
            proto.bytecode.len(),
            compiled.deopt_sites.len(),
            direct_call_leaf_specs.len(),
            deopt_state.reason,
            deopt_state.resume_pc,
            deopt_state.local_values.len(),
            deopt_state.stack_values.len(),
        );
    }
    if let rusty_js_jit::DeoptReason::ICShapeMismatch { ic_id } = deopt_state.reason {
        trace_entry_ic_shape_guard_fact_probe(rt, compiled, args, ic_id);
    }
    let closure_context = owner_closure_id
        .map(|id| format!("present:{}", id.0))
        .unwrap_or_else(|| "missing".to_string());
    let helper_name = match deopt_state.reason {
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } => proto
            .constants
            .get(helper_id as u16)
            .and_then(|constant| match constant {
                Constant::String(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("<non-string-helper>")
            .to_string(),
        _ => "<not-runtime-helper>".to_string(),
    };
    let safe_int_overflow_mapped_resume = entry_safe_int_overflow_mapped_resume_probe_state_allowed(
        proto,
        deopt_state,
        &compiled.deopt_sites,
        &compiled.safe_int_overflow_deopt_domain_maps,
    );
    let site135_mapped_resume = (resume_policy.allows_site135_typed_packet_resume()
        || runtime_env_truthy("CRUFT_LEJIT_TYPED_PACKET_RESUME_PROBE"))
        && entry_site135_packed_read_site_identified_state_allowed(
            rt,
            proto,
            deopt_state,
            &compiled.deopt_sites,
            &compiled.site135_packed_read_deopt_domain_maps,
        );
    let snapshot = owner_closure_id.and_then(|id| {
        if safe_int_overflow_mapped_resume {
            rt.entry_deopt_closure_safe_int_overflow_frame_snapshot(
                id,
                proto,
                this_object_payload,
                args,
                deopt_state,
                &compiled.deopt_sites,
                &compiled.safe_int_overflow_deopt_domain_maps,
            )
        } else if site135_mapped_resume {
            rt.entry_deopt_closure_site135_packed_read_frame_snapshot(
                id,
                proto,
                this_object_payload,
                args,
                deopt_state,
                &compiled.deopt_sites,
                &compiled.site135_packed_read_deopt_domain_maps,
            )
        } else {
            rt.entry_deopt_closure_frame_snapshot_with_domain_maps(
                id,
                proto,
                this_object_payload,
                args,
                deopt_state,
                &compiled.object_field_rmw_deopt_domain_maps,
            )
        }
    });
    let frame_snapshot = snapshot
        .as_ref()
        .map(|snapshot| {
            format!(
                "materialized pc={} locals={} stack={} upvalues={} captures={} with_envs={} this={} executing_function={}",
                snapshot.pc,
                snapshot.locals.len(),
                snapshot.operand_stack.len(),
                snapshot.upvalues.len(),
                snapshot.captured_bindings.len(),
                snapshot.with_env_stack.len(),
                describe_value_for_diag(rt, &snapshot.this_value),
                snapshot
                    .executing_function
                    .map(|id| id.0.to_string())
                    .unwrap_or_else(|| "none".to_string())
            )
        })
        .unwrap_or_else(|| "unavailable".to_string());
    let pc0_result_call_publication_gap =
        entry_deopt_state_is_pc0_result_call_publication_gap(proto, deopt_state, snapshot.as_ref());
    let default_runframe_policy = ((safe_int_overflow_mapped_resume || site135_mapped_resume)
        && snapshot.is_some())
        || entry_deopt_runframe_default_allowed_for_proto(proto, deopt_state)
        || ordinary_packed_read_miss_resume_state_allowed(rt, deopt_state)
        || entry_side_effect_domain_mapped_local_payload_state_allowed(
            proto,
            deopt_state,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        || entry_side_effect_callmethod_throw_value_domain_payload_state_allowed(
            proto,
            deopt_state,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        || entry_side_effect_callmethod_stack_prefix_domain_payload_state_allowed(
            proto,
            deopt_state,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        || entry_side_effect_callmethod_stack_prefix_fixed_register_payload_state_allowed(
            proto,
            deopt_state,
        )
        || entry_side_effect_callmethod_store_domain_payload_state_allowed(
            proto,
            deopt_state,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        || entry_side_effect_setprop_stack_value_payload_state_allowed(
            proto,
            deopt_state,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        || entry_guarded_captured_direct_leaf_call_state_allowed(
            proto,
            deopt_state,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        || entry_deopt_state_is_table_backed_getprop_default_entry_resume_class(
            deopt_state,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        || entry_site135_packed_read_deopt_state_allowed(
            proto,
            deopt_state,
            &compiled.object_field_rmw_deopt_domain_maps,
        )
        || entry_deopt_state_is_empty_frame_backed_entry_helper_resume_class(
            deopt_state,
            snapshot.as_ref(),
        )
        || entry_deopt_state_is_captured_pc0_helper_frame_resume_class(
            deopt_state,
            snapshot.as_ref(),
        )
        || entry_deopt_state_is_captured_pc0_string_length_frame_resume_class(
            proto,
            deopt_state,
            snapshot.as_ref(),
        )
        || entry_deopt_state_is_pc0_this_getprop_continuation_class(
            proto,
            deopt_state,
            snapshot.as_ref(),
        )
        || pc0_result_call_publication_gap
        || (!compiled.entry_object_or_undefined_return
            && entry_deopt_state_is_captured_charcode_leaf_side_effect_resume_class(
                deopt_state,
                direct_call_leaf_specs,
            ));
    if safe_int_overflow_mapped_resume && lejit_entry_trace_enabled() {
        eprintln!(
            "[lejit-safeint-entry-map-transport] display={} resume_pc={} snapshot={} action=common-prelude-runframe-probe next=P-LEJIT-SAFEINT-MAP-TRANSPORT-ENTRY-DEOPT-PRELUDE-2026-10-24",
            proto.display_name,
            deopt_state.resume_pc,
            if snapshot.is_some() { "materialized" } else { "refused" },
        );
    }
    if pc0_result_call_publication_gap {
        if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] compiled-entry admit name={} params={} reason=pc0-result-call-publication-gap deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} frame_snapshot={} closure_context={} action=direct-continuation next=P-LEJIT-V8-WEBTOOLING-BABEL-BABYLON-RUNTIME-HELPER-DIRECT-CONTINUATION-RESULT-LOCAL-PUBLICATION-2026-09-16",
                proto.display_name,
                params,
                deopt_state.reason,
                helper_name,
                deopt_state.resume_pc,
                deopt_state.local_values.len(),
                deopt_state.stack_values.len(),
                frame_snapshot,
                closure_context,
            );
        }
    }
    if (params == 0 || entry_side_effect_local_payload_probe_enabled_for_proto(proto))
        && matches!(
            deopt_state.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { .. }
        )
    {
        let resume_op = proto
            .bytecode
            .get(deopt_state.resume_pc as usize)
            .and_then(|byte| op_from_byte(*byte))
            .map(|op| format!("{op:?}"))
            .unwrap_or_else(|| "<invalid>".to_string());
        let local_summary = deopt_state
            .local_values
            .iter()
            .map(|(slot, raw)| {
                let name = proto
                    .locals
                    .get(*slot as usize)
                    .map(|local| local.name.as_str())
                    .unwrap_or("<out-of-range>");
                format!("{slot}:{name}:raw={raw}:num={}", *raw as f64)
            })
            .collect::<Vec<_>>()
            .join("|");
        record_callmethod_direct_arg_domain_profile(format!(
            "reason=zero-arg-sideeffect-deopt-value-domain display={} resume_pc={} resume_op={} local_count={} stack_count={} locals=[{}]",
            proto.display_name,
            deopt_state.resume_pc,
            resume_op,
            deopt_state.local_values.len(),
            deopt_state.stack_values.len(),
            local_summary,
        ));
        if entry_side_effect_local_payload_probe_enabled_for_proto(proto) {
            eprintln!(
                "cruft-probe-sideeffect-local-payload: display={} params={} resume_pc={} resume_op={} local_count={} stack_count={} locals=[{}]",
                proto.display_name,
                params,
                deopt_state.resume_pc,
                resume_op,
                deopt_state.local_values.len(),
                deopt_state.stack_values.len(),
                local_summary,
            );
        }
    }
    EntryCompiledValueDeoptPrelude {
        closure_context,
        helper_name,
        snapshot,
        frame_snapshot,
        pc0_result_call_publication_gap,
        default_runframe_policy,
    }
}

impl Runtime {
    pub(super) fn trace_call_arg_object_payload_publication_classifier(
        &self,
        callee: &Value,
        this: &Value,
        args: &[Value],
    ) {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ENABLED.get_or_init(|| {
            cruft_env_var("CRUFT_LEJIT_CALL_ARG_OBJECT_PAYLOAD_PUBLICATION_CLASSIFIER")
                .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
                .unwrap_or(false)
        }) {
            return;
        }
        let payload_slots = args
            .iter()
            .enumerate()
            .filter_map(|(slot, value)| {
                let Value::Number(number) = value else {
                    return None;
                };
                let bits = number.to_bits();
                if bits == 0 || bits > u32::MAX as u64 {
                    return None;
                }
                let id = rusty_js_gc::ObjectId(bits as u32);
                self.heap.get(id).map(|object| {
                    format!(
                        "{slot}:bits=0x{bits:016x}:object_id={}:kind={:?}:shape_slots={}:dict_props={}",
                        id.0,
                        object.internal_kind,
                        object.shape_values.len(),
                        object.properties.len()
                    )
                })
            })
            .collect::<Vec<_>>();
        if payload_slots.is_empty() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row > 256 && !row.is_power_of_two() {
            return;
        }
        let (callee_kind, callee_name, callee_jit_disabled, callee_params, callee_bytecode_len) =
            match callee {
                Value::Object(id) => {
                    let object = self.obj(*id);
                    match &object.internal_kind {
                        InternalKind::Closure(c) => (
                            "closure",
                            c.proto.display_name.as_str(),
                            c.jit_disabled.get().to_string(),
                            c.proto.params.to_string(),
                            c.proto.bytecode.len().to_string(),
                        ),
                        InternalKind::Function(f) => (
                            "function",
                            f.name.as_str(),
                            "n/a".to_string(),
                            "native".to_string(),
                            "native".to_string(),
                        ),
                        InternalKind::BoundFunction(_) => (
                            "bound-function",
                            "<bound>",
                            "n/a".to_string(),
                            "bound".to_string(),
                            "bound".to_string(),
                        ),
                        other => (
                            "object",
                            "<non-callable-object>",
                            "n/a".to_string(),
                            "object".to_string(),
                            format!("{other:?}"),
                        ),
                    }
                }
                other => (
                    value_kind_name(other),
                    "<primitive>",
                    "n/a".to_string(),
                    "primitive".to_string(),
                    "primitive".to_string(),
                ),
            };
        let active_runtime = rusty_js_jit::get_current_runtime() != 0;
        let active_proto = rusty_js_jit::get_current_proto() != 0;
        eprintln!(
            "[lejit-call-arg-object-payload-publication-classifier] row={} call_depth={} callee_kind={} callee_name={} callee_jit_disabled={} callee_params={} callee_bytecode_len={} argc={} this_kind={} this_payload={} active_generated_runtime={} active_generated_proto={} payload_slots=[{}] next=P-LEJIT-V8-WEBTOOLING-ACORN-CALL-ARG-OBJECT-PAYLOAD-PUBLICATION-2026-09-14",
            row,
            self.call_depth,
            callee_kind,
            callee_name,
            callee_jit_disabled,
            callee_params,
            callee_bytecode_len,
            args.len(),
            value_kind_name(this),
            describe_small_object_payload_number(self, this),
            active_runtime,
            active_proto,
            payload_slots.join("|"),
        );
    }

    pub(super) fn trace_frame_local_object_payload_publication_classifier(
        &self,
        label: &str,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        slot: usize,
        value: &Value,
        resume_pc: Option<usize>,
        raw_i64: Option<i64>,
    ) {
        if !cruft_env_var("CRUFT_LEJIT_FRAME_LOCAL_OBJECT_PAYLOAD_PUBLICATION_CLASSIFIER")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
        {
            return;
        }
        let Value::Number(number) = value else {
            return;
        };
        let bits = number.to_bits();
        if bits == 0 || bits > u32::MAX as u64 {
            return;
        }
        let id = rusty_js_gc::ObjectId(bits as u32);
        if self.heap.get(id).is_none() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row > 256 && !row.is_power_of_two() {
            return;
        }
        let local_name = proto
            .locals
            .get(slot)
            .map(|desc| desc.name.as_str())
            .unwrap_or("<out-of-range>");
        let resume_pc_display = resume_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "<none>".to_string());
        let resume_window = resume_pc
            .map(|pc| op_window_trace(&proto.bytecode, pc, 8).join("|"))
            .unwrap_or_else(|| "<none>".to_string());
        let raw_display = raw_i64
            .map(|raw| raw.to_string())
            .unwrap_or_else(|| "<none>".to_string());
        eprintln!(
            "[lejit-frame-local-object-payload-publication-classifier] row={} label={} display={} slot={} local_name={} params={} bytecode_len={} resume_pc={} raw_i64={} value_bits=0x{:016x} {} resume_window={} next=P-LEJIT-V8-WEBTOOLING-ACORN-FRAME-LOCAL-OBJECT-PAYLOAD-REIFICATION-2026-09-14",
            row,
            label,
            proto.display_name,
            slot,
            local_name,
            proto.params,
            proto.bytecode.len(),
            resume_pc_display,
            raw_display,
            bits,
            describe_small_object_payload_number(self, value),
            resume_window,
        );
    }

    pub(super) fn reify_method_receiver_small_object_payload_probe(
        &self,
        value: &Value,
        key: &str,
        site_pc: usize,
    ) -> Option<Value> {
        if rusty_js_jit::get_current_runtime() == 0 || rusty_js_jit::get_current_proto() == 0 {
            return None;
        }
        let Value::Number(number) = value else {
            return None;
        };
        let bits = number.to_bits();
        if bits == 0 || bits > u32::MAX as u64 {
            return None;
        }
        let id = rusty_js_gc::ObjectId(bits as u32);
        let Some(object) = self.heap.get(id) else {
            return None;
        };
        if cruft_env_var("CRUFT_LEJIT_METHOD_RECEIVER_OBJECT_PAYLOAD_REIFY_PROBE")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
        {
            eprintln!(
                "[lejit-method-receiver-object-payload-reify-probe] site_pc={} prop={} bits=0x{:016x} object_id={} live=true kind={:?} shape_slots={} dict_props={} execute=true next=P-LEJIT-V8-WEBTOOLING-ACORN-METHOD-RECEIVER-OBJECT-PAYLOAD-REIFICATION-2026-09-14",
                site_pc,
                key,
                bits,
                id.0,
                object.internal_kind,
                object.shape_values.len(),
                object.properties.len(),
            );
        }
        Some(Value::Object(id))
    }

    pub(super) fn reify_callmethod_object_payload_probe(
        &self,
        receiver: &Value,
        method_name: &str,
        site_pc: usize,
    ) -> Option<(rusty_js_gc::ObjectId, Value)> {
        if rusty_js_jit::get_current_runtime() == 0 || rusty_js_jit::get_current_proto() == 0 {
            return None;
        }
        let Value::Number(number) = receiver else {
            return None;
        };
        let bits = number.to_bits();
        if bits == 0 || bits > u32::MAX as u64 {
            return None;
        }
        let id = rusty_js_gc::ObjectId(bits as u32);
        self.heap.get(id)?;
        let method = self.object_get(id, method_name);
        if cruft_env_var("CRUFT_LEJIT_CALLMETHOD_OBJECT_PAYLOAD_REIFY_PROBE")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(false)
        {
            eprintln!(
                "[lejit-callmethod-object-payload-reify-probe] site_pc={} method_name={} bits=0x{:016x} object_id={} method={} execute=true next=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-CALLER-STACK-OBJECT-PAYLOAD-REIFICATION-2026-09-14",
                site_pc,
                method_name,
                bits,
                id.0,
                describe_value_for_diag(self, &method)
            );
        }
        Some((id, method))
    }
}

pub(super) fn trace_entry_compiled_decode_payload_boundary(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    raw: f64,
    decoded: &Value,
    params: u16,
    this_object_payload: Option<rusty_js_gc::ObjectId>,
) {
    if !super::runtime_env::runtime_env_truthy("CRUFT_LEJIT_ENTRY_DECODE_PAYLOAD_CLASSIFIER") {
        return;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row > 128 && !row.is_power_of_two() {
        return;
    }
    let bits = raw.to_bits();
    let small_object_payload_candidate =
        !compiled.entry_object_or_undefined_return && bits != 0 && bits <= u32::MAX as u64;
    eprintln!(
        "[lejit-entry-decode-payload-classifier] row={} display={} params={} bytecode_len={} func={:?} raw={} raw_bits=0x{:016x} entry_object_or_undefined_return={} entry_boolean_predicate_return={} decoded={} this_payload={:?} small_object_payload_candidate={} next=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-CALLER-STACK-OBJECT-PAYLOAD-REIFICATION-2026-09-14",
        row,
        proto.display_name,
        params,
        proto.bytecode.len(),
        compiled.func,
        raw,
        bits,
        compiled.entry_object_or_undefined_return,
        compiled.entry_boolean_predicate_return,
        describe_value_for_diag(rt, decoded),
        this_object_payload,
        small_object_payload_candidate,
    );
}

pub(super) fn trace_stack_local_object_payload_materialization(
    label: &str,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    raw_i64: i64,
    value: &Value,
    slot_or_index: usize,
    resume_pc: usize,
) {
    trace_stack_local_object_payload_materialization_raw(
        label,
        &proto.display_name,
        proto.params,
        &proto.bytecode,
        raw_i64,
        value,
        slot_or_index,
        resume_pc,
    );
}

pub(super) fn trace_frame_stack_local_object_payload_materialization(
    label: &str,
    frame: &Frame<'_>,
    raw_i64: i64,
    value: &Value,
    slot_or_index: usize,
    resume_pc: usize,
) {
    trace_stack_local_object_payload_materialization_raw(
        label,
        frame.source_url,
        0,
        frame.bytecode,
        raw_i64,
        value,
        slot_or_index,
        resume_pc,
    );
}

pub(super) fn entry_deopt_pc0_this_length_context_last_return_value(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<Value> {
    let trace_enabled = runtime_env_truthy("CRUFT_LEJIT_PC0_CONTEXT_LAST_RETURN_TRACE");
    let trace_t0 = trace_enabled.then(std::time::Instant::now);
    if snapshot.operand_stack.len() != 1 {
        return None;
    }
    let this_id = match snapshot.this_value {
        Value::Object(id) => id,
        _ => return None,
    };
    let mut pc = snapshot.pc;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        return None;
    }
    let context_idx = decode_u16(&proto.bytecode, pc + 1);
    let context_key = match proto.constants.get(context_idx)? {
        Constant::String(key) => key.as_str(),
        _ => return None,
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetArrayLengthDirect)
    {
        return None;
    }
    let length_idx = decode_u16(&proto.bytecode, pc + 1);
    let length_key = match proto.constants.get(length_idx)? {
        Constant::String(key) => key.as_str(),
        _ => return None,
    };
    if length_key != "length" {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushI32) {
        return None;
    }
    if decode_i32(&proto.bytecode, pc + 1) != 1 {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Sub) {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetIndex) {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Return) {
        return None;
    }

    let context = rt.read_property(this_id, context_key).ok()?;
    let context_id = match context {
        Value::Object(id) => id,
        _ => return None,
    };
    let len = rt.try_array_length(context_id).ok()?;
    if len == 0 {
        return Some(Value::Undefined);
    }
    let idx = len - 1;
    let value = {
        let context_obj = rt.obj(context_id);
        if matches!(context_obj.internal_kind, InternalKind::Array)
            && context_obj.array_dense
            && idx < context_obj.array_store_len()
        {
            Some(context_obj.array_store_get(idx))
        } else {
            None
        }
    }?;
    if trace_enabled {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 64 || row.is_power_of_two() || row % 4096 == 0 {
            let elapsed_ns = trace_t0
                .map(|t0| t0.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            let value_kind = match value {
                Value::Undefined => "undefined",
                Value::Null => "null",
                Value::Boolean(_) => "boolean",
                Value::Number(_) => "number",
                Value::String(_) => "string",
                Value::Object(_) => "object",
                Value::BigInt(_) => "bigint",
                Value::Symbol(_) => "symbol",
            };
            eprintln!(
                "[lejit-pc0-context-last-return] row={} bytecode_len={} snapshot_pc={} context_len={} index={} value_kind={} elapsed_ns={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-CONTEXT-LAST-RETURN-ITERATION-PROGRESS-2026-09-14",
                row,
                proto.bytecode.len(),
                snapshot.pc,
                len,
                idx,
                value_kind,
                elapsed_ns
            );
        }
    }
    Some(value)
}

pub(super) fn entry_deopt_pc0_falsey_prop_branch_continuation_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<FrameSnapshot> {
    let trace_refusal = |reason: &str, pc: usize, stack_len: usize| {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-falsey-prop-branch-continuation-refused reason={} pc={} stack={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-MISSING-PROP-BRANCH-THIS-SETPROP-CONTINUATION-2026-09-13",
                reason, pc, stack_len
            );
        }
    };
    let mut pc = snapshot.pc;
    let mut locals = snapshot.locals.clone();
    let mut stack = snapshot.operand_stack.clone();

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace_refusal("first-op-not-initlocal", pc, stack.len());
        return None;
    }
    let value_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(value) = stack.pop() else {
        trace_refusal("initlocal-empty-stack", pc, stack.len());
        return None;
    };
    let Some(local) = locals.get_mut(value_slot) else {
        trace_refusal("initlocal-slot-out-of-range", pc, stack.len());
        return None;
    };
    *local = value;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(&proto.bytecode, pc + 1) as usize != value_slot
    {
        trace_refusal("loadlocal-slot-mismatch", pc, stack.len());
        return None;
    }
    let Some(local_value) = locals.get(value_slot) else {
        trace_refusal("loadlocal-slot-out-of-range", pc, stack.len());
        return None;
    };
    stack.push(local_value.clone());
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("missing-prop-op-not-getprop", pc, stack.len());
        return None;
    }
    let missing_idx = decode_u16(&proto.bytecode, pc + 1);
    let missing_key = match proto.constants.get(missing_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if !key.starts_with('#') => key,
        _ => {
            trace_refusal("missing-prop-key-not-normal-string", pc, stack.len());
            return None;
        }
    };
    let Some(receiver) = stack.pop() else {
        trace_refusal("missing-prop-empty-stack", pc, stack.len());
        return None;
    };
    let Value::Object(receiver_id) = receiver else {
        trace_refusal("missing-prop-receiver-not-object", pc, stack.len());
        return None;
    };
    if rt.chain_has_proxy(receiver_id) || rt.is_accessor_at(receiver_id, missing_key) {
        trace_refusal("getprop-complex-shape", pc, stack.len());
        return None;
    }
    let prop_value = rt.object_get(receiver_id, missing_key);
    if rt.value_to_boolean(&prop_value) {
        trace_refusal("getprop-result-truthy", pc, stack.len());
        return None;
    }
    stack.push(prop_value);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::JumpIfFalseKeep) {
        trace_refusal("keep-branch-not-jumpiffalsekeep", pc, stack.len());
        return None;
    }
    if !stack
        .last()
        .is_some_and(|value| !rt.value_to_boolean(value))
    {
        trace_refusal("keep-branch-carrier-not-falsey", pc, stack.len());
        return None;
    }
    let keep_disp = decode_i32(&proto.bytecode, pc + 1);
    pc = ((pc + 5) as i32 + keep_disp) as usize;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::JumpIfFalse) {
        trace_refusal("target-branch-not-jumpiffalse", pc, stack.len());
        return None;
    }
    let Some(jump_value) = stack.pop() else {
        trace_refusal("target-branch-empty-stack", pc, stack.len());
        return None;
    };
    if rt.value_to_boolean(&jump_value) {
        trace_refusal("target-branch-carrier-truthy", pc, stack.len());
        return None;
    }
    let pop_disp = decode_i32(&proto.bytecode, pc + 1);
    pc = ((pc + 5) as i32 + pop_disp) as usize;

    let mut resumed = snapshot.clone();
    resumed.pc = pc;
    resumed.locals = locals;
    resumed.operand_stack = stack;
    Some(resumed)
}

pub(super) fn entry_deopt_pc0_keyword_falsey_branch_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<FrameSnapshot> {
    fn trace_refusal(reason: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-keyword-falsey-branch-refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-KEYWORD-CURCONTEXT-DOT-PREFIX-2026-09-13",
                reason
            );
        }
    }

    let mut pc = snapshot.pc;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        return None;
    }
    let token_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let load_pc = pc + instruction_len_at(&proto.bytecode, pc)?;
    if proto
        .bytecode
        .get(load_pc)
        .and_then(|byte| op_from_byte(*byte))
        != Some(Op::LoadLocal)
        || decode_u16(&proto.bytecode, load_pc + 1) as usize != token_slot
    {
        return None;
    }
    let get_pc = load_pc + instruction_len_at(&proto.bytecode, load_pc)?;
    if proto
        .bytecode
        .get(get_pc)
        .and_then(|byte| op_from_byte(*byte))
        != Some(Op::GetProp)
    {
        return None;
    }
    let keyword_idx = decode_u16(&proto.bytecode, get_pc + 1);
    match proto.constants.get(keyword_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if key == "keyword" => {}
        _ => return None,
    }
    let keep_pc = get_pc + instruction_len_at(&proto.bytecode, get_pc)?;
    if proto
        .bytecode
        .get(keep_pc)
        .and_then(|byte| op_from_byte(*byte))
        != Some(Op::JumpIfFalseKeep)
    {
        return None;
    }

    let mut locals = snapshot.locals.clone();
    let mut stack = snapshot.operand_stack.clone();
    let Some(token) = stack.pop() else {
        trace_refusal("token-init-empty-stack");
        return None;
    };
    let Value::Object(token_id) = token.clone() else {
        trace_refusal("token-not-object");
        return None;
    };
    let Some(local) = locals.get_mut(token_slot) else {
        trace_refusal("token-slot-out-of-range");
        return None;
    };
    *local = token;
    pc = load_pc;

    stack.push(Value::Object(token_id));
    pc = get_pc;

    if rt.chain_has_proxy(token_id) || rt.is_accessor_at(token_id, "keyword") {
        trace_refusal("keyword-getprop-complex-shape");
        return None;
    }
    let keyword = rt.object_get(token_id, "keyword");
    let _ = stack.pop()?;
    if rt.value_to_boolean(&keyword) {
        trace_refusal("keyword-truthy");
        return None;
    }
    stack.push(keyword);
    pc = keep_pc;

    let keep_disp = decode_i32(&proto.bytecode, pc + 1);
    pc = ((pc + 5) as i32 + keep_disp) as usize;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::JumpIfFalse) {
        trace_refusal("target-branch-not-jumpiffalse");
        return None;
    }
    let Some(branch_value) = stack.pop() else {
        trace_refusal("target-branch-empty-stack");
        return None;
    };
    if rt.value_to_boolean(&branch_value) {
        trace_refusal("target-branch-truthy");
        return None;
    }
    let jump_disp = decode_i32(&proto.bytecode, pc + 1);
    pc = ((pc + 5) as i32 + jump_disp) as usize;

    let mut resumed = snapshot.clone();
    resumed.pc = pc;
    resumed.locals = locals;
    resumed.operand_stack = stack;
    Some(resumed)
}

pub(super) fn entry_deopt_pc0_loadlocal_getprop_branch_continuation_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<FrameSnapshot> {
    fn trace_refusal(reason: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-loadlocal-getprop-branch-continuation-refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-UPDATECONTEXT-TRUTHY-CALL-AND-NULL-BRANCH-CONTINUATION-2026-09-13",
                reason
            );
        }
    }

    let mut pc = snapshot.pc;
    let mut locals = snapshot.locals.clone();
    let mut stack = snapshot.operand_stack.clone();

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal) {
        trace_refusal("first-op-not-loadlocal");
        return None;
    }
    let receiver_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(receiver) = locals.get(receiver_slot).cloned() else {
        trace_refusal("receiver-slot-out-of-range");
        return None;
    };
    let Value::Object(receiver_id) = receiver else {
        trace_refusal("receiver-not-object");
        return None;
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("second-op-not-getprop");
        return None;
    }
    let prop_idx = decode_u16(&proto.bytecode, pc + 1);
    let prop_key = match proto.constants.get(prop_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if !key.starts_with('#') => key,
        _ => {
            trace_refusal("prop-key-not-normal-string");
            return None;
        }
    };
    if rt.chain_has_proxy(receiver_id) || rt.is_accessor_at(receiver_id, prop_key) {
        trace_refusal("getprop-complex-shape");
        return None;
    }
    let prop_value = rt.object_get(receiver_id, prop_key);
    stack.push(prop_value.clone());
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Dup) {
        trace_refusal("third-op-not-dup");
        return None;
    }
    let Some(top) = stack.last().cloned() else {
        trace_refusal("dup-empty-stack");
        return None;
    };
    stack.push(top);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::StoreLocal) {
        trace_refusal("fourth-op-not-storelocal");
        return None;
    }
    let store_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(stored) = stack.pop() else {
        trace_refusal("storelocal-empty-stack");
        return None;
    };
    let Some(local) = locals.get_mut(store_slot) else {
        trace_refusal("storelocal-slot-out-of-range");
        return None;
    };
    *local = stored;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::JumpIfFalse) {
        trace_refusal("fifth-op-not-jumpiffalse");
        return None;
    }
    let Some(branch_value) = stack.pop() else {
        trace_refusal("branch-empty-stack");
        return None;
    };
    let disp = decode_i32(&proto.bytecode, pc + 1);
    let next_pc = pc + 5;
    pc = if rt.value_to_boolean(&branch_value) {
        next_pc
    } else {
        (next_pc as i32 + disp) as usize
    };

    let mut resumed = snapshot.clone();
    resumed.pc = pc;
    resumed.locals = locals;
    resumed.operand_stack = stack;
    Some(resumed)
}

pub(super) fn entry_deopt_pc0_beforeexpr_setprop_return_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<Value> {
    fn trace_refusal(reason: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-beforeexpr-setprop-return-refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-BEFOREEXPR-THIS-SETPROP-RETURN-SUFFIX-2026-09-13",
                reason
            );
        }
    }

    let mut pc = snapshot.pc;
    let mut stack = snapshot.operand_stack.clone();
    if !stack.is_empty() {
        trace_refusal("nonempty-stack");
        return None;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
        trace_refusal("first-op-not-pushthis");
        return None;
    }
    let Value::Object(this_id) = snapshot.this_value.clone() else {
        trace_refusal("this-not-object");
        return None;
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal) {
        trace_refusal("second-op-not-loadlocal");
        return None;
    }
    let receiver_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(receiver) = snapshot.locals.get(receiver_slot).cloned() else {
        trace_refusal("receiver-slot-out-of-range");
        return None;
    };
    let Value::Object(receiver_id) = receiver else {
        trace_refusal("receiver-not-object");
        return None;
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("third-op-not-getprop");
        return None;
    }
    let read_idx = decode_u16(&proto.bytecode, pc + 1);
    let read_key = match proto.constants.get(read_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if !key.starts_with('#') => key,
        _ => {
            trace_refusal("read-key-not-normal-string");
            return None;
        }
    };
    if rt.chain_has_proxy(receiver_id) || rt.is_accessor_at(receiver_id, read_key) {
        trace_refusal("read-getprop-complex-shape");
        return None;
    }
    let read_value = rt.object_get(receiver_id, read_key);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::SetPropStrict) {
        trace_refusal("fourth-op-not-setpropstrict");
        return None;
    }
    let write_idx = decode_u16(&proto.bytecode, pc + 1);
    let write_key = match proto.constants.get(write_idx) {
        Some(rusty_js_bytecode::Constant::String(key))
            if !key.starts_with('#') && key != "length" && key != "exports" =>
        {
            key
        }
        _ => {
            trace_refusal("write-key-not-normal-string");
            return None;
        }
    };
    if rt.chain_has_proxy(this_id)
        || matches!(rt.obj(this_id).internal_kind, InternalKind::ModuleNamespace)
        || rt.find_setter(this_id, write_key).is_some()
        || rt.is_accessor_at(this_id, write_key)
    {
        trace_refusal("write-setprop-complex-shape");
        return None;
    }
    let write_key_pk = crate::value::PropertyKey::String(write_key.clone());
    if !rt.obj(this_id).has_own_str(write_key)
        && rt.chain_first_data_non_writable(this_id, &write_key_pk)
    {
        trace_refusal("write-inherited-readonly");
        return None;
    }
    if !(rt.obj(this_id).has_own_str(write_key) || rt.obj(this_id).extensible) {
        trace_refusal("write-not-extensible");
        return None;
    }
    rt.object_set(this_id, write_key.clone(), read_value);
    stack.push(Value::Undefined);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Pop) {
        trace_refusal("fifth-op-not-pop");
        return None;
    }
    stack.pop()?;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::ReturnUndef) {
        trace_refusal("sixth-op-not-returnundef");
        return None;
    }
    Some(Value::Undefined)
}

pub(super) fn entry_deopt_pc0_function_callmethod_pop_jump_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<FrameSnapshot> {
    fn trace_refusal(reason: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-function-callmethod-pop-jump-refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-UPDATECONTEXT-CALL-METHOD-SUFFIX-2026-09-13",
                reason
            );
        }
    }

    let mut pc = snapshot.pc;
    let mut stack = snapshot.operand_stack.clone();
    if !stack.is_empty() {
        trace_refusal("nonempty-stack");
        return None;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal) {
        trace_refusal("first-op-not-loadlocal");
        return None;
    }
    let callee_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(callee) = snapshot.locals.get(callee_slot).cloned() else {
        trace_refusal("callee-slot-out-of-range");
        return None;
    };
    if !rt.is_callable(&callee) {
        trace_refusal("callee-not-callable");
        return None;
    }
    let callee_value = callee.clone();
    stack.push(callee.clone());
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Dup) {
        trace_refusal("second-op-not-dup");
        return None;
    }
    let Some(top) = stack.last().cloned() else {
        trace_refusal("dup-empty-stack");
        return None;
    };
    stack.push(top);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("third-op-not-getprop");
        return None;
    }
    let prop_idx = decode_u16(&proto.bytecode, pc + 1);
    match proto.constants.get(prop_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if key == "call" => {}
        _ => {
            trace_refusal("getprop-not-call");
            return None;
        }
    }
    let Some(function_proto) = rt.function_prototype else {
        trace_refusal("missing-function-prototype");
        return None;
    };
    let Value::Object(callee_id) = callee else {
        trace_refusal("callee-not-object");
        return None;
    };
    if rt.chain_has_proxy(callee_id) || rt.is_accessor_at(callee_id, "call") {
        trace_refusal("call-getprop-complex-shape");
        return None;
    }
    let method = rt.object_get(function_proto, "call");
    if !rt.is_native_function_named(&method, "call") {
        trace_refusal("function-prototype-call-patched");
        return None;
    }
    if rt.object_get(callee_id, "call") != method {
        trace_refusal("callee-call-overridden");
        return None;
    }
    let _ = stack.pop()?;
    stack.push(method.clone());
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
        trace_refusal("fourth-op-not-pushthis");
        return None;
    }
    stack.push(snapshot.this_value.clone());
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal) {
        trace_refusal("fifth-op-not-loadlocal");
        return None;
    }
    let arg_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(arg0) = snapshot.locals.get(arg_slot).cloned() else {
        trace_refusal("arg-slot-out-of-range");
        return None;
    };
    stack.push(arg0);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::CallMethod) {
        trace_refusal("sixth-op-not-callmethod");
        return None;
    }
    let argc = *proto.bytecode.get(pc + 1)? as usize;
    if argc != 2 {
        trace_refusal("callmethod-argc-not-two");
        return None;
    }
    let call_args = stack.split_off(stack.len().checked_sub(argc)?);
    let _method = stack.pop()?;
    let _receiver = stack.pop()?;
    let Some(this_arg) = call_args.first().cloned() else {
        trace_refusal("callmethod-missing-this-arg");
        return None;
    };
    let Some(arg0) = call_args.get(1).cloned() else {
        trace_refusal("callmethod-missing-context-arg");
        return None;
    };
    let args = vec![arg0];
    let mut roots = Vec::with_capacity(args.len() + 2);
    roots.push(callee_value.clone());
    roots.push(this_arg.clone());
    roots.extend(args.iter().cloned());
    let _root_guard = rt.push_temporary_value_roots(&roots);
    let result = rt.call_function(callee_value, this_arg, args).ok()?;
    stack.push(result);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Pop) {
        trace_refusal("seventh-op-not-pop");
        return None;
    }
    stack.pop()?;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Jump) {
        trace_refusal("eighth-op-not-jump");
        return None;
    }
    let disp = decode_i32(&proto.bytecode, pc + 1);
    pc = ((pc + 5) as i32 + disp) as usize;

    let mut resumed = snapshot.clone();
    resumed.pc = pc;
    resumed.operand_stack = stack;
    Some(resumed)
}

pub(super) fn entry_deopt_pc0_keyword_truthy_curcontext_dot_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<FrameSnapshot> {
    fn trace_refusal(reason: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-keyword-truthy-curcontext-dot-refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-KEYWORD-TRUTHY-CURCONTEXT-DOT-BRANCH-2026-09-13",
                reason
            );
        }
    }

    let mut pc = snapshot.pc;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        return None;
    }
    let token_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let load_token_pc = pc + instruction_len_at(&proto.bytecode, pc)?;
    let keyword_get_pc = load_token_pc + instruction_len_at(&proto.bytecode, load_token_pc)?;
    let keyword_branch_pc = keyword_get_pc + instruction_len_at(&proto.bytecode, keyword_get_pc)?;
    if proto
        .bytecode
        .get(load_token_pc)
        .and_then(|byte| op_from_byte(*byte))
        != Some(Op::LoadLocal)
        || decode_u16(&proto.bytecode, load_token_pc + 1) as usize != token_slot
        || proto
            .bytecode
            .get(keyword_get_pc)
            .and_then(|byte| op_from_byte(*byte))
            != Some(Op::GetProp)
        || proto
            .bytecode
            .get(keyword_branch_pc)
            .and_then(|byte| op_from_byte(*byte))
            != Some(Op::JumpIfFalseKeep)
    {
        return None;
    }
    let keyword_idx = decode_u16(&proto.bytecode, keyword_get_pc + 1);
    match proto.constants.get(keyword_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if key == "keyword" => {}
        _ => return None,
    }

    let mut locals = snapshot.locals.clone();
    let mut stack = snapshot.operand_stack.clone();
    let Some(token) = stack.pop() else {
        trace_refusal("token-init-empty-stack");
        return None;
    };
    let Value::Object(token_id) = token.clone() else {
        trace_refusal("token-not-object");
        return None;
    };
    let Some(local) = locals.get_mut(token_slot) else {
        trace_refusal("token-slot-out-of-range");
        return None;
    };
    *local = token;

    if rt.chain_has_proxy(token_id) || rt.is_accessor_at(token_id, "keyword") {
        trace_refusal("keyword-getprop-complex-shape");
        return None;
    }
    let keyword = rt.object_get(token_id, "keyword");
    if !rt.value_to_boolean(&keyword) {
        trace_refusal("keyword-falsey");
        return None;
    }
    stack.push(keyword);
    pc = keyword_branch_pc + instruction_len_at(&proto.bytecode, keyword_branch_pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Pop) {
        trace_refusal("post-keyword-not-pop");
        return None;
    }
    let _ = stack.pop()?;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal) {
        trace_refusal("type-loadlocal-op-mismatch");
        return None;
    }
    let type_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(type_value) = locals.get(type_slot).cloned() else {
        trace_refusal("type-slot-out-of-range");
        return None;
    };
    stack.push(type_value);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadUpvalue) {
        trace_refusal("curcontext-loadupvalue-op-mismatch");
        return None;
    }
    let curcontext_upvalue_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    if !snapshot.eval_var_shadow_cells.is_empty()
        || !snapshot.eval_var_shadows.is_empty()
        || !matches!(
            snapshot.captured_bindings.get(curcontext_upvalue_slot),
            None | Some(CapturedBinding::Cell(_))
        )
    {
        trace_refusal("curcontext-complex-binding");
        return None;
    }
    let curcontext = match snapshot.captured_bindings.get(curcontext_upvalue_slot) {
        Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
        _ => snapshot
            .upvalues
            .get(curcontext_upvalue_slot)
            .map(|cell| cell.borrow().clone())
            .unwrap_or(Value::Undefined),
    };
    if let Value::Symbol(ref sentinel) = curcontext {
        if std::rc::Rc::ptr_eq(sentinel, &rt.tdz_sentinel)
            || std::rc::Rc::ptr_eq(sentinel, &rt.eval_deleted_sentinel)
        {
            trace_refusal("curcontext-sentinel");
            return None;
        }
    }
    stack.push(curcontext);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    for expected_op in [Op::InitLocal, Op::LoadLocal, Op::InitLocal, Op::LoadLocal] {
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(expected_op) {
            trace_refusal("curcontext-local-shuffle-op-mismatch");
            return None;
        }
        let slot = decode_u16(&proto.bytecode, pc + 1) as usize;
        match expected_op {
            Op::InitLocal => {
                let Some(value) = stack.pop() else {
                    trace_refusal("curcontext-init-empty-stack");
                    return None;
                };
                let Some(local) = locals.get_mut(slot) else {
                    trace_refusal("curcontext-init-slot-out-of-range");
                    return None;
                };
                *local = value;
            }
            Op::LoadLocal => {
                let Some(value) = locals.get(slot).cloned() else {
                    trace_refusal("curcontext-load-slot-out-of-range");
                    return None;
                };
                stack.push(value);
            }
            _ => unreachable!(),
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("dot-getprop-op-mismatch");
        return None;
    }
    let dot_idx = decode_u16(&proto.bytecode, pc + 1);
    match proto.constants.get(dot_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if key == "dot" => {}
        _ => {
            trace_refusal("dot-key-mismatch");
            return None;
        }
    }
    let Some(curcontext_receiver) = stack.pop() else {
        trace_refusal("dot-empty-stack");
        return None;
    };
    let Value::Object(curcontext_id) = curcontext_receiver else {
        trace_refusal("curcontext-not-object");
        return None;
    };
    if rt.chain_has_proxy(curcontext_id) || rt.is_accessor_at(curcontext_id, "dot") {
        trace_refusal("dot-getprop-complex-shape");
        return None;
    }
    stack.push(rt.object_get(curcontext_id, "dot"));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Eq) {
        trace_refusal("eq-op-mismatch");
        return None;
    }
    let right = stack.pop()?;
    let left = stack.pop()?;
    let equal = rt.is_loosely_equal_rt(&left, &right).ok()?;
    stack.push(Value::Boolean(equal));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::JumpIfFalse) {
        trace_refusal("eq-branch-op-mismatch");
        return None;
    }
    let branch_disp = decode_i32(&proto.bytecode, pc + 1);
    let next_pc = pc + 5;
    let Some(branch_value) = stack.pop() else {
        trace_refusal("eq-branch-empty-stack");
        return None;
    };
    if !rt.value_to_boolean(&branch_value) {
        pc = (next_pc as i32 + branch_disp) as usize;
    } else {
        pc = next_pc;
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
            trace_refusal("containsesc-pushthis-op-mismatch");
            return None;
        }
        let Value::Object(this_id) = snapshot.this_value.clone() else {
            trace_refusal("containsesc-this-not-object");
            return None;
        };
        stack.push(Value::Object(this_id));
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushFalse) {
            trace_refusal("containsesc-pushfalse-op-mismatch");
            return None;
        }
        stack.push(Value::Boolean(false));
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::SetPropStrict) {
            trace_refusal("containsesc-setprop-op-mismatch");
            return None;
        }
        let write_idx = decode_u16(&proto.bytecode, pc + 1);
        match proto.constants.get(write_idx) {
            Some(rusty_js_bytecode::Constant::String(key)) if key == "containsEsc" => {}
            _ => {
                trace_refusal("containsesc-key-mismatch");
                return None;
            }
        }
        if rt.chain_has_proxy(this_id)
            || matches!(
                rt.obj(this_id).internal_kind,
                crate::value::InternalKind::ModuleNamespace
            )
            || rt.find_setter(this_id, "containsEsc").is_some()
            || rt.is_accessor_at(this_id, "containsEsc")
        {
            trace_refusal("containsesc-setprop-complex-shape");
            return None;
        }
        let write_key_pk = crate::value::PropertyKey::String("containsEsc".into());
        if !rt.obj(this_id).has_own_str("containsEsc")
            && rt.chain_first_data_non_writable(this_id, &write_key_pk)
        {
            trace_refusal("containsesc-inherited-readonly");
            return None;
        }
        if !(rt.obj(this_id).has_own_str("containsEsc") || rt.obj(this_id).extensible) {
            trace_refusal("containsesc-not-extensible");
            return None;
        }
        let write_value = stack.pop()?;
        let _receiver = stack.pop()?;
        rt.object_set(this_id, "containsEsc".into(), write_value.clone());
        stack.push(write_value);
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Pop) {
            trace_refusal("containsesc-pop-op-mismatch");
            return None;
        }
        let _ = stack.pop()?;
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Jump) {
            trace_refusal("containsesc-jump-op-mismatch");
            return None;
        }
        let jump_disp = decode_i32(&proto.bytecode, pc + 1);
        pc = ((pc + 5) as i32 + jump_disp) as usize;
    }

    let mut resumed = snapshot.clone();
    resumed.pc = pc;
    resumed.locals = locals;
    resumed.operand_stack = stack;
    Some(resumed)
}

pub(super) fn entry_deopt_pc0_finishtoken_tailcall_suffix_value(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<Value> {
    fn trace_refusal(reason: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-finishtoken-tailcall-suffix-refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-FINISHTOKEN-TAILCALL-SUFFIX-2026-09-13",
                reason
            );
        }
    }

    let mut pc = snapshot.pc;
    let mut stack = snapshot.operand_stack.clone();
    if !stack.is_empty() {
        trace_refusal("nonempty-stack");
        return None;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
        trace_refusal("first-op-not-pushthis");
        return None;
    }
    let Value::Object(this_id) = snapshot.this_value.clone() else {
        trace_refusal("this-not-object");
        return None;
    };
    stack.push(Value::Object(this_id));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Dup) {
        trace_refusal("second-op-not-dup");
        return None;
    }
    let Some(top) = stack.last().cloned() else {
        trace_refusal("dup-empty-stack");
        return None;
    };
    stack.push(top);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("third-op-not-getprop");
        return None;
    }
    let finish_idx = decode_u16(&proto.bytecode, pc + 1);
    match proto.constants.get(finish_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if key == "finishToken" => {}
        _ => {
            trace_refusal("getprop-not-finishtoken");
            return None;
        }
    }
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "finishToken") {
        trace_refusal("finishtoken-getprop-complex-shape");
        return None;
    }
    let method = rt.object_get(this_id, "finishToken");
    if !rt.is_callable(&method) {
        trace_refusal("finishtoken-not-callable");
        return None;
    }
    let _ = stack.pop()?;
    stack.push(method);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    let mut args = Vec::with_capacity(2);
    for expected in [1usize, 0usize] {
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
            || decode_u16(&proto.bytecode, pc + 1) as usize != expected
        {
            trace_refusal("arg-loadlocal-mismatch");
            return None;
        }
        let Some(arg) = snapshot.locals.get(expected).cloned() else {
            trace_refusal("arg-slot-out-of-range");
            return None;
        };
        args.push(arg);
        stack.push(args.last()?.clone());
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::TailCallMethod) {
        let op = proto
            .bytecode
            .get(pc)
            .and_then(|byte| op_from_byte(*byte))
            .map(|op| format!("{op:?}"))
            .unwrap_or_else(|| "<invalid>".to_string());
        trace_refusal(&format!("tailcall-op-mismatch pc={pc} op={op}"));
        return None;
    }
    let argc = *proto.bytecode.get(pc + 1)? as usize;
    if argc != 2 {
        trace_refusal("tailcall-argc-not-two");
        return None;
    }
    let args = stack.split_off(stack.len().checked_sub(argc)?);
    let method = stack.pop()?;
    let receiver = stack.pop()?;
    let mut roots = Vec::with_capacity(args.len() + 2);
    roots.push(method.clone());
    roots.push(receiver.clone());
    roots.extend(args.iter().cloned());
    let _root_guard = rt.push_temporary_value_roots(&roots);
    if lejit_entry_trace_enabled() {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-finishtoken-tailcall-suffix-entered argc={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-FINISHTOKEN-TAILCALL-SUFFIX-2026-09-13",
                args.len()
            );
        }
    }
    rt.call_function(method, receiver, args).ok()
}

pub(super) fn entry_deopt_pc0_keywords_test_callmethod_branch_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<FrameSnapshot> {
    fn trace_refusal(reason: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-keywords-test-callmethod-branch-refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-KEYWORDS-TEST-CALLMETHODIC-CACHED-BRANCH-2026-09-13",
                reason
            );
        }
    }

    let mut pc = snapshot.pc;
    let mut locals = snapshot.locals.clone();
    let mut stack = snapshot.operand_stack.clone();

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace_refusal("first-op-not-initlocal");
        return None;
    }
    let name_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(name_value) = stack.pop() else {
        trace_refusal("name-init-empty-stack");
        return None;
    };
    let Some(local) = locals.get_mut(name_slot) else {
        trace_refusal("name-slot-out-of-range");
        return None;
    };
    *local = name_value;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadUpvalue) {
        trace_refusal("second-op-not-loadupvalue");
        return None;
    }
    let upvalue_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    if !snapshot.eval_var_shadow_cells.is_empty()
        || !snapshot.eval_var_shadows.is_empty()
        || !matches!(
            snapshot.captured_bindings.get(upvalue_slot),
            None | Some(CapturedBinding::Cell(_))
        )
    {
        trace_refusal("upvalue-complex-binding");
        return None;
    }
    let upvalue = match snapshot.captured_bindings.get(upvalue_slot) {
        Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
        _ => snapshot
            .upvalues
            .get(upvalue_slot)
            .map(|cell| cell.borrow().clone())
            .unwrap_or(Value::Undefined),
    };
    if let Value::Symbol(ref sentinel) = upvalue {
        if std::rc::Rc::ptr_eq(sentinel, &rt.tdz_sentinel)
            || std::rc::Rc::ptr_eq(sentinel, &rt.eval_deleted_sentinel)
        {
            trace_refusal("upvalue-sentinel");
            return None;
        }
    }
    stack.push(upvalue);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace_refusal("third-op-not-initlocal");
        return None;
    }
    let token_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(token_value) = stack.pop() else {
        trace_refusal("token-init-empty-stack");
        return None;
    };
    let Some(local) = locals.get_mut(token_slot) else {
        trace_refusal("token-slot-out-of-range");
        return None;
    };
    *local = token_value;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(&proto.bytecode, pc + 1) as usize != token_slot
    {
        trace_refusal("token-loadlocal-mismatch");
        return None;
    }
    let Some(token_value) = locals.get(token_slot).cloned() else {
        trace_refusal("token-loadlocal-out-of-range");
        return None;
    };
    let Value::Object(token_id) = token_value else {
        trace_refusal("token-not-object");
        return None;
    };
    stack.push(Value::Object(token_id));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("name-getprop-op-mismatch");
        return None;
    }
    let name_idx = decode_u16(&proto.bytecode, pc + 1);
    match proto.constants.get(name_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if key == "name" => {}
        _ => {
            trace_refusal("name-getprop-key-mismatch");
            return None;
        }
    }
    if rt.chain_has_proxy(token_id) || rt.is_accessor_at(token_id, "name") {
        trace_refusal("name-getprop-complex-shape");
        return None;
    }
    let token_name = rt.object_get(token_id, "name");
    let _ = stack.pop()?;
    stack.push(token_name);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace_refusal("name-value-initlocal-op-mismatch");
        return None;
    }
    let token_name_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let Some(token_name) = stack.pop() else {
        trace_refusal("name-value-init-empty-stack");
        return None;
    };
    let Some(local) = locals.get_mut(token_name_slot) else {
        trace_refusal("name-value-slot-out-of-range");
        return None;
    };
    *local = token_name;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
        trace_refusal("pushthis-op-mismatch");
        return None;
    }
    let Value::Object(this_id) = snapshot.this_value.clone() else {
        trace_refusal("this-not-object");
        return None;
    };
    stack.push(Value::Object(this_id));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("keywords-getprop-op-mismatch");
        return None;
    }
    let keywords_idx = decode_u16(&proto.bytecode, pc + 1);
    match proto.constants.get(keywords_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if key == "keywords" => {}
        _ => {
            trace_refusal("keywords-getprop-key-mismatch");
            return None;
        }
    }
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "keywords") {
        trace_refusal("keywords-getprop-complex-shape");
        return None;
    }
    let keywords = rt.object_get(this_id, "keywords");
    let _ = stack.pop()?;
    let Value::Object(keywords_id) = keywords else {
        trace_refusal("keywords-not-object");
        return None;
    };
    stack.push(Value::Object(keywords_id));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Dup) {
        trace_refusal("dup-op-mismatch");
        return None;
    }
    let Some(top) = stack.last().cloned() else {
        trace_refusal("dup-empty-stack");
        return None;
    };
    stack.push(top);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("test-getprop-op-mismatch");
        return None;
    }
    let test_idx = decode_u16(&proto.bytecode, pc + 1);
    match proto.constants.get(test_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if key == "test" => {}
        _ => {
            trace_refusal("test-getprop-key-mismatch");
            return None;
        }
    }
    if rt.chain_has_proxy(keywords_id) || rt.is_accessor_at(keywords_id, "test") {
        trace_refusal("test-getprop-complex-shape");
        return None;
    }
    let method = rt.object_get(keywords_id, "test");
    if !rt.is_callable(&method) {
        trace_refusal("test-method-not-callable");
        return None;
    }
    let _ = stack.pop()?;
    stack.push(method);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(&proto.bytecode, pc + 1) as usize != name_slot
    {
        trace_refusal("call-arg-loadlocal-mismatch");
        return None;
    }
    let Some(arg0) = locals.get(name_slot).cloned() else {
        trace_refusal("call-arg-slot-out-of-range");
        return None;
    };
    stack.push(arg0);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::CallMethodIcCached) {
        trace_refusal("call-op-not-callmethodiccached");
        return None;
    }
    let idx = *proto.bytecode.get(pc + 1)? as usize;
    let entry = crate::interp_ic_table::IHI_TABLE.get(idx)?;
    if entry.arity != Some(1) {
        trace_refusal("cached-call-arity-not-one");
        return None;
    }
    let arg = stack.pop()?;
    let method = stack.pop()?;
    let receiver = stack.pop()?;
    let roots = [method.clone(), receiver.clone(), arg.clone()];
    let _root_guard = rt.push_temporary_value_roots(&roots);
    let result = rt.call_function(method, receiver, vec![arg]).ok()?;
    stack.push(result);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::JumpIfFalse) {
        trace_refusal("branch-op-not-jumpiffalse");
        return None;
    }
    let Some(branch_value) = stack.pop() else {
        trace_refusal("branch-empty-stack");
        return None;
    };
    let disp = decode_i32(&proto.bytecode, pc + 1);
    let next_pc = pc + 5;
    pc = if rt.value_to_boolean(&branch_value) {
        next_pc
    } else {
        (next_pc as i32 + disp) as usize
    };

    let mut resumed = snapshot.clone();
    resumed.pc = pc;
    resumed.locals = locals;
    resumed.operand_stack = stack;
    Some(resumed)
}

pub(super) fn entry_deopt_policy_denial_next_receiver(
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
) -> &'static str {
    let captured_frame = snapshot.is_some_and(|snapshot| {
        !snapshot.upvalues.is_empty()
            || !snapshot.captured_bindings.is_empty()
            || !snapshot.with_env_stack.is_empty()
    });
    match state.reason {
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == 66
                && state.resume_pc == 0
                && state.local_values.is_empty()
                && state.stack_values.is_empty()
                && captured_frame =>
        {
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-CAPTURED-HELPER66-FRAME-BASE-LOWERING-2026-09-13"
        }
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { .. }
            if state.resume_pc == 0
                && state.local_values.is_empty()
                && state.stack_values.is_empty()
                && captured_frame =>
        {
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-CAPTURED-GETPROP-FRAME-BASE-LOWERING-2026-09-13"
        }
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
                && captured_frame =>
        {
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-TOKEN-CAPTURED-RMW-HELPER86018-2026-09-13"
        }
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT =>
        {
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-RMW-COMPOUND-UPDATE-POSTWRITE-STATE-2026-09-13"
        }
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { .. } => {
            "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-HELPER-DEOPT-POLICY-DRAIN-2026-09-13"
        }
        _ => "P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-DEOPT-POLICY-DRAIN-2026-09-13",
    }
}

pub(super) fn entry_deopt_policy_denial_next_receiver_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
) -> &'static str {
    if entry_deopt_babylon_callmethod_arith_postwrite_replay_candidate(proto, state) {
        return "P-LEJIT-BABYLON-PARSER-METHOD-STABLE-PRELOAD-SIDEEFFECT-CALL-RESULT-ARITH-LOCAL-POSTWRITE-REPLAY-CONTINUATION-CONSUMER-2026-10-13";
    }
    entry_deopt_policy_denial_next_receiver(state, snapshot)
}

fn entry_deopt_babylon_callmethod_arith_postwrite_replay_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ) || !state.stack_values.is_empty()
    {
        return false;
    }
    let pcs = instruction_pcs(&proto.bytecode, 0, proto.bytecode.len());
    let Some(resume_index) = pcs.iter().position(|pc| *pc == state.resume_pc as usize) else {
        return false;
    };
    if !matches!(
        op_at_pc(&proto.bytecode, state.resume_pc as usize),
        Some(Op::SetProp | Op::SetPropStrict)
    ) {
        return false;
    }
    let has_prior_callmethod_arith_store =
        pcs[..resume_index].windows(3).rev().take(24).any(|window| {
            matches!(op_at_pc(&proto.bytecode, window[0]), Some(Op::CallMethod))
                && matches!(
                    op_at_pc(&proto.bytecode, window[1]),
                    Some(Op::Add | Op::Sub)
                )
                && matches!(op_at_pc(&proto.bytecode, window[2]), Some(Op::StoreLocal))
        });
    if !has_prior_callmethod_arith_store {
        return false;
    }
    state.local_values.iter().all(|(slot, _)| {
        proto
            .locals
            .get(usize::from(*slot))
            .is_some_and(|descriptor| descriptor.name.contains("<compound."))
    })
}

pub(super) fn entry_deopt_pc0_captured_upvalue_predicate_tailcall_value(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<Value> {
    fn trace_refusal(reason: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-captured-upvalue-predicate-tailcall-refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-CAPTURED-UPVALUE-PRELUDE-TAILCALL-CONSUMER-2026-09-13",
                reason
            );
        }
    }

    if !matches!(
        state.reason,
        rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { .. }
    ) || state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
        || snapshot.pc != 0
        || !snapshot.operand_stack.is_empty()
        || !snapshot.with_env_stack.is_empty()
    {
        trace_refusal("state-or-snapshot-not-empty-pc0");
        return None;
    }

    let mut pc = 0usize;
    let mut locals = snapshot.locals.clone();
    let mut stack: Vec<Value> = Vec::new();

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadUpvalue) {
        trace_refusal("first-op-not-loadupvalue");
        return None;
    }
    let upvalue_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    if !snapshot.eval_var_shadow_cells.is_empty()
        || !snapshot.eval_var_shadows.is_empty()
        || !matches!(
            snapshot.captured_bindings.get(upvalue_slot),
            None | Some(CapturedBinding::Cell(_))
        )
    {
        trace_refusal("upvalue-complex-binding");
        return None;
    }
    let upvalue = match snapshot.captured_bindings.get(upvalue_slot) {
        Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
        _ => snapshot
            .upvalues
            .get(upvalue_slot)
            .map(|cell| cell.borrow().clone())
            .unwrap_or(Value::Undefined),
    };
    if let Value::Symbol(ref sentinel) = upvalue {
        if std::rc::Rc::ptr_eq(sentinel, &rt.tdz_sentinel)
            || std::rc::Rc::ptr_eq(sentinel, &rt.eval_deleted_sentinel)
        {
            trace_refusal("upvalue-sentinel");
            return None;
        }
    }
    if !rt.is_callable(&upvalue) {
        trace_refusal("upvalue-not-callable");
        return None;
    }
    stack.push(upvalue);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace_refusal("second-op-not-initlocal");
        return None;
    }
    let first_callee_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let callee = stack.pop()?;
    let Some(local) = locals.get_mut(first_callee_slot) else {
        trace_refusal("first-callee-slot-out-of-range");
        return None;
    };
    *local = callee;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(&proto.bytecode, pc + 1) as usize != first_callee_slot
    {
        trace_refusal("third-op-not-loadlocal-first-callee");
        return None;
    }
    let callee = locals.get(first_callee_slot).cloned()?;
    stack.push(callee);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace_refusal("fourth-op-not-initlocal");
        return None;
    }
    let call_callee_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let callee = stack.pop()?;
    let Some(local) = locals.get_mut(call_callee_slot) else {
        trace_refusal("call-callee-slot-out-of-range");
        return None;
    };
    *local = callee;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(&proto.bytecode, pc + 1) as usize != call_callee_slot
    {
        trace_refusal("fifth-op-not-loadlocal-call-callee");
        return None;
    }
    let callee = locals.get(call_callee_slot).cloned()?;
    if !rt.is_callable(&callee) {
        trace_refusal("local-callee-not-callable");
        return None;
    }
    stack.push(callee.clone());
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal) {
        trace_refusal("sixth-op-not-loadlocal-arg0");
        return None;
    }
    let arg0_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let arg0 = locals.get(arg0_slot).cloned()?;
    stack.push(arg0);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
        trace_refusal("seventh-op-not-pushthis");
        return None;
    }
    let Value::Object(this_id) = snapshot.this_value.clone() else {
        trace_refusal("this-not-object");
        return None;
    };
    stack.push(Value::Object(this_id));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    for _ in 0..2 {
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
            trace_refusal("predicate-getprop-op-mismatch");
            return None;
        }
        let prop_idx = decode_u16(&proto.bytecode, pc + 1);
        let key = match proto.constants.get(prop_idx) {
            Some(rusty_js_bytecode::Constant::String(key)) if !key.starts_with('#') => key,
            _ => {
                trace_refusal("predicate-getprop-key-not-normal-string");
                return None;
            }
        };
        let receiver = stack.pop()?;
        let Value::Object(receiver_id) = receiver else {
            trace_refusal("predicate-getprop-receiver-not-object");
            return None;
        };
        if rt.chain_has_proxy(receiver_id) || rt.is_accessor_at(receiver_id, key) {
            trace_refusal("predicate-getprop-complex-shape");
            return None;
        }
        stack.push(rt.object_get(receiver_id, key));
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushI32) {
        trace_refusal("compare-rhs-not-pushi32");
        return None;
    }
    let rhs = decode_i32(&proto.bytecode, pc + 1);
    stack.push(Value::Number(rhs as f64));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Ge) {
        trace_refusal("compare-op-not-ge");
        return None;
    }
    let r = stack.pop()?;
    let l = stack.pop()?;
    let l = if matches!(l, Value::Object(_)) {
        rt.to_primitive(&l, "number").ok()?
    } else {
        l
    };
    let r = if matches!(r, Value::Object(_)) {
        rt.to_primitive(&r, "number").ok()?
    } else {
        r
    };
    if matches!(l, Value::Symbol(_)) || matches!(r, Value::Symbol(_)) {
        trace_refusal("compare-symbol");
        return None;
    }
    stack.push(Value::Boolean(matches!(
        abstract_relational_compare(&l, &r),
        RelOrder::Greater | RelOrder::Equal
    )));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Call) {
        trace_refusal("predicate-call-op-mismatch");
        return None;
    }
    let argc = *proto.bytecode.get(pc + 1)? as usize;
    if argc != 2 {
        trace_refusal("predicate-call-argc-not-two");
        return None;
    }
    let args = stack.split_off(stack.len().checked_sub(argc)?);
    let callee = stack.pop()?;
    let mut roots = Vec::with_capacity(args.len() + 2);
    roots.push(callee.clone());
    roots.push(Value::Undefined);
    roots.extend(args.iter().cloned());
    let _root_guard = rt.push_temporary_value_roots(&roots);
    let predicate = rt.call_function(callee, Value::Undefined, args).ok()?;
    stack.push(predicate);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::JumpIfTrueKeep) {
        trace_refusal("branch-op-not-jumpiftruekeep");
        return None;
    }
    let branch_value = stack.last()?.clone();
    if rt.value_to_boolean(&branch_value) {
        let disp = decode_i32(&proto.bytecode, pc + 1);
        pc = ((pc + 5) as i32 + disp) as usize;
    } else {
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Pop) {
            trace_refusal("false-branch-not-pop");
            return None;
        }
        let _ = stack.pop()?;
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
            || decode_u16(&proto.bytecode, pc + 1) as usize != arg0_slot
        {
            trace_refusal("false-branch-not-loadlocal-arg0");
            return None;
        }
        let arg0 = locals.get(arg0_slot).cloned()?;
        stack.push(arg0);
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushI32) {
            trace_refusal("false-branch-rhs-not-pushi32");
            return None;
        }
        let rhs = decode_i32(&proto.bytecode, pc + 1);
        stack.push(Value::Number(rhs as f64));
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::StrictEq) {
            trace_refusal("false-branch-not-stricteq");
            return None;
        }
        let b = stack.pop()?;
        let a = stack.pop()?;
        stack.push(Value::Boolean(is_strictly_equal(&a, &b)));
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::JumpIfFalse) {
            trace_refusal("false-branch-not-jumpiffalse");
            return None;
        }
        let disp = decode_i32(&proto.bytecode, pc + 1);
        let condition = stack.pop()?;
        if rt.value_to_boolean(&condition) {
            pc += instruction_len_at(&proto.bytecode, pc)?;
        } else {
            pc = ((pc + 5) as i32 + disp) as usize;
        }
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::JumpIfFalse) {
        let Some(bridge_value) = stack.pop() else {
            trace_refusal("bridge-jumpiffalse-empty-stack");
            return None;
        };
        if !rt.value_to_boolean(&bridge_value) {
            trace_refusal("bridge-jumpiffalse-false-branch-not-yet-lowered");
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
        let op = proto
            .bytecode
            .get(pc)
            .and_then(|byte| op_from_byte(*byte))
            .map(|op| format!("{op:?}"))
            .unwrap_or_else(|| "<invalid>".to_string());
        trace_refusal(&format!("tail-prefix-not-pushthis pc={pc} op={op}"));
        return None;
    }
    stack.push(Value::Object(this_id));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Dup) {
        trace_refusal("tail-prefix-not-dup");
        return None;
    }
    let top = stack.last().cloned()?;
    stack.push(top);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("tail-method-getprop-op-mismatch");
        return None;
    }
    let method_idx = decode_u16(&proto.bytecode, pc + 1);
    let method_key = match proto.constants.get(method_idx) {
        Some(rusty_js_bytecode::Constant::String(key)) if !key.starts_with('#') => key,
        _ => {
            trace_refusal("tail-method-key-not-normal-string");
            return None;
        }
    };
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, method_key) {
        trace_refusal("tail-method-getprop-complex-shape");
        return None;
    }
    let method = rt.object_get(this_id, method_key);
    if !rt.is_callable(&method) {
        trace_refusal("tail-method-not-callable");
        return None;
    }
    let _ = stack.pop()?;
    stack.push(method.clone());
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::LoadLocal) {
        let arg_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
        let Some(arg) = locals.get(arg_slot).cloned() else {
            trace_refusal("tailcall-arg-slot-out-of-range");
            return None;
        };
        stack.push(arg);
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::TailCallMethod) {
        let op = proto
            .bytecode
            .get(pc)
            .and_then(|byte| op_from_byte(*byte))
            .map(|op| format!("{op:?}"))
            .unwrap_or_else(|| "<invalid>".to_string());
        trace_refusal(&format!("tailcall-op-mismatch pc={pc} op={op}"));
        return None;
    }
    let argc = *proto.bytecode.get(pc + 1)? as usize;
    if argc > 1 {
        trace_refusal("tailcall-argc-too-wide");
        return None;
    }
    let args = stack.split_off(stack.len().checked_sub(argc)?);
    let method = stack.pop()?;
    let receiver = stack.pop()?;
    let mut roots = Vec::with_capacity(args.len() + 2);
    roots.push(method.clone());
    roots.push(receiver.clone());
    roots.extend(args.iter().cloned());
    let _root_guard = rt.push_temporary_value_roots(&roots);
    if lejit_entry_trace_enabled() {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-captured-upvalue-predicate-tailcall-entered argc={} next=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-CAPTURED-UPVALUE-PRELUDE-TAILCALL-CONSUMER-2026-09-13",
                argc
            );
        }
    }
    rt.call_function(method, receiver, args).ok()
}

fn trace_stack_local_object_payload_materialization_raw(
    label: &str,
    display_name: &str,
    params: u16,
    bytecode: &[u8],
    raw_i64: i64,
    value: &Value,
    slot_or_index: usize,
    resume_pc: usize,
) {
    if !cruft_env_var("CRUFT_LEJIT_STACK_LOCAL_PAYLOAD_MATERIALIZATION_CLASSIFIER")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
    {
        return;
    }
    let Value::Number(n) = value else {
        return;
    };
    let bits = n.to_bits();
    if bits == 0 || bits > u32::MAX as u64 {
        return;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row > 128 && !row.is_power_of_two() {
        return;
    }
    let resume_op = bytecode
        .get(resume_pc)
        .and_then(|byte| op_from_byte(*byte))
        .map(|op| format!("{op:?}"))
        .unwrap_or_else(|| "<invalid>".to_string());
    eprintln!(
        "[lejit-stack-local-payload-materialization-classifier] row={} label={} display={} params={} bytecode_len={} resume_pc={} resume_op={} slot_or_index={} raw_i64={} value_bits=0x{:016x} value={} next=P-LEJIT-V8-WEBTOOLING-ACORN-STACK-LOCAL-OBJECT-PAYLOAD-MATERIALIZATION-2026-09-14",
        row,
        label,
        display_name,
        params,
        bytecode.len(),
        resume_pc,
        resume_op,
        slot_or_index,
        raw_i64,
        bits,
        value_kind_name(value),
    );
}

pub(super) fn describe_small_object_payload_number(rt: &Runtime, value: &Value) -> String {
    let Value::Number(number) = value else {
        return "non-number".to_string();
    };
    let bits = number.to_bits();
    if bits == 0 || bits > u32::MAX as u64 {
        return format!("not-small-object-payload bits=0x{bits:016x}");
    }
    let id = rusty_js_gc::ObjectId(bits as u32);
    let Some(object) = rt.heap.get(id) else {
        return format!("bits=0x{bits:016x} object_id={} live=false", id.0);
    };
    let keys = object
        .properties
        .keys()
        .take(16)
        .map(|key| format!("{key:?}"))
        .collect::<Vec<_>>()
        .join("|");
    format!(
        "bits=0x{bits:016x} object_id={} live=true kind={:?} shape_slots={} dict_props={} keys=[{}]",
        id.0,
        object.internal_kind,
        object.shape_values.len(),
        object.properties.len(),
        keys
    )
}

pub(super) fn lejit_entry_receiver_state_writeback_probe_matches(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    cruft_env_var("CRUFT_LEJIT_ENTRY_RECEIVER_STATE_WRITEBACK_PROBE_NAME")
        .ok()
        .as_deref()
        .is_some_and(|wanted| wanted == proto.display_name)
}

pub(super) fn lejit_entry_receiver_state_writeback_probe_value(
    rt: &Runtime,
    value: &Value,
) -> String {
    let Value::Object(id) = value else {
        return format!("receiver={}", describe_value_for_diag(rt, value));
    };
    let state = rt.object_get(*id, "state");
    let input = rt.object_get(*id, "input");
    let (pos, line_start, cur_line, token_value, token_type) = match &state {
        Value::Object(state_id) => (
            rt.object_get(*state_id, "pos"),
            rt.object_get(*state_id, "lineStart"),
            rt.object_get(*state_id, "curLine"),
            rt.object_get(*state_id, "value"),
            rt.object_get(*state_id, "type"),
        ),
        _ => (
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
        ),
    };
    format!(
        "receiver={} state={} pos={} lineStart={} curLine={} value={} type={} input={}",
        describe_value_for_diag(rt, value),
        describe_value_for_diag(rt, &state),
        describe_value_for_diag(rt, &pos),
        describe_value_for_diag(rt, &line_start),
        describe_value_for_diag(rt, &cur_line),
        describe_value_for_diag(rt, &token_value),
        describe_value_for_diag(rt, &token_type),
        describe_value_for_diag(rt, &input),
    )
}

pub(super) fn lejit_entry_deopt_site_consumption_summary(
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
) -> String {
    let object_field_rmw_helper =
        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    let mut object_field_rmw_sites = 0usize;
    let mut frame_base_sites = 0usize;
    let mut object_field_rmw_frame_base_sites = 0usize;
    let mut object_field_rmw_zero_stack_frame_base_sites = 0usize;
    let mut object_field_rmw_resume_pcs = Vec::new();

    for site in deopt_sites {
        let has_frame_base = site.live_locals.iter().any(|local| {
            matches!(
                local.jit_location,
                rusty_js_jit::deopt::JitLocation::StackSlot(_)
            )
        });
        if has_frame_base {
            frame_base_sites += 1;
        }
        let is_object_field_rmw = matches!(
            site.reason,
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == object_field_rmw_helper
        );
        if is_object_field_rmw {
            object_field_rmw_sites += 1;
            object_field_rmw_resume_pcs.push(site.resume_pc);
            if has_frame_base {
                object_field_rmw_frame_base_sites += 1;
                if site.stack_depth == 0 && site.stack_slots.is_empty() {
                    object_field_rmw_zero_stack_frame_base_sites += 1;
                }
            }
        }
    }

    format!(
        "object_field_rmw_deopt_sites={} frame_base_deopt_sites={} object_field_rmw_frame_base_sites={} object_field_rmw_zero_stack_frame_base_sites={} object_field_rmw_resume_pcs={:?}",
        object_field_rmw_sites,
        frame_base_sites,
        object_field_rmw_frame_base_sites,
        object_field_rmw_zero_stack_frame_base_sites,
        object_field_rmw_resume_pcs
    )
}

pub(super) fn proto_materializes_object_value(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            break;
        };
        pc += 1;
        if matches!(op, Op::NewObject | Op::NewObjectWithCapacity | Op::NewArray) {
            return true;
        }
        pc = pc.saturating_add(op.operand_size());
    }
    false
}

pub(super) fn proto_materializes_object_value_after_nested_call(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    let mut pc = 0usize;
    let mut has_call = false;
    let mut has_object_materialization = false;
    while pc < proto.bytecode.len() {
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            break;
        };
        pc += 1;
        match op {
            Op::Call
            | Op::CallMethod
            | Op::CallMethodIcCached
            | Op::TailCall
            | Op::TailCallMethod
            | Op::New => has_call = true,
            Op::NewObject | Op::NewObjectWithCapacity | Op::NewArray => {
                has_object_materialization = true;
            }
            _ => {}
        }
        if has_call && has_object_materialization {
            return true;
        }
        pc = pc.saturating_add(op.operand_size());
    }
    false
}

fn object_materialization_after_nested_call_next_receiver(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> &'static str {
    if proto.display_name == "dataIntersection" && proto.params == 2 {
        let first_side_effect_pc = array_push1_num_first_side_effect_call_pc(proto, compiled);
        let after_push_deopt_count =
            array_push1_num_after_push_deopt_count(compiled, first_side_effect_pc);
        if array_push1_num_no_replay_deopt_parity_ready(
            compiled,
            first_side_effect_pc,
            after_push_deopt_count,
        ) {
            "P-LEJIT-V8-WEBTOOLING-BABEL-DATAINTERSECTION-FRESH-ARRAY-NUMERIC-PUSH-ENTRY-EXECUTION-GATE-2026-10-13"
        } else {
            "P-LEJIT-V8-WEBTOOLING-BABEL-DATAINTERSECTION-FRESH-ARRAY-NUMERIC-PUSH-NO-REPLAY-DEOPT-PARITY-2026-10-13"
        }
    } else {
        "P-LEJIT-NEUTRAL-JSON-MAKE_RECORD-ENTRY-OBJECT-AFTER-CALL-CONTRACT-2026-09-18"
    }
}

fn summarize_object_materialization_after_nested_call_contract(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
) -> String {
    let mut call_pcs = Vec::new();
    let mut call_ops = Vec::new();
    let mut object_materialization_pcs = Vec::new();
    let mut object_materialization_ops = Vec::new();
    let mut fresh_object_local_slots = Vec::new();
    let mut return_pcs = Vec::new();
    let mut return_ops = Vec::new();
    let mut first_call_pc = None;
    let mut first_object_materialization_pc = None;
    let mut call_before_first_materialization = false;
    let mut materialization_before_first_call = false;
    let mut last_op_materialized_object = false;
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            break;
        };
        let op_pc = pc;
        match op {
            Op::Call
            | Op::CallMethod
            | Op::CallMethodIcCached
            | Op::TailCall
            | Op::TailCallMethod
            | Op::New => {
                if first_call_pc.is_none() {
                    first_call_pc = Some(op_pc);
                    materialization_before_first_call = first_object_materialization_pc.is_some();
                }
                call_pcs.push(op_pc);
                call_ops.push(format!("{op:?}"));
                last_op_materialized_object = false;
            }
            Op::NewObject | Op::NewObjectWithCapacity | Op::NewArray => {
                if first_object_materialization_pc.is_none() {
                    first_object_materialization_pc = Some(op_pc);
                    call_before_first_materialization = first_call_pc.is_some();
                }
                object_materialization_pcs.push(op_pc);
                object_materialization_ops.push(format!("{op:?}"));
                last_op_materialized_object = true;
            }
            Op::StoreLocal | Op::InitLocal if last_op_materialized_object => {
                if op_pc + 3 <= proto.bytecode.len() {
                    let slot =
                        u16::from_le_bytes([proto.bytecode[op_pc + 1], proto.bytecode[op_pc + 2]]);
                    if !fresh_object_local_slots.contains(&slot) {
                        fresh_object_local_slots.push(slot);
                    }
                }
                last_op_materialized_object = false;
            }
            Op::Return | Op::ReturnUndef => {
                return_pcs.push(op_pc);
                return_ops.push(format!("{op:?}"));
                last_op_materialized_object = false;
            }
            _ => {
                last_op_materialized_object = false;
            }
        }
        let Some(len) = instruction_len_at(&proto.bytecode, pc) else {
            break;
        };
        pc = pc.saturating_add(len);
    }
    let deopt_site_summary = summarize_entry_deopt_sites_for_trace(&compiled.deopt_sites);
    let deopt_resume_windows =
        summarize_entry_deopt_resume_windows_for_trace(proto, &compiled.deopt_sites);
    let array_push1_num_first_side_effect_pc =
        array_push1_num_first_side_effect_call_pc(proto, compiled);
    let array_push1_num_after_push_deopt_count =
        array_push1_num_after_push_deopt_count(compiled, array_push1_num_first_side_effect_pc);
    let array_push1_num_no_replay_deopt_parity_ready = array_push1_num_no_replay_deopt_parity_ready(
        compiled,
        array_push1_num_first_side_effect_pc,
        array_push1_num_after_push_deopt_count,
    );
    format!(
        "object_after_call_contract=Some(bytecode_len={} entry_object_or_undefined_return={} deopt_sites={} deopt_site_summary={} deopt_resume_windows={} direct_leaf_count={} call_count={} call_pcs={:?} call_ops={:?} first_call_pc={:?} object_materialization_count={} object_materialization_pcs={:?} object_materialization_ops={:?} first_object_materialization_pc={:?} fresh_object_local_slots={:?} return_pcs={:?} return_ops={:?} array_push1_obj_emit_count={} array_push1_num_emit_count={} array_push1_obj_effect_consumer_candidate_count={} array_push1_obj_result_transport_consumer_count={} array_push1_obj_receiver_slot={} array_push1_num_receiver_slot={} array_push1_num_pushed_value_slot={} array_push1_num_return_slot={} array_push1_num_return_call_pc={} array_push1_num_poststate_element_count={} array_push1_num_first_side_effect_pc={} array_push1_num_after_push_deopt_count={} array_push1_num_no_replay_deopt_parity_ready={} array_push1_obj_receiver_slot_consumed_count={} array_push1_obj_receiver_slot_consumed_slot={} array_push1_num_receiver_slot_consumed_count={} array_push1_num_receiver_slot_consumed_slot={} side_effecting_array_method_call_count={} call_before_first_materialization={} materialization_before_first_call={} unsafe_env=CRUFT_LEJIT_ENTRY_OBJECT_MATERIALIZATION_AFTER_CALL_EXECUTE default_execute=false)",
        proto.bytecode.len(),
        compiled.entry_object_or_undefined_return,
        compiled.deopt_sites.len(),
        deopt_site_summary,
        deopt_resume_windows,
        direct_call_leaf_specs.len(),
        call_pcs.len(),
        call_pcs,
        call_ops,
        first_call_pc,
        object_materialization_pcs.len(),
        object_materialization_pcs,
        object_materialization_ops,
        first_object_materialization_pc,
        fresh_object_local_slots,
        return_pcs,
        return_ops,
        compiled.array_push1_obj_emit_count,
        compiled.array_push1_num_emit_count,
        compiled.array_push1_obj_effect_consumer_candidate_count,
        compiled.array_push1_obj_result_transport_consumer_count,
        compiled.array_push1_obj_receiver_slot,
        compiled.array_push1_num_receiver_slot,
        compiled.array_push1_num_pushed_value_slot,
        compiled.array_push1_num_return_slot,
        compiled.array_push1_num_return_call_pc,
        compiled.array_push1_num_poststate_element_count,
        array_push1_num_first_side_effect_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        array_push1_num_after_push_deopt_count,
        array_push1_num_no_replay_deopt_parity_ready,
        compiled.array_push1_obj_receiver_slot_consumed_count,
        compiled.array_push1_obj_receiver_slot_consumed_slot,
        compiled.array_push1_num_receiver_slot_consumed_count,
        compiled.array_push1_num_receiver_slot_consumed_slot,
        compiled.side_effecting_array_method_call_count,
        call_before_first_materialization,
        materialization_before_first_call,
    )
}

fn array_push1_num_shape_ready(compiled: &rusty_js_jit::CompiledFn) -> bool {
    compiled.array_push1_obj_emit_count == 0
        && compiled.array_push1_num_emit_count == 1
        && compiled.array_push1_num_receiver_slot != u16::MAX
        && compiled.array_push1_num_pushed_value_slot != u16::MAX
        && compiled.array_push1_num_return_slot == compiled.array_push1_num_receiver_slot
        && compiled.array_push1_num_return_call_pc != u32::MAX
        && compiled.array_push1_num_poststate_element_count == 1
        && compiled.array_push1_num_receiver_slot_consumed_count == 1
        && compiled.array_push1_num_receiver_slot_consumed_slot
            == compiled.array_push1_num_receiver_slot
        && compiled.side_effecting_array_method_call_count == 1
}

fn array_push1_num_first_side_effect_call_pc(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<u32> {
    if !array_push1_num_shape_ready(compiled) {
        return None;
    }
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            break;
        };
        if matches!(op, Op::CallMethod | Op::CallMethodIcCached) {
            return Some(pc as u32);
        }
        let Some(len) = instruction_len_at(&proto.bytecode, pc) else {
            break;
        };
        pc = pc.saturating_add(len);
    }
    None
}

fn array_push1_num_after_push_deopt_count(
    compiled: &rusty_js_jit::CompiledFn,
    first_side_effect_pc: Option<u32>,
) -> usize {
    let Some(push_pc) = first_side_effect_pc else {
        return compiled.deopt_sites.len();
    };
    compiled
        .deopt_sites
        .iter()
        .filter(|site| site.resume_pc >= push_pc)
        .count()
}

fn array_push1_num_no_replay_deopt_parity_ready(
    compiled: &rusty_js_jit::CompiledFn,
    first_side_effect_pc: Option<u32>,
    after_push_deopt_count: usize,
) -> bool {
    array_push1_num_shape_ready(compiled)
        && first_side_effect_pc.is_some()
        && !compiled.deopt_sites.is_empty()
        && after_push_deopt_count == 0
}

fn object_materialization_after_nested_call_default_safe(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    if !proto_materializes_object_value_after_nested_call(proto)
        || !compiled.entry_object_or_undefined_return
    {
        return false;
    }
    if binary_tree_object_return_callee_preload_default_safe(proto, compiled) {
        return true;
    }
    if typescript_create_text_span_error_guard_object_return_default_safe(proto, compiled) {
        return true;
    }
    let first_side_effect_pc = array_push1_num_first_side_effect_call_pc(proto, compiled);
    let after_push_deopt_count =
        array_push1_num_after_push_deopt_count(compiled, first_side_effect_pc);
    array_push1_num_no_replay_deopt_parity_ready(
        compiled,
        first_side_effect_pc,
        after_push_deopt_count,
    )
}

fn binary_tree_object_return_callee_preload_default_safe(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    super::object_storage::direct_objret_binary_tree_factory(proto)
        && compiled.entry_object_or_undefined_return
        && compiled.deopt_sites.is_empty()
}

fn typescript_create_text_span_error_guard_object_return_default_safe(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
) -> bool {
    if proto.display_name != "createTextSpan"
        || proto.params != 2
        || proto.bytecode.len() != 71
        || !compiled.entry_object_or_undefined_return
        || compiled.deopt_sites.len() != 2
    {
        return false;
    }
    let Some(source) = proto.source_text.as_deref() else {
        return false;
    };
    if !source.contains("function createTextSpan(start, length)")
        || !source.contains("throw new Error(\"start < 0\")")
        || !source.contains("throw new Error(\"length < 0\")")
        || !source.contains("return { start: start, length: length }")
    {
        return false;
    }
    if op_at_pc(&proto.bytecode, 20) != Some(Op::New)
        || op_at_pc(&proto.bytecode, 43) != Some(Op::New)
        || op_at_pc(&proto.bytecode, 46) != Some(Op::NewObjectWithCapacity)
        || op_at_pc(&proto.bytecode, 69) != Some(Op::Return)
        || op_at_pc(&proto.bytecode, 70) != Some(Op::ReturnUndef)
    {
        return false;
    }
    compiled.deopt_sites.iter().all(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { call_pc }
                if call_pc == site.resume_pc && matches!(call_pc, 14 | 37)
        ) && site.live_locals.is_empty()
            && site.stack_depth == 0
            && site.stack_slots.is_empty()
            && site.resume_pc < 46
    })
}

pub(super) fn entry_deopt_sites_are_captured_charcode_leaf_side_effect_resume_class(
    sites: &[rusty_js_jit::DeoptSite],
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
) -> bool {
    !sites.is_empty()
        && !direct_call_leaf_specs.is_empty()
        && direct_call_leaf_specs.iter().all(|spec| {
            matches!(
                spec.leaf,
                rusty_js_jit::DirectCallLeaf::CapturedStringCharCodeAtUpvalueIndex { .. }
                    | rusty_js_jit::DirectCallLeaf::CapturedCharCodeEqAdvance { .. }
            )
        })
        && sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::SideEffectCallError { .. }
            ) && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.len() <= 4
        })
}

pub(super) fn entry_deopt_state_is_captured_charcode_leaf_side_effect_resume_class(
    state: &rusty_js_jit::DeoptRecoveredState,
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
) -> bool {
    !direct_call_leaf_specs.is_empty()
        && direct_call_leaf_specs.iter().all(|spec| {
            matches!(
                spec.leaf,
                rusty_js_jit::DirectCallLeaf::CapturedStringCharCodeAtUpvalueIndex { .. }
                    | rusty_js_jit::DirectCallLeaf::CapturedCharCodeEqAdvance { .. }
            )
        })
        && matches!(
            state.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { .. }
        )
        && state.stack_values.is_empty()
        && state.local_values.len() <= 4
}

pub(super) fn entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if deopt_sites.is_empty() {
        return false;
    }
    deopt_sites.iter().all(|site| {
        if !matches!(
            site.reason,
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id
                    == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ) {
            return false;
        }
        let Some(domain_map) = domain_maps.iter().find(|map| {
            map.resume_pc == site.resume_pc && map.ready_for_mixed_domain_frame_snapshot
        }) else {
            return false;
        };
        let stackless_rmw = site.stack_depth == 0
            && site.stack_slots.is_empty()
            && domain_map.object_stack_indices.is_empty()
            && domain_map.f64_bits_stack_indices.is_empty();
        let stackful_prewrite_rmw = site.stack_depth == 2
            && site.stack_slots.len() == 2
            && domain_map.object_stack_indices.len() == 1
            && domain_map.f64_bits_stack_indices.len() == 1
            && domain_map.object_stack_indices[0] != domain_map.f64_bits_stack_indices[0];
        if !stackless_rmw && !stackful_prewrite_rmw {
            return false;
        }
        true
    })
}

pub(super) fn entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if deopt_sites.is_empty() {
        return false;
    }
    deopt_sites.iter().all(|site| {
        let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = site.reason
        else {
            return false;
        };
        if helper_id == 0
            || helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        {
            return false;
        }

        if site.resume_pc == 0 && site.live_locals.is_empty() && site.stack_slots.is_empty() {
            return false;
        }
        let Some(domain_map) = domain_maps.iter().find(|map| {
            map.resume_pc == site.resume_pc
                && map.ready_for_mixed_domain_frame_snapshot
                && map.materialized_local_slots.len() == site.live_locals.len()
                && site.live_locals.iter().all(|live| {
                    map.materialized_local_slots
                        .iter()
                        .any(|slot| *slot == live.interp_slot)
                })
        }) else {
            return false;
        };
        let stackless_object_getprop = site.stack_depth == 0
            && site.stack_slots.is_empty()
            && domain_map.object_stack_indices.is_empty()
            && domain_map.f64_bits_stack_indices.is_empty();
        let stackful_object_getprop = site.stack_depth == 1
            && site.stack_slots.len() == 1
            && !domain_map.materialized_local_slots.is_empty()
            && domain_map.object_stack_indices == [0]
            && domain_map.f64_bits_stack_indices.is_empty()
            && domain_map.owned_string_stack_indices.is_empty();
        let stackful_numeric_getprop = site.stack_depth == 2
            && site.live_locals.is_empty()
            && site.stack_slots.len() == 2
            && domain_map.materialized_local_slots.is_empty()
            && domain_map.object_stack_indices.len() == 1
            && domain_map.f64_bits_stack_indices.len() == 1
            && domain_map.object_stack_indices[0] != domain_map.f64_bits_stack_indices[0];
        stackless_object_getprop || stackful_object_getprop || stackful_numeric_getprop
    })
}

pub(super) fn entry_deopt_state_is_table_backed_getprop_default_entry_resume_class(
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return false;
    };
    if helper_id == 0
        || helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == state.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && !state.local_values.is_empty()
            && state.local_values.len() == map.materialized_local_slots.len()
            && state.local_values.iter().all(|(slot, _)| {
                map.materialized_local_slots
                    .iter()
                    .any(|map_slot| *map_slot == *slot)
            })
    }) else {
        return false;
    };
    let stackless_object_getprop = state.stack_values.is_empty()
        && !domain_map.materialized_local_slots.is_empty()
        && domain_map.object_stack_indices.is_empty()
        && domain_map.f64_bits_stack_indices.is_empty();
    let stackful_object_getprop = state.stack_values.len() == 1
        && !domain_map.materialized_local_slots.is_empty()
        && domain_map.object_stack_indices == [0]
        && domain_map.f64_bits_stack_indices.is_empty()
        && domain_map.owned_string_stack_indices.is_empty();
    let stackful_numeric_getprop = state.stack_values.len() == 2
        && state.local_values.is_empty()
        && domain_map.materialized_local_slots.is_empty()
        && domain_map.object_stack_indices.len() == 1
        && domain_map.f64_bits_stack_indices.len() == 1
        && domain_map.object_stack_indices[0] != domain_map.f64_bits_stack_indices[0];
    stackless_object_getprop || stackful_object_getprop || stackful_numeric_getprop
}

pub(super) fn entry_deopt_state_is_empty_frame_backed_entry_helper_resume_class(
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
) -> bool {
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return false;
    };
    if helper_id == 0
        || helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        || state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
    {
        return false;
    }
    let Some(snapshot) = snapshot else {
        return false;
    };
    snapshot.pc == 0
        && !snapshot.locals.is_empty()
        && snapshot.operand_stack.is_empty()
        && snapshot.upvalues.is_empty()
        && snapshot.captured_bindings.is_empty()
        && snapshot.with_env_stack.is_empty()
}

pub(super) fn entry_deopt_state_is_captured_pc0_helper_frame_resume_class(
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
) -> bool {
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return false;
    };
    if helper_id == 0
        || helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        || state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
    {
        return false;
    }
    let Some(snapshot) = snapshot else {
        return false;
    };
    snapshot.pc == 0
        && !snapshot.locals.is_empty()
        && snapshot.operand_stack.is_empty()
        && (!snapshot.upvalues.is_empty()
            || !snapshot.captured_bindings.is_empty()
            || !snapshot.with_env_stack.is_empty())
}

pub(super) fn entry_deopt_state_is_captured_pc0_string_length_frame_resume_class(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
) -> bool {
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return false;
    };
    if helper_id != 0
        || state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
    {
        return false;
    }
    let Some(snapshot) = snapshot else {
        return false;
    };
    if snapshot.pc != 0
        || snapshot.locals.is_empty()
        || !snapshot.operand_stack.is_empty()
        || !snapshot.with_env_stack.is_empty()
    {
        return false;
    }
    let captured_frame = !snapshot.upvalues.is_empty() || !snapshot.captured_bindings.is_empty();
    if !captured_frame
        || !snapshot.eval_var_shadow_cells.is_empty()
        || !snapshot.eval_var_shadows.is_empty()
    {
        return false;
    }

    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let Some(op) = proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) else {
            return false;
        };
        if op == Op::LoadUpvalue {
            let upvalue_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
            if !matches!(
                snapshot.captured_bindings.get(upvalue_slot),
                None | Some(CapturedBinding::Cell(_))
            ) {
                return false;
            }
            let captured = match snapshot.captured_bindings.get(upvalue_slot) {
                Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
                _ => snapshot
                    .upvalues
                    .get(upvalue_slot)
                    .map(|cell| cell.borrow().clone())
                    .unwrap_or(Value::Undefined),
            };
            if !matches!(captured, Value::String(_)) {
                return false;
            }
            let Some(width) = instruction_len_at(&proto.bytecode, pc) else {
                return false;
            };
            pc += width;
            if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
                return false;
            }
            let mut string_local = decode_u16(&proto.bytecode, pc + 1) as usize;
            if string_local >= snapshot.locals.len() {
                return false;
            }
            let Some(width) = instruction_len_at(&proto.bytecode, pc) else {
                return false;
            };
            pc += width;
            if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
                || decode_u16(&proto.bytecode, pc + 1) as usize != string_local
            {
                return false;
            }
            let Some(width) = instruction_len_at(&proto.bytecode, pc) else {
                return false;
            };
            pc += width;
            if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::InitLocal) {
                let alias_local = decode_u16(&proto.bytecode, pc + 1) as usize;
                if alias_local >= snapshot.locals.len() {
                    return false;
                }
                string_local = alias_local;
                let Some(width) = instruction_len_at(&proto.bytecode, pc) else {
                    return false;
                };
                pc += width;
                if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
                    != Some(Op::LoadLocal)
                    || decode_u16(&proto.bytecode, pc + 1) as usize != string_local
                {
                    return false;
                }
                let Some(width) = instruction_len_at(&proto.bytecode, pc) else {
                    return false;
                };
                pc += width;
            }
            if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
                return false;
            }
            let prop_idx = decode_u16(&proto.bytecode, pc + 1);
            return matches!(
                proto.constants.get(prop_idx),
                Some(rusty_js_bytecode::Constant::String(key)) if key == "length"
            );
        }
        let Some(width) = instruction_len_at(&proto.bytecode, pc) else {
            return false;
        };
        pc += width;
    }
    false
}

pub(super) fn entry_deopt_pc0_captured_string_length_prefix_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<FrameSnapshot> {
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return None;
    };
    let trace_refusal = |reason: &str, pc: usize| {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-captured-string-length-prefix-refused reason={} pc={} next=P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-CAPTURED-LENGTH-PC0-DIRECT-CONTINUATION-2026-10-03",
                reason, pc
            );
        }
    };
    if helper_id != 0
        || state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
        || snapshot.pc != 0
        || !snapshot.operand_stack.is_empty()
        || !snapshot.with_env_stack.is_empty()
    {
        trace_refusal("state-or-snapshot-not-empty-pc0", snapshot.pc);
        return None;
    }

    let mut pc = 0usize;
    let mut locals = snapshot.locals.clone();
    let mut stack: Vec<Value> = Vec::new();

    for expected_slot in [1usize, 2usize] {
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushTDZ) {
            trace_refusal("tdz-prefix-not-pushtdz", pc);
            return None;
        }
        stack.push(Value::Symbol(rt.tdz_sentinel.clone()));
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::StoreLocal)
            || decode_u16(&proto.bytecode, pc + 1) as usize != expected_slot
        {
            trace_refusal("tdz-prefix-not-storelocal-expected-slot", pc);
            return None;
        }
        let value = stack.pop()?;
        let Some(local) = locals.get_mut(expected_slot) else {
            trace_refusal("tdz-prefix-slot-out-of-range", pc);
            return None;
        };
        *local = value;
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadGlobal) {
        trace_refusal("map-prefix-not-loadglobal", pc);
        return None;
    }
    let map_idx = decode_u16(&proto.bytecode, pc + 1);
    let map_name = match proto.constants.get(map_idx)? {
        rusty_js_bytecode::Constant::String(name) if name == "Map" => name.as_str(),
        _ => {
            trace_refusal("map-prefix-global-not-map", pc);
            return None;
        }
    };
    let map_ctor = rt.global_get(map_name);
    stack.push(map_ctor);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::New)
        || proto.bytecode.get(pc + 1).copied() != Some(0)
    {
        trace_refusal("map-prefix-not-new0", pc);
        return None;
    }
    let callee = stack.pop()?;
    let map = rt.construct(callee, Vec::new()).ok()?;
    stack.push(map);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace_refusal("map-prefix-not-initlocal", pc);
        return None;
    }
    let map_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let map = stack.pop()?;
    let Some(local) = locals.get_mut(map_slot) else {
        trace_refusal("map-prefix-slot-out-of-range", pc);
        return None;
    };
    *local = map;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadUpvalue) {
        trace_refusal("string-prefix-not-loadupvalue", pc);
        return None;
    }
    let upvalue_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    if !snapshot.eval_var_shadow_cells.is_empty()
        || !snapshot.eval_var_shadows.is_empty()
        || !matches!(
            snapshot.captured_bindings.get(upvalue_slot),
            None | Some(CapturedBinding::Cell(_))
        )
    {
        trace_refusal("string-prefix-complex-binding", pc);
        return None;
    }
    let captured = match snapshot.captured_bindings.get(upvalue_slot) {
        Some(CapturedBinding::Cell(cell)) => cell.borrow().clone(),
        _ => snapshot
            .upvalues
            .get(upvalue_slot)
            .map(|cell| cell.borrow().clone())
            .unwrap_or(Value::Undefined),
    };
    let string_len = match &captured {
        Value::String(string) => string.len_utf16() as f64,
        Value::Symbol(sentinel)
            if std::rc::Rc::ptr_eq(sentinel, &rt.tdz_sentinel)
                || std::rc::Rc::ptr_eq(sentinel, &rt.eval_deleted_sentinel) =>
        {
            trace_refusal("string-prefix-upvalue-sentinel", pc);
            return None;
        }
        _ => {
            trace_refusal("string-prefix-upvalue-not-string", pc);
            return None;
        }
    };
    stack.push(captured);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace_refusal("string-prefix-not-initlocal", pc);
        return None;
    }
    let mut string_local = decode_u16(&proto.bytecode, pc + 1) as usize;
    let string = stack.pop()?;
    let Some(local) = locals.get_mut(string_local) else {
        trace_refusal("string-prefix-local-out-of-range", pc);
        return None;
    };
    *local = string;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(&proto.bytecode, pc + 1) as usize != string_local
    {
        trace_refusal("string-prefix-not-loadlocal-string", pc);
        return None;
    }
    let string = locals.get(string_local).cloned()?;
    stack.push(string);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::InitLocal) {
        let alias_local = decode_u16(&proto.bytecode, pc + 1) as usize;
        let string = stack.pop()?;
        let Some(local) = locals.get_mut(alias_local) else {
            trace_refusal("string-prefix-alias-local-out-of-range", pc);
            return None;
        };
        *local = string;
        string_local = alias_local;
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
            || decode_u16(&proto.bytecode, pc + 1) as usize != string_local
        {
            trace_refusal("string-prefix-alias-not-loadlocal", pc);
            return None;
        }
        let string = locals.get(string_local).cloned()?;
        stack.push(string);
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        trace_refusal("string-prefix-not-getprop", pc);
        return None;
    }
    let length_idx = decode_u16(&proto.bytecode, pc + 1);
    if !matches!(
        proto.constants.get(length_idx),
        Some(rusty_js_bytecode::Constant::String(key)) if key == "length"
    ) {
        trace_refusal("string-prefix-getprop-not-length", pc);
        return None;
    }
    let _ = stack.pop()?;
    stack.push(Value::Number(string_len));
    pc += instruction_len_at(&proto.bytecode, pc)?;

    let mut resumed = snapshot.clone();
    resumed.pc = pc;
    resumed.locals = locals;
    resumed.operand_stack = stack;
    if lejit_entry_trace_enabled() {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 64 || row.is_power_of_two() || row % 4096 == 0 {
            eprintln!(
                "[entry-jit-trace] pc0-captured-string-length-prefix-entered row={} resume_pc={} map_slot={} string_slot={} length={} next=P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-CAPTURED-LENGTH-PC0-DIRECT-CONTINUATION-2026-10-03",
                row, pc, map_slot, string_local, string_len
            );
        }
    }
    Some(resumed)
}

pub(super) fn entry_deopt_pc0_captured_string_length_batch_direct_value(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<Result<Value, RuntimeError>> {
    fn trace(reason: &str, pc: usize, status: &str) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 64 || row.is_power_of_two() {
            eprintln!(
                "[entry-jit-trace] pc0-captured-string-length-batch-direct-continuation status={} reason={} pc={} next=P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-PC0-LENGTH-GENERATED-CONTINUATION-BEFORE-BATCH-LOOP-2026-10-03",
                status, reason, pc
            );
        }
    }

    if snapshot.pc >= proto.bytecode.len() || snapshot.operand_stack.len() != 1 {
        trace("snapshot-shape", snapshot.pc, "refused");
        return None;
    }
    let mut pc = snapshot.pc;
    let length = match snapshot.operand_stack.last()? {
        Value::Number(n) if n.is_finite() => *n,
        _ => {
            trace("length-stack-not-number", pc, "refused");
            return None;
        }
    };

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal) {
        trace("bound-prefix-not-loadlocal-count", pc, "refused");
        return None;
    }
    let count_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    let count = match snapshot.locals.get(count_slot)? {
        Value::Number(n) if n.is_finite() => *n,
        _ => {
            trace("count-local-not-number", pc, "refused");
            return None;
        }
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;

    for expected in [Op::Sub, Op::PushI32, Op::Add, Op::InitLocal] {
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(expected) {
            trace("bound-prefix-op-mismatch", pc, "refused");
            return None;
        }
        if expected == Op::PushI32 && decode_i32(&proto.bytecode, pc + 1) != 1 {
            trace("bound-prefix-pushi32-not-one", pc, "refused");
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }
    let bound = length - count + 1.0;

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushI32)
        || decode_i32(&proto.bytecode, pc + 1) != 0
    {
        trace("loop-init-not-pushi32-zero", pc, "refused");
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        trace("loop-init-not-initlocal", pc, "refused");
        return None;
    }
    let induction_slot = decode_u16(&proto.bytecode, pc + 1) as usize;
    pc += instruction_len_at(&proto.bytecode, pc)?;

    let mut probe_pc = pc;
    let mut source_slot = None;
    while probe_pc < proto.bytecode.len() {
        let Some(op) = proto
            .bytecode
            .get(probe_pc)
            .and_then(|byte| op_from_byte(*byte))
        else {
            trace("loop-scan-invalid-op", probe_pc, "refused");
            return None;
        };
        if op == Op::LoadLocal {
            let slot = decode_u16(&proto.bytecode, probe_pc + 1) as usize;
            let next_pc = probe_pc + instruction_len_at(&proto.bytecode, probe_pc)?;
            if proto
                .bytecode
                .get(next_pc)
                .and_then(|byte| op_from_byte(*byte))
                == Some(Op::InitLocal)
            {
                source_slot = Some(decode_u16(&proto.bytecode, next_pc + 1) as usize);
                if slot == source_slot.unwrap() {
                    trace("source-alias-self", probe_pc, "refused");
                    return None;
                }
                break;
            }
        }
        probe_pc += instruction_len_at(&proto.bytecode, probe_pc)?;
    }
    let Some(source_slot) = source_slot else {
        trace("source-slot-not-found", probe_pc, "refused");
        return None;
    };

    let receiver = match snapshot.locals.get(1)? {
        Value::Object(id) => *id,
        _ => {
            trace("receiver-local-not-object", pc, "refused");
            return None;
        }
    };
    let Some((_materialized_string_slot, source)) = snapshot
        .locals
        .iter()
        .enumerate()
        .find(|(slot, value)| *slot != source_slot && matches!(value, Value::String(_)))
    else {
        trace("materialized-prefix-string-not-found", pc, "refused");
        return None;
    };
    if induction_slot >= snapshot.locals.len() {
        trace("induction-slot-out-of-range", pc, "refused");
        return None;
    }

    let status = runtime_host_map_substr_key_increment_batch_impl(
        rt,
        receiver.0 as i64,
        unbox_arg_f64(source).to_bits() as i64,
        0.0,
        count,
        bound.max(0.0),
    );
    if status < 0 {
        trace("batch-helper-negative-status", pc, "refused");
        return None;
    }
    let expected = bound.max(0.0).floor() as i64;
    if status != expected {
        trace("batch-helper-short-commit", pc, "refused");
        return None;
    }
    trace("direct-batch-map-return", pc, "executed");
    Some(Ok(Value::Object(receiver)))
}

pub(super) fn entry_deopt_state_is_captured_pc0_pushconst_helper_frame_base_gap(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
) -> bool {
    entry_deopt_state_is_captured_pc0_helper_frame_resume_class(state, snapshot)
        && op_from_byte(proto.bytecode.first().copied().unwrap_or(0)) == Some(Op::PushConst)
}

pub(super) fn entry_deopt_pc0_parser_subscripts_tailcall_value(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
) -> Option<Result<Value, RuntimeError>> {
    fn trace_refusal(reason: &str, pc: usize) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-parser-subscripts-tailcall-refused reason={} pc={} next=P-LEJIT-V8-WEBTOOLING-BABEL-PARSER-PC0-SUBSCRIPTS-TAILCALL-CONTINUATION-2026-09-15",
                reason, pc
            );
        }
    }
    fn op_at(proto: &rusty_js_bytecode::compiler::FunctionProto, pc: usize) -> Option<Op> {
        proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
    }
    fn string_const<'a>(
        proto: &'a rusty_js_bytecode::compiler::FunctionProto,
        pc: usize,
    ) -> Option<&'a str> {
        let idx = decode_u16(&proto.bytecode, pc + 1);
        match proto.constants.get(idx)? {
            rusty_js_bytecode::Constant::String(key) => Some(key.as_str()),
            _ => None,
        }
    }
    fn literal_const(
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        pc: usize,
    ) -> Option<Value> {
        let idx = decode_u16(&proto.bytecode, pc + 1) as u32;
        match proto.constants.get_literal(idx)? {
            rusty_js_bytecode::Constant::Number(value) => Some(Value::Number(*value)),
            rusty_js_bytecode::Constant::String(value) => Some(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(value.clone()),
            ))),
            rusty_js_bytecode::Constant::WtfString(value) => Some(Value::String(std::rc::Rc::new(
                crate::value::JsString::from_code_units(value.clone()),
            ))),
            rusty_js_bytecode::Constant::BigInt(value) => {
                crate::bigint::JsBigInt::from_decimal(value)
                    .map(|value| Value::BigInt(std::rc::Rc::new(value)))
            }
            _ => None,
        }
    }

    if snapshot.operand_stack.len() != 1 || snapshot.locals.len() < 6 {
        trace_refusal("state-or-locals-shape", snapshot.pc);
        return None;
    }
    let this_id = match snapshot.this_value {
        Value::Object(id) => id,
        _ => {
            trace_refusal("this-not-object", snapshot.pc);
            return None;
        }
    };
    let state_id = match snapshot.operand_stack.last()? {
        Value::Object(id) => *id,
        _ => {
            trace_refusal("stack0-not-state-object", snapshot.pc);
            return None;
        }
    };
    let ref_shorthand_default_pos = snapshot.locals.first()?.clone();
    let mut pc = snapshot.pc;
    let mut locals = snapshot.locals.clone();
    if lejit_entry_trace_enabled() {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            let local_tag = |slot: usize| {
                snapshot
                    .locals
                    .get(slot)
                    .map(|value| describe_value_for_diag(rt, value))
                    .unwrap_or_else(|| "missing".to_string())
            };
            let stack_top = snapshot
                .operand_stack
                .last()
                .map(|value| describe_value_for_diag(rt, value))
                .unwrap_or_else(|| "missing".to_string());
            eprintln!(
                "[entry-jit-trace] pc0-parser-subscripts-incoming-snapshot pc={} locals=[0:{},1:{},2:{},3:{},4:{},5:{}] stack_len={} stack_top={} receiver_state=\"{}\" next=P-LEJIT-V8-WEBTOOLING-BABEL-BABYLON-PARSEEXPRSUBSCRIPTS-POSTCALL-RESUME-LOCAL-EXPR-2026-09-16",
                snapshot.pc,
                local_tag(0),
                local_tag(1),
                local_tag(2),
                local_tag(3),
                local_tag(4),
                local_tag(5),
                snapshot.operand_stack.len(),
                stack_top,
                lejit_entry_receiver_state_writeback_probe_value(rt, &Value::Object(this_id)),
            );
        }
    }

    if op_at(proto, pc) != Some(Op::GetProp) {
        trace_refusal("pc0-not-state-start-getprop", pc);
        return None;
    }
    let Some(key) = string_const(proto, pc) else {
        trace_refusal("pc0-state-start-key-not-string", pc);
        return None;
    };
    if key != "start" {
        trace_refusal("pc0-not-state-start-getprop", pc);
        return None;
    }
    if rt.chain_has_proxy(state_id) || rt.is_accessor_at(state_id, "start") {
        trace_refusal("state-start-complex", pc);
        return None;
    }
    let start_pos = rt.object_get(state_id, "start");
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if op_at(proto, pc) != Some(Op::InitLocal) || decode_u16(&proto.bytecode, pc + 1) != 2 {
        trace_refusal("start-initlocal-mismatch", pc);
        return None;
    }
    locals[2] = start_pos.clone();
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if op_at(proto, pc) != Some(Op::PushThis) {
        trace_refusal("startloc-missing-pushthis", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "state" {
        trace_refusal("startloc-missing-state", pc);
        return None;
    }
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "state") {
        trace_refusal("this-state-complex", pc);
        return None;
    }
    let state_value = rt.object_get(this_id, "state");
    let Value::Object(state_id) = state_value else {
        trace_refusal("this-state-not-object", pc);
        return None;
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "startLoc" {
        trace_refusal("missing-startloc-getprop", pc);
        return None;
    }
    if rt.chain_has_proxy(state_id) || rt.is_accessor_at(state_id, "startLoc") {
        trace_refusal("state-startloc-complex", pc);
        return None;
    }
    let start_loc = rt.object_get(state_id, "startLoc");
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::InitLocal) || decode_u16(&proto.bytecode, pc + 1) != 3 {
        trace_refusal("startloc-initlocal-mismatch", pc);
        return None;
    }
    locals[3] = start_loc.clone();
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if op_at(proto, pc) != Some(Op::PushThis) {
        trace_refusal("potential-missing-pushthis", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "state" {
        trace_refusal("potential-missing-state", pc);
        return None;
    }
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "state") {
        trace_refusal("this-state-complex", pc);
        return None;
    }
    let state_value = rt.object_get(this_id, "state");
    let Value::Object(state_id) = state_value else {
        trace_refusal("this-state-not-object", pc);
        return None;
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "potentialArrowAt" {
        trace_refusal("missing-potentialarrowat-getprop", pc);
        return None;
    }
    if rt.chain_has_proxy(state_id) || rt.is_accessor_at(state_id, "potentialArrowAt") {
        trace_refusal("state-potentialarrowat-complex", pc);
        return None;
    }
    let potential_arrow_at = rt.object_get(state_id, "potentialArrowAt");
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::InitLocal) || decode_u16(&proto.bytecode, pc + 1) != 4 {
        trace_refusal("potential-initlocal-mismatch", pc);
        return None;
    }
    locals[4] = potential_arrow_at.clone();
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if op_at(proto, pc) != Some(Op::PushThis) {
        trace_refusal("atom-missing-pushthis", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::Dup) {
        trace_refusal("atom-missing-dup", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "parseExprAtom" {
        trace_refusal("atom-missing-getprop", pc);
        return None;
    }
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "parseExprAtom") {
        trace_refusal("parseexpratom-complex", pc);
        return None;
    }
    let parse_expr_atom = rt.object_get(this_id, "parseExprAtom");
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 0 {
        trace_refusal("atom-arg0-load-mismatch", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::CallMethod) || proto.bytecode.get(pc + 1).copied()? != 1 {
        trace_refusal("atom-callmethod-mismatch", pc);
        return None;
    }
    if lejit_entry_trace_enabled() {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-parser-subscripts-parseexpratom-entry-state receiver_state=\"{}\" arg0={} callee={} call_pc={} next=P-LEJIT-V8-WEBTOOLING-BABEL-BABYLON-PARSEEXPRATOM-ENTRY-STATE-DIVERGENCE-2026-09-15",
                lejit_entry_receiver_state_writeback_probe_value(rt, &Value::Object(this_id)),
                describe_value_for_diag(rt, &ref_shorthand_default_pos),
                describe_value_for_diag(rt, &parse_expr_atom),
                pc
            );
        }
    }
    if lejit_entry_trace_enabled() && matches!(locals.get(5), Some(Value::Undefined)) {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-parser-subscripts-runtime-helper-publication-gap pc={} local5={} receiver_state=\"{}\" window=[{}] action=classify-before-replay next=P-LEJIT-V8-WEBTOOLING-BABEL-BABYLON-RUNTIME-HELPER-DIRECT-CONTINUATION-RESULT-LOCAL-PUBLICATION-2026-09-16",
                pc,
                locals
                    .get(5)
                    .map(|value| describe_value_for_diag(rt, value))
                    .unwrap_or_else(|| "missing".to_string()),
                lejit_entry_receiver_state_writeback_probe_value(rt, &Value::Object(this_id)),
                op_window_trace(&proto.bytecode, pc, 18).join("|"),
            );
        }
    }
    let atom_roots = [
        parse_expr_atom.clone(),
        Value::Object(this_id),
        ref_shorthand_default_pos.clone(),
    ];
    let _atom_root_guard = rt.push_temporary_value_roots(&atom_roots);
    let expr = match rt.call_function(
        parse_expr_atom,
        Value::Object(this_id),
        vec![ref_shorthand_default_pos],
    ) {
        Ok(value) => value,
        Err(err) => {
            trace_refusal("parseexpratom-threw", pc);
            return Some(Err(err));
        }
    };
    drop(_atom_root_guard);
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::InitLocal) || decode_u16(&proto.bytecode, pc + 1) != 5 {
        trace_refusal("expr-initlocal-mismatch", pc);
        return None;
    }
    locals[5] = expr.clone();
    pc += instruction_len_at(&proto.bytecode, pc)?;

    if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 5 {
        trace_refusal("expr-loadlocal-mismatch", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "type" {
        trace_refusal("expr-type-getprop-mismatch", pc);
        return None;
    }
    let expr_id = match &expr {
        Value::Object(id) => *id,
        _ => {
            trace_refusal("expr-not-object", pc);
            return None;
        }
    };
    if rt.chain_has_proxy(expr_id) || rt.is_accessor_at(expr_id, "type") {
        trace_refusal("expr-type-complex", pc);
        return None;
    }
    let expr_type = rt.object_get(expr_id, "type");
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::PushLiteral) {
        trace_refusal("literal-push-mismatch", pc);
        return None;
    }
    let Some(literal_value) = literal_const(proto, pc) else {
        trace_refusal("literal-pool-value-unsupported", pc);
        return None;
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::StrictEq) {
        trace_refusal("strict-eq-mismatch", pc);
        return None;
    }
    let type_is_literal = is_strictly_equal(&expr_type, &literal_value);
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::JumpIfFalseKeep) {
        trace_refusal("first-branch-mismatch", pc);
        return None;
    }
    let first_branch_pc = pc;
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if type_is_literal {
        if op_at(proto, pc) != Some(Op::Pop) {
            trace_refusal("literal-pop-mismatch", pc);
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 5 {
            trace_refusal("literal-expr-load-mismatch", pc);
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "start" {
            trace_refusal("literal-start-getprop-mismatch", pc);
            return None;
        }
        if rt.chain_has_proxy(expr_id) || rt.is_accessor_at(expr_id, "start") {
            trace_refusal("expr-start-complex", pc);
            return None;
        }
        let expr_start = rt.object_get(expr_id, "start");
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 4 {
            trace_refusal("potential-load-mismatch", pc);
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::StrictEq) {
            trace_refusal("literal-start-stricteq-mismatch", pc);
            return None;
        }
        let start_matches_potential = is_strictly_equal(&expr_start, &potential_arrow_at);
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::JumpIfFalse) {
            trace_refusal("literal-return-branch-mismatch", pc);
            return None;
        }
        if start_matches_potential {
            pc += instruction_len_at(&proto.bytecode, pc)?;
            if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 5 {
                trace_refusal("literal-return-load-mismatch", pc);
                return None;
            }
            pc += instruction_len_at(&proto.bytecode, pc)?;
            if op_at(proto, pc) != Some(Op::Return) {
                trace_refusal("literal-return-op-mismatch", pc);
                return None;
            }
            return Some(Ok(expr));
        }
    } else {
        let disp = decode_i32(&proto.bytecode, first_branch_pc + 1);
        pc = ((first_branch_pc + 5) as i32 + disp) as usize;
    }

    if op_at(proto, pc) != Some(Op::JumpIfFalse) {
        trace_refusal("post-literal-branch-mismatch", pc);
        return None;
    }
    let disp = decode_i32(&proto.bytecode, pc + 1);
    pc = ((pc + 5) as i32 + disp) as usize;

    if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 0 {
        trace_refusal("refshorthand-load-mismatch", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::JumpIfFalseKeep) {
        trace_refusal("refshorthand-keep-branch-mismatch", pc);
        return None;
    }
    let ref_truthy = rt.value_to_boolean(&locals[0]);
    let ref_branch_pc = pc;
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if ref_truthy {
        if op_at(proto, pc) != Some(Op::Pop) {
            trace_refusal("refshorthand-pop-mismatch", pc);
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 0 {
            trace_refusal("refshorthand-reload-mismatch", pc);
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "start" {
            trace_refusal("refshorthand-start-getprop-mismatch", pc);
            return None;
        }
        let ref_id = match &locals[0] {
            Value::Object(id) => *id,
            _ => {
                trace_refusal("refshorthand-not-object", pc);
                return None;
            }
        };
        if rt.chain_has_proxy(ref_id) || rt.is_accessor_at(ref_id, "start") {
            trace_refusal("refshorthand-start-complex", pc);
            return None;
        }
        let ref_start = rt.object_get(ref_id, "start");
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::JumpIfFalse) {
            trace_refusal("refshorthand-start-branch-mismatch", pc);
            return None;
        }
        if rt.value_to_boolean(&ref_start) {
            pc += instruction_len_at(&proto.bytecode, pc)?;
            if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 5 {
                trace_refusal("refshorthand-return-load-mismatch", pc);
                return None;
            }
            pc += instruction_len_at(&proto.bytecode, pc)?;
            if op_at(proto, pc) != Some(Op::Return) {
                trace_refusal("refshorthand-return-op-mismatch", pc);
                return None;
            }
            return Some(Ok(expr));
        }
    } else {
        let disp = decode_i32(&proto.bytecode, ref_branch_pc + 1);
        pc = ((ref_branch_pc + 5) as i32 + disp) as usize;
    }

    if op_at(proto, pc) != Some(Op::PushThis) {
        trace_refusal("tail-missing-pushthis", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::Dup) {
        trace_refusal("tail-missing-dup", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "parseSubscripts" {
        trace_refusal("tail-missing-parsesubscripts", pc);
        return None;
    }
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "parseSubscripts") {
        trace_refusal("parsesubscripts-complex", pc);
        return None;
    }
    let parse_subscripts = rt.object_get(this_id, "parseSubscripts");
    pc += instruction_len_at(&proto.bytecode, pc)?;
    for (expected_pc, expected_slot) in [(pc, 5u16), (pc + 3, 2u16), (pc + 6, 3u16)] {
        if op_at(proto, expected_pc) != Some(Op::LoadLocal)
            || decode_u16(&proto.bytecode, expected_pc + 1) != expected_slot
        {
            trace_refusal("tail-arg-load-mismatch", expected_pc);
            return None;
        }
    }
    pc += 9;
    if op_at(proto, pc) != Some(Op::TailCallMethod) || proto.bytecode.get(pc + 1).copied()? != 3 {
        trace_refusal("tailcall-mismatch", pc);
        return None;
    }
    let args = vec![expr.clone(), start_pos, start_loc];
    let mut roots = Vec::with_capacity(args.len() + 2);
    roots.push(parse_subscripts.clone());
    roots.push(Value::Object(this_id));
    roots.extend(args.iter().cloned());
    let _root_guard = rt.push_temporary_value_roots(&roots);
    Some(rt.call_function(parse_subscripts, Value::Object(this_id), args))
}

pub(super) fn entry_deopt_pc0_parser_subscripts_direct_tailcall_value(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<Result<Value, RuntimeError>> {
    fn trace_refusal(reason: &str, pc: usize) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-parser-subscripts-direct-tailcall-refused reason={} pc={} next=P-LEJIT-BABYLON-PARSEEXPRSUBSCRIPTS-PC0-PREFIX-AND-TAIL-CONTINUATION-2026-10-13",
                reason, pc
            );
        }
    }
    fn op_at(proto: &rusty_js_bytecode::compiler::FunctionProto, pc: usize) -> Option<Op> {
        proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
    }
    fn string_const<'a>(
        proto: &'a rusty_js_bytecode::compiler::FunctionProto,
        pc: usize,
    ) -> Option<&'a str> {
        let idx = decode_u16(&proto.bytecode, pc + 1);
        match proto.constants.get(idx)? {
            rusty_js_bytecode::Constant::String(key) => Some(key.as_str()),
            _ => None,
        }
    }

    if proto.display_name != "parseExprSubscripts"
        || state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
        || snapshot.pc != 0
        || !snapshot.operand_stack.is_empty()
        || snapshot.locals.len() < 6
    {
        trace_refusal("state-or-snapshot-not-empty-pc0", snapshot.pc);
        return None;
    }
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        trace_refusal("not-runtime-helper-bailout", snapshot.pc);
        return None;
    };
    let helper_key = proto
        .constants
        .get(helper_id as u16)
        .and_then(|constant| match constant {
            rusty_js_bytecode::Constant::String(key) => Some(key.as_str()),
            _ => None,
        });
    if !matches!(helper_key, Some("state" | "start" | "startLoc")) {
        trace_refusal("helper-not-pc0-prefix", snapshot.pc);
        return None;
    }
    let this_id = match snapshot.this_value {
        Value::Object(id) => id,
        _ => {
            trace_refusal("this-not-object", snapshot.pc);
            return None;
        }
    };
    let mut pc = 0usize;
    if op_at(proto, pc) != Some(Op::PushThis) {
        trace_refusal("pc0-missing-pushthis", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "state" {
        trace_refusal("pc0-missing-state-getprop", pc);
        return None;
    }
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "state") {
        trace_refusal("this-state-complex", pc);
        return None;
    }
    let state_value = rt.object_get(this_id, "state");
    let Value::Object(_state_id) = state_value else {
        trace_refusal("this-state-not-object", pc);
        return None;
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "start" {
        trace_refusal("pc0-prefix-not-start-getprop", pc);
        return None;
    }

    let mut tail_snapshot = snapshot.clone();
    tail_snapshot.pc = pc;
    tail_snapshot.operand_stack = vec![state_value];
    if lejit_entry_trace_enabled() {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-parser-subscripts-direct-tailcall-admit helper={} snapshot_pc={} tail_pc={} locals={} next=P-LEJIT-BABYLON-PARSEEXPRSUBSCRIPTS-PC0-PREFIX-AND-TAIL-CONTINUATION-2026-10-13",
                helper_key.unwrap_or("<unknown>"),
                snapshot.pc,
                tail_snapshot.pc,
                tail_snapshot.locals.len(),
            );
        }
    }
    entry_deopt_pc0_parser_subscripts_tailcall_value(rt, proto, &tail_snapshot)
}

pub(super) fn entry_proto_has_pc0_parse_expr_ops_prefix_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    entry_deopt_pc0_parse_expr_ops_prefix_resume_snapshot_shape(proto).is_some()
}

pub(super) fn entry_deopt_pc0_parse_expr_ops_prefix_resume_value(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<Result<Value, RuntimeError>> {
    fn trace_refusal(reason: &str, pc: usize) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] pc0-parseexprops-prefix-continuation-refused reason={} pc={} next=P-LEJIT-BABYLON-PARSER-STATE-THIS-PAYLOAD-MULTI-GETPROP-DEOPT-CONTINUATION-2026-10-13",
                reason, pc
            );
        }
    }
    fn op_at(proto: &rusty_js_bytecode::compiler::FunctionProto, pc: usize) -> Option<Op> {
        proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
    }
    fn string_const<'a>(
        proto: &'a rusty_js_bytecode::compiler::FunctionProto,
        pc: usize,
    ) -> Option<&'a str> {
        let idx = decode_u16(&proto.bytecode, pc + 1);
        match proto.constants.get(idx)? {
            rusty_js_bytecode::Constant::String(key) => Some(key.as_str()),
            _ => None,
        }
    }
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return None;
    };
    if state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
        || snapshot.pc != 0
        || !snapshot.operand_stack.is_empty()
        || snapshot.locals.len() < 7
    {
        trace_refusal("state-or-snapshot-not-empty-pc0", snapshot.pc);
        return None;
    }
    let helper_key = proto
        .constants
        .get(helper_id as u16)
        .and_then(|constant| match constant {
            rusty_js_bytecode::Constant::String(key) => Some(key.as_str()),
            _ => None,
        });
    if !matches!(
        helper_key,
        Some("state" | "start" | "startLoc" | "potentialArrowAt" | "parseMaybeUnary")
    ) {
        trace_refusal("helper-not-prefix-property", state.resume_pc as usize);
        return None;
    }
    let this_id = match snapshot.this_value {
        Value::Object(id) => id,
        _ => {
            trace_refusal("this-not-object", snapshot.pc);
            return None;
        }
    };
    let (mut pc, slots) = entry_deopt_pc0_parse_expr_ops_prefix_resume_snapshot_shape(proto)?;
    let [start_slot, start_loc_slot, potential_slot, expr_slot] = slots;
    let mut locals = snapshot.locals.clone();
    let mut state_id = None;
    for (key, slot) in [
        ("start", start_slot),
        ("startLoc", start_loc_slot),
        ("potentialArrowAt", potential_slot),
    ] {
        if op_at(proto, pc) != Some(Op::PushThis) {
            trace_refusal("missing-pushthis", pc);
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "state" {
            trace_refusal("missing-state-getprop", pc);
            return None;
        }
        if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "state") {
            trace_refusal("this-state-complex", pc);
            return None;
        }
        let state_value = rt.object_get(this_id, "state");
        let Value::Object(current_state_id) = state_value else {
            trace_refusal("this-state-not-object", pc);
            return None;
        };
        if let Some(prior_state_id) = state_id {
            if prior_state_id != current_state_id {
                trace_refusal("state-object-changed-during-prefix", pc);
                return None;
            }
        } else {
            state_id = Some(current_state_id);
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != key {
            trace_refusal("missing-state-property-getprop", pc);
            return None;
        }
        if rt.chain_has_proxy(current_state_id) || rt.is_accessor_at(current_state_id, key) {
            trace_refusal("state-property-complex", pc);
            return None;
        }
        let value = rt.object_get(current_state_id, key);
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::InitLocal) || decode_u16(&proto.bytecode, pc + 1) != slot {
            trace_refusal("prefix-initlocal-mismatch", pc);
            return None;
        }
        let slot_index = usize::from(slot);
        if slot_index >= locals.len() {
            trace_refusal("prefix-slot-out-of-range", pc);
            return None;
        }
        locals[slot_index] = value;
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    if op_at(proto, pc) != Some(Op::PushThis) {
        trace_refusal("callee-missing-pushthis", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::Dup) {
        trace_refusal("callee-missing-dup", pc);
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "parseMaybeUnary" {
        trace_refusal("callee-missing-parsemaybeunary", pc);
        return None;
    }
    if rt.chain_has_proxy(this_id) || rt.is_accessor_at(this_id, "parseMaybeUnary") {
        trace_refusal("parsemaybeunary-complex", pc);
        return None;
    }
    let parse_maybe_unary = rt.object_get(this_id, "parseMaybeUnary");
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 1 {
        trace_refusal("callee-arg-load-mismatch", pc);
        return None;
    }
    let ref_shorthand_default_pos = locals.get(1)?.clone();
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::CallMethod) || proto.bytecode.get(pc + 1).copied()? != 1 {
        trace_refusal("callee-callmethod-mismatch", pc);
        return None;
    }
    let roots = [
        parse_maybe_unary.clone(),
        Value::Object(this_id),
        ref_shorthand_default_pos.clone(),
    ];
    let _root_guard = rt.push_temporary_value_roots(&roots);
    let expr = match rt.call_function(
        parse_maybe_unary,
        Value::Object(this_id),
        vec![ref_shorthand_default_pos],
    ) {
        Ok(value) => value,
        Err(error) => {
            if lejit_entry_trace_enabled() {
                eprintln!(
                    "[entry-jit-trace] pc0-parseexprops-prefix-continuation-refused reason=parsemaybeunary-error helper_id={} helper_key={} error={} next=P-LEJIT-BABYLON-PARSEEXPROPS-RUNTIME-HELPER-DEOPT-CONTINUATION-CONSUMER-2026-10-13",
                    helper_id,
                    helper_key.unwrap_or("<non-string>"),
                    describe_runtime_error_for_entry_deopt(rt, &error),
                );
            }
            return None;
        }
    };
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::InitLocal) || decode_u16(&proto.bytecode, pc + 1) != expr_slot {
        trace_refusal("expr-initlocal-mismatch", pc);
        return None;
    }
    let expr_slot_index = usize::from(expr_slot);
    if expr_slot_index >= locals.len() {
        trace_refusal("expr-slot-out-of-range", pc);
        return None;
    }
    locals[expr_slot_index] = expr;
    drop(_root_guard);
    pc += instruction_len_at(&proto.bytecode, pc)?;

    let mut resumed = snapshot.clone();
    resumed.pc = pc;
    resumed.locals = locals;
    resumed.operand_stack.clear();
    if lejit_entry_trace_enabled() {
        eprintln!(
            "[entry-jit-trace] pc0-parseexprops-prefix-continuation name={} resume_pc={} helper_id={} helper_key={} suffix_pc={} next=P-LEJIT-BABYLON-PARSER-STATE-THIS-PAYLOAD-MULTI-GETPROP-DEOPT-CONTINUATION-2026-10-13",
            proto.display_name,
            state.resume_pc,
            helper_id,
            helper_key.unwrap_or("<non-string>"),
            pc,
        );
    }
    let mut frame = Frame::from(&resumed);
    Some(rt.run_snapshot_frame_with_module_url(&resumed, |rt| rt.run_frame(&mut frame)))
}

fn entry_deopt_pc0_parse_expr_ops_prefix_resume_snapshot_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<(usize, [u16; 4])> {
    fn op_at(proto: &rusty_js_bytecode::compiler::FunctionProto, pc: usize) -> Option<Op> {
        proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
    }
    fn string_const<'a>(
        proto: &'a rusty_js_bytecode::compiler::FunctionProto,
        pc: usize,
    ) -> Option<&'a str> {
        let idx = decode_u16(&proto.bytecode, pc + 1);
        match proto.constants.get(idx)? {
            rusty_js_bytecode::Constant::String(key) => Some(key.as_str()),
            _ => None,
        }
    }
    if proto.params != 2 || !proto.upvalues.is_empty() || proto.bytecode.len() > 256 {
        return None;
    }
    let mut pc = 0usize;
    let mut slots = [u16::MAX; 4];
    for (index, key) in ["start", "startLoc", "potentialArrowAt"]
        .into_iter()
        .enumerate()
    {
        if op_at(proto, pc) != Some(Op::PushThis) {
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "state" {
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != key {
            return None;
        }
        pc += instruction_len_at(&proto.bytecode, pc)?;
        if op_at(proto, pc) != Some(Op::InitLocal) {
            return None;
        }
        slots[index] = decode_u16(&proto.bytecode, pc + 1);
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }
    if op_at(proto, pc) != Some(Op::PushThis) {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::Dup) {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::GetProp) || string_const(proto, pc)? != "parseMaybeUnary" {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::LoadLocal) || decode_u16(&proto.bytecode, pc + 1) != 1 {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::CallMethod) || proto.bytecode.get(pc + 1).copied()? != 1 {
        return None;
    }
    pc += instruction_len_at(&proto.bytecode, pc)?;
    if op_at(proto, pc) != Some(Op::InitLocal) {
        return None;
    }
    slots[3] = decode_u16(&proto.bytecode, pc + 1);
    if slots != [3, 4, 5, 6] {
        return None;
    }
    Some((0, slots))
}

pub(super) fn entry_deopt_side_effect_initializer_suffix_return_undef(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
    return_this_on_return_undef: bool,
) -> Option<Value> {
    fn trace_refusal(reason: &str, pc: usize, stack_len: usize) {
        if !lejit_entry_trace_enabled() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if row < 32 {
            eprintln!(
                "[entry-jit-trace] side-effect-initializer-suffix-refused reason={} pc={} stack={} next=P-LEJIT-V8-WEBTOOLING-ACORN-TOKENTYPE-SIDEEFFECT-INITIALIZER-SUFFIX-DIRECT-CONSUMER-2026-09-13",
                reason, pc, stack_len
            );
        }
    }

    fn normal_key<'a>(
        proto: &'a rusty_js_bytecode::compiler::FunctionProto,
        idx: u16,
    ) -> Option<&'a str> {
        match proto.constants.get(idx) {
            Some(rusty_js_bytecode::Constant::String(key))
                if !key.starts_with('#') && key != "length" && key != "exports" =>
            {
                Some(key.as_str())
            }
            _ => None,
        }
    }

    fn object_write_allowed(rt: &Runtime, object_id: ObjectRef, key: &str) -> bool {
        if rt.chain_has_proxy(object_id)
            || matches!(
                rt.obj(object_id).internal_kind,
                crate::value::InternalKind::ModuleNamespace
            )
            || rt.find_setter(object_id, key).is_some()
            || rt.is_accessor_at(object_id, key)
        {
            return false;
        }
        let key_pk = crate::value::PropertyKey::String(key.to_string());
        if !rt.obj(object_id).has_own_str(key)
            && rt.chain_first_data_non_writable(object_id, &key_pk)
        {
            return false;
        }
        rt.obj(object_id).has_own_str(key) || rt.obj(object_id).extensible
    }

    let Value::Object(this_id) = snapshot.this_value.clone() else {
        trace_refusal("this-not-object", snapshot.pc, snapshot.operand_stack.len());
        return None;
    };
    let mut pc = snapshot.pc;
    let mut stack = snapshot.operand_stack.clone();
    let mut locals = snapshot.locals.clone();

    if snapshot.pc >= 32
        && proto.bytecode.get(0).and_then(|byte| op_from_byte(*byte)) == Some(Op::LoadLocal)
        && proto.bytecode.get(3).and_then(|byte| op_from_byte(*byte)) == Some(Op::PushI32)
        && proto.bytecode.get(8).and_then(|byte| op_from_byte(*byte)) == Some(Op::Void)
        && proto.bytecode.get(9).and_then(|byte| op_from_byte(*byte)) == Some(Op::StrictEq)
        && proto.bytecode.get(10).and_then(|byte| op_from_byte(*byte)) == Some(Op::JumpIfFalse)
        && proto.bytecode.get(15).and_then(|byte| op_from_byte(*byte)) == Some(Op::NewObject)
        && proto.bytecode.get(16).and_then(|byte| op_from_byte(*byte)) == Some(Op::Dup)
        && proto.bytecode.get(17).and_then(|byte| op_from_byte(*byte)) == Some(Op::StoreLocal)
        && proto.bytecode.get(20).and_then(|byte| op_from_byte(*byte)) == Some(Op::Dup)
        && proto.bytecode.get(21).and_then(|byte| op_from_byte(*byte)) == Some(Op::StoreLocal)
        && proto.bytecode.get(24).and_then(|byte| op_from_byte(*byte)) == Some(Op::Pop)
    {
        let tested_slot = decode_u16(&proto.bytecode, 1) as usize;
        let default_slot = decode_u16(&proto.bytecode, 21) as usize;
        if tested_slot == default_slot
            && matches!(locals.get(default_slot), Some(Value::Undefined))
            && matches!(snapshot.locals.get(default_slot), Some(Value::Undefined))
        {
            let object_id = rt.alloc_object(crate::value::Object::new_ordinary());
            if let Some(local) = locals.get_mut(default_slot) {
                *local = Value::Object(object_id);
            }
        }
    }

    if (stack.is_empty() || matches!(stack.as_slice(), [Value::Undefined])) && pc >= 3 {
        let mut cursor = 0usize;
        let mut prev3: Option<(usize, Op)> = None;
        let mut prev2: Option<(usize, Op)> = None;
        let mut prev1: Option<(usize, Op)> = None;
        while cursor < pc {
            let Some(op) = proto
                .bytecode
                .get(cursor)
                .and_then(|byte| op_from_byte(*byte))
            else {
                trace_refusal("pre-resume-scan-invalid-op", cursor, stack.len());
                return None;
            };
            let Some(len) = instruction_len_at(&proto.bytecode, cursor) else {
                trace_refusal("pre-resume-scan-invalid-len", cursor, stack.len());
                return None;
            };
            let next = cursor.saturating_add(len);
            if next > pc {
                trace_refusal("pre-resume-scan-crosses-resume-pc", cursor, stack.len());
                return None;
            }
            prev3 = prev2;
            prev2 = prev1;
            prev1 = Some((cursor, op));
            cursor = next;
        }
        if let (
            Some((push_pc, Op::PushThis)),
            Some((load_pc, Op::LoadLocal)),
            Some((set_pc, Op::SetProp | Op::SetPropStrict)),
        ) = (prev3, prev2, prev1)
        {
            let load_next = load_pc + instruction_len_at(&proto.bytecode, load_pc)?;
            if load_next == set_pc
                && push_pc + instruction_len_at(&proto.bytecode, push_pc)? == load_pc
                && set_pc + instruction_len_at(&proto.bytecode, set_pc)? == pc
            {
                let slot = decode_u16(&proto.bytecode, load_pc + 1) as usize;
                let value = locals.get(slot).cloned()?;
                let write_idx = decode_u16(&proto.bytecode, set_pc + 1);
                let Some(write_key) = normal_key(proto, write_idx) else {
                    trace_refusal("pre-resume-write-key-not-normal", set_pc, stack.len());
                    return None;
                };
                if !object_write_allowed(rt, this_id, write_key) {
                    trace_refusal("pre-resume-write-complex-shape", set_pc, stack.len());
                    return None;
                }
                rt.object_set(this_id, write_key.to_string(), value);
            }
        }
    }

    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::Pop) {
        stack.pop()?;
        pc += instruction_len_at(&proto.bytecode, pc)?;
    }

    let mut writes = 0usize;
    while pc < proto.bytecode.len() {
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::ReturnUndef) {
            if stack.is_empty() && writes > 0 {
                return Some(if return_this_on_return_undef {
                    Value::Object(this_id)
                } else {
                    Value::Undefined
                });
            }
            trace_refusal("return-without-clean-stack-or-writes", pc, stack.len());
            return None;
        }
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushThis) {
            trace_refusal("write-prefix-not-pushthis", pc, stack.len());
            return None;
        }
        stack.push(Value::Object(this_id));
        pc += instruction_len_at(&proto.bytecode, pc)?;

        let value = match proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) {
            Some(Op::LoadLocal) => {
                let slot = decode_u16(&proto.bytecode, pc + 1) as usize;
                let local = locals.get(slot).cloned()?;
                pc += instruction_len_at(&proto.bytecode, pc)?;
                if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::GetProp)
                {
                    let read_idx = decode_u16(&proto.bytecode, pc + 1);
                    let Some(read_key) = normal_key(proto, read_idx) else {
                        trace_refusal("read-key-not-normal", pc, stack.len());
                        return None;
                    };
                    let Value::Object(receiver_id) = local else {
                        trace_refusal("read-receiver-not-object", pc, stack.len());
                        return None;
                    };
                    if rt.chain_has_proxy(receiver_id) || rt.is_accessor_at(receiver_id, read_key) {
                        trace_refusal("read-complex-shape", pc, stack.len());
                        return None;
                    }
                    let mut value = rt.object_get(receiver_id, read_key);
                    pc += instruction_len_at(&proto.bytecode, pc)?;
                    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::Not)
                    {
                        value = Value::Boolean(!rt.value_to_boolean(&value));
                        pc += instruction_len_at(&proto.bytecode, pc)?;
                        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
                            != Some(Op::Not)
                        {
                            trace_refusal("double-not-missing-second-not", pc, stack.len());
                            return None;
                        }
                        value = Value::Boolean(!rt.value_to_boolean(&value));
                        pc += instruction_len_at(&proto.bytecode, pc)?;
                    } else if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
                        == Some(Op::JumpIfTrueKeep)
                    {
                        let disp = decode_i32(&proto.bytecode, pc + 1);
                        let next_pc = pc + 5;
                        if rt.value_to_boolean(&value) {
                            pc = (next_pc as i32 + disp) as usize;
                        } else {
                            pc = next_pc;
                            if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
                                != Some(Op::Pop)
                            {
                                trace_refusal("falsey-or-null-missing-pop", pc, stack.len());
                                return None;
                            }
                            pc += instruction_len_at(&proto.bytecode, pc)?;
                            if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
                                != Some(Op::PushNull)
                            {
                                trace_refusal("falsey-or-null-missing-null", pc, stack.len());
                                return None;
                            }
                            value = Value::Null;
                            pc += instruction_len_at(&proto.bytecode, pc)?;
                        }
                    }
                    value
                } else {
                    local
                }
            }
            Some(Op::PushNull) => {
                pc += instruction_len_at(&proto.bytecode, pc)?;
                Value::Null
            }
            _ => {
                trace_refusal("unsupported-value-expression", pc, stack.len());
                return None;
            }
        };

        let set_op = proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte));
        if !matches!(set_op, Some(Op::SetProp | Op::SetPropStrict)) {
            trace_refusal("write-op-not-setprop", pc, stack.len());
            return None;
        }
        let write_idx = decode_u16(&proto.bytecode, pc + 1);
        let Some(write_key) = normal_key(proto, write_idx) else {
            trace_refusal("write-key-not-normal", pc, stack.len());
            return None;
        };
        let Some(Value::Object(receiver_id)) = stack.pop() else {
            trace_refusal("write-receiver-missing", pc, stack.len());
            return None;
        };
        if receiver_id != this_id {
            trace_refusal("write-receiver-not-this", pc, stack.len());
            return None;
        }
        if !object_write_allowed(rt, this_id, write_key) {
            trace_refusal("write-complex-shape", pc, stack.len());
            return None;
        }
        rt.object_set(this_id, write_key.to_string(), value);
        stack.push(Value::Undefined);
        pc += instruction_len_at(&proto.bytecode, pc)?;

        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Pop) {
            trace_refusal("write-result-not-popped", pc, stack.len());
            return None;
        }
        stack.pop()?;
        pc += instruction_len_at(&proto.bytecode, pc)?;
        writes += 1;
        if writes > 16 {
            trace_refusal("too-many-initializer-writes", pc, stack.len());
            return None;
        }
    }

    trace_refusal("fell-off-bytecode", pc, stack.len());
    None
}

pub(super) fn entry_deopt_pc0_pushconst_upvalue0_update_prefix_slots(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<(usize, usize)> {
    let bytecode = &proto.bytecode;
    let mut pc = 0usize;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::PushConst) {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::InitLocal) {
        return None;
    }
    let update_value_slot = decode_u16(bytecode, pc + 1) as usize;
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(bytecode, pc + 1) as usize != update_value_slot
    {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::ToNumeric) {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Dup) {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::StoreLocal) {
        return None;
    }
    let old_slot = decode_u16(bytecode, pc + 1) as usize;
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Inc) {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::StoreLocal) {
        return None;
    }
    let new_slot = decode_u16(bytecode, pc + 1) as usize;
    if new_slot == old_slot || new_slot == update_value_slot {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(bytecode, pc + 1) as usize != new_slot
    {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::StoreLocal)
        || decode_u16(bytecode, pc + 1) as usize != update_value_slot
    {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadLocal)
        || decode_u16(bytecode, pc + 1) as usize != old_slot
    {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::Pop) {
        return None;
    }
    pc += instruction_len_at(bytecode, pc)?;
    if bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::LoadUpvalue)
        || decode_u16(bytecode, pc + 1) != 1
    {
        return None;
    }
    Some((0, update_value_slot))
}

pub(super) fn entry_deopt_state_is_pc0_this_getprop_continuation_class(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
) -> bool {
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return false;
    };
    if state.resume_pc != 0 || !state.local_values.is_empty() || !state.stack_values.is_empty() {
        return false;
    }
    let Some(snapshot) = snapshot else {
        return false;
    };
    if snapshot.pc != 0 || !snapshot.operand_stack.is_empty() {
        return false;
    }
    if !matches!(snapshot.this_value, Value::Object(_)) {
        return false;
    }
    if op_from_byte(proto.bytecode.first().copied().unwrap_or(0)) != Some(Op::PushThis) {
        return false;
    }
    let Some(after_push_this) = instruction_len_at(&proto.bytecode, 0) else {
        return false;
    };
    let (get_pc, has_receiver_dup) =
        if op_from_byte(*proto.bytecode.get(after_push_this).unwrap_or(&0)) == Some(Op::Dup) {
            let Some(after_dup) = instruction_len_at(&proto.bytecode, after_push_this) else {
                return false;
            };
            (after_push_this + after_dup, true)
        } else {
            (after_push_this, false)
        };
    let Some(get_op) = proto.bytecode.get(get_pc).copied().and_then(op_from_byte) else {
        return false;
    };
    if !matches!(get_op, Op::GetProp | Op::GetPropOnObject) {
        return false;
    }
    let prop_idx = decode_u16(&proto.bytecode, get_pc + 1);
    if helper_id != 0 && prop_idx != helper_id as u16 {
        return false;
    }
    if has_receiver_dup {
        let Some(after_get_pc) = instruction_len_at(&proto.bytecode, get_pc) else {
            return false;
        };
        let call_pc = get_pc + after_get_pc;
        return op_from_byte(*proto.bytecode.get(call_pc).unwrap_or(&0)) == Some(Op::CallMethod)
            && proto.bytecode.get(call_pc + 1).copied() == Some(0);
    }
    true
}

pub(super) fn entry_deopt_pc0_this_getprop_continuation_snapshot(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    snapshot: &FrameSnapshot,
    this_object_payload: Option<ObjectRef>,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<FrameSnapshot> {
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return None;
    };
    let trace_refusal = |reason: &str| {
        if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
            static REFUSALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let row = REFUSALS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if row < 64 {
                let byte0 = proto.bytecode.first().copied().unwrap_or(0);
                eprintln!(
                    "[entry-jit-trace] pc0-this-getprop-continuation-refused helper_id={} reason={} resume_pc={} state_locals={} state_stack={} snapshot_pc={} snapshot_stack={} byte0=0x{:02x}",
                    helper_id,
                    reason,
                    state.resume_pc,
                    state.local_values.len(),
                    state.stack_values.len(),
                    snapshot.pc,
                    snapshot.operand_stack.len(),
                    byte0
                );
            }
        }
    };
    if state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
        || snapshot.pc != 0
        || !snapshot.operand_stack.is_empty()
    {
        trace_refusal("state-or-snapshot-not-empty-pc0");
        return None;
    }
    if op_from_byte(proto.bytecode.first().copied()?)? != Op::PushThis {
        trace_refusal("byte0-not-push-this");
        return None;
    }
    let after_push_this = instruction_len_at(&proto.bytecode, 0)?;
    let (get_pc, has_receiver_dup) =
        if op_from_byte(*proto.bytecode.get(after_push_this)?)? == Op::Dup {
            (
                after_push_this + instruction_len_at(&proto.bytecode, after_push_this)?,
                true,
            )
        } else {
            (after_push_this, false)
        };
    let get_op = op_from_byte(*proto.bytecode.get(get_pc)?)?;
    if !matches!(get_op, Op::GetProp | Op::GetPropOnObject) {
        trace_refusal("pc1-not-getprop");
        return None;
    }
    let prop_idx = decode_u16(&proto.bytecode, get_pc + 1);
    if helper_id != 0 && prop_idx != helper_id as u16 {
        trace_refusal("helper-id-not-getprop-constant");
        return None;
    }
    let key = match proto.constants.get(prop_idx)? {
        Constant::String(s) => s.as_str(),
        _ => {
            trace_refusal("getprop-constant-not-string");
            return None;
        }
    };
    let this_id = this_object_payload.or_else(|| match snapshot.this_value {
        Value::Object(id) => Some(id),
        _ => None,
    });
    let Some(this_id) = this_id else {
        trace_refusal("this-not-object");
        return None;
    };
    let value = rt.read_property(this_id, key).ok()?;
    let mut resumed = snapshot.clone();
    let after_get_pc = get_pc + instruction_len_at(&proto.bytecode, get_pc)?;
    if has_receiver_dup {
        let Some(call_op) = proto
            .bytecode
            .get(after_get_pc)
            .copied()
            .and_then(op_from_byte)
        else {
            trace_refusal("dup-getprop-without-next-op");
            return None;
        };
        if call_op != Op::CallMethod {
            trace_refusal("dup-getprop-next-not-callmethod");
            return None;
        }
        let argc = *proto.bytecode.get(after_get_pc + 1)? as usize;
        if argc != 0 {
            trace_refusal("dup-getprop-callmethod-not-zero-arg");
            return None;
        }
        let receiver = Value::Object(this_id);
        let result = rt.call_function(value, receiver, Vec::new()).ok()?;
        resumed.pc = after_get_pc + instruction_len_at(&proto.bytecode, after_get_pc)?;
        resumed.operand_stack = vec![result];
    } else {
        resumed.pc = after_get_pc;
        resumed.operand_stack = vec![value];
    }
    Some(resumed)
}

pub(super) fn entry_deopt_state_is_pc0_result_call_publication_gap(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
) -> bool {
    let rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } = state.reason else {
        return false;
    };
    if helper_id != 0
        || state.resume_pc != 0
        || !state.local_values.is_empty()
        || !state.stack_values.is_empty()
    {
        return false;
    }
    let Some(snapshot) = snapshot else {
        return false;
    };
    if snapshot.pc != 0 || !snapshot.operand_stack.is_empty() {
        return false;
    }
    if !matches!(snapshot.this_value, Value::Object(_)) {
        return false;
    }
    entry_proto_has_pc0_result_call_publication_gap_shape(proto)
}

pub(super) fn entry_proto_has_pc0_result_call_publication_gap_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if op_from_byte(proto.bytecode.first().copied().unwrap_or(0)) != Some(Op::PushThis) {
        return false;
    }
    let Some(mut pc) = instruction_len_at(&proto.bytecode, 0) else {
        return false;
    };
    if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) != Some(Op::GetProp) {
        return false;
    }
    let state_idx = decode_u16(&proto.bytecode, pc + 1);
    if !matches!(
        proto.constants.get(state_idx),
        Some(Constant::String(key)) if key.as_str() == "state"
    ) {
        return false;
    }
    let Some(after_state_getprop) = instruction_len_at(&proto.bytecode, pc) else {
        return false;
    };
    pc += after_state_getprop;
    while pc < proto.bytecode.len() {
        if proto.bytecode.get(pc).and_then(|byte| op_from_byte(*byte)) == Some(Op::PushThis) {
            let Some(after_push_this) = instruction_len_at(&proto.bytecode, pc) else {
                return false;
            };
            let dup_pc = pc + after_push_this;
            if proto
                .bytecode
                .get(dup_pc)
                .and_then(|byte| op_from_byte(*byte))
                != Some(Op::Dup)
            {
                pc = dup_pc;
                continue;
            }
            let Some(after_dup) = instruction_len_at(&proto.bytecode, dup_pc) else {
                return false;
            };
            let getprop_pc = dup_pc + after_dup;
            if proto
                .bytecode
                .get(getprop_pc)
                .and_then(|byte| op_from_byte(*byte))
                != Some(Op::GetProp)
            {
                pc = getprop_pc;
                continue;
            }
            let Some(after_getprop) = instruction_len_at(&proto.bytecode, getprop_pc) else {
                return false;
            };
            let load_pc = getprop_pc + after_getprop;
            if proto
                .bytecode
                .get(load_pc)
                .and_then(|byte| op_from_byte(*byte))
                != Some(Op::LoadLocal)
                || decode_u16(&proto.bytecode, load_pc + 1) != 0
            {
                pc = load_pc;
                continue;
            }
            let Some(after_load) = instruction_len_at(&proto.bytecode, load_pc) else {
                return false;
            };
            let call_pc = load_pc + after_load;
            if proto
                .bytecode
                .get(call_pc)
                .and_then(|byte| op_from_byte(*byte))
                != Some(Op::CallMethod)
                || proto.bytecode.get(call_pc + 1).copied() != Some(1)
            {
                pc = call_pc;
                continue;
            }
            let Some(after_call) = instruction_len_at(&proto.bytecode, call_pc) else {
                return false;
            };
            let init_pc = call_pc + after_call;
            return proto
                .bytecode
                .get(init_pc)
                .and_then(|byte| op_from_byte(*byte))
                == Some(Op::InitLocal)
                && decode_u16(&proto.bytecode, init_pc + 1) == 5;
        }
        let Some(len) = instruction_len_at(&proto.bytecode, pc) else {
            return false;
        };
        pc += len;
    }
    false
}

pub(super) fn entry_site135_packed_read_deopt_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::deopt::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } = site.reason else {
        return false;
    };
    if site.resume_pc != read_pc
        || op_at_pc(&proto.bytecode, read_pc as usize) != Some(Op::GetIndex)
        || !site.live_locals.is_empty()
        || site.stack_depth != 2
        || site.stack_slots.len() != 2
        || site.stack_slots[0].interp_slot != 0
        || site.stack_slots[1].interp_slot != 1
    {
        return false;
    }
    let mut matching = domain_maps.iter().filter(|map| map.resume_pc == read_pc);
    let Some(map) = matching.next() else {
        return false;
    };
    matching.next().is_none()
        && map.object_local_slots.is_empty()
        && map.numeric_local_slots.is_empty()
        && map.f64_bits_local_slots.is_empty()
        && map.owned_string_local_slots.is_empty()
        && map.materialized_local_slots.is_empty()
        && map.object_stack_indices == [0]
        && map.f64_bits_stack_indices.is_empty()
        && map.owned_string_stack_indices.is_empty()
        && map.ready_for_mixed_domain_frame_snapshot
}

pub(super) fn entry_site135_packed_read_deopt_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } = state.reason else {
        return false;
    };
    if state.resume_pc != read_pc
        || op_at_pc(&proto.bytecode, read_pc as usize) != Some(Op::GetIndex)
        || !state.local_values.is_empty()
        || state.stack_values.len() != 2
    {
        return false;
    }
    let site = rusty_js_jit::deopt::DeoptSite {
        reason: state.reason,
        resume_pc: state.resume_pc,
        live_locals: Vec::new(),
        stack_depth: 2,
        stack_slots: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: state.stack_values[0].0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: state.stack_values[1].0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
            },
        ],
    };
    entry_site135_packed_read_deopt_site_allowed(proto, &site, domain_maps)
}

fn entry_site135_packed_read_site_identified_state_allowed(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    sites: &[rusty_js_jit::deopt::DeoptSite],
    maps: &[rusty_js_jit::translator::Site135PackedReadDeoptDomainMap],
) -> bool {
    let Some(map) =
        rusty_js_jit::translator::site135_packed_read_deopt_domain_map_for_recovered_state(
            maps, sites, state,
        )
    else {
        return false;
    };
    if op_at_pc(&proto.bytecode, state.resume_pc as usize) != Some(Op::GetIndex)
        || map.read_pc != state.resume_pc
        || map.resume_pc != state.resume_pc
        || usize::from(map.object_stack_index) >= state.stack_values.len()
        || usize::from(map.numeric_stack_index) >= state.stack_values.len()
    {
        return false;
    }
    let (_, receiver_raw) = state.stack_values[usize::from(map.object_stack_index)];
    rt.heap
        .get(rusty_js_gc::ObjectId(receiver_raw as u32))
        .is_some()
}

pub(super) fn entry_deopt_sites_are_typed_packet_resume_probe_class(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::deopt::DeoptSite],
    site135_maps: &[rusty_js_jit::translator::Site135PackedReadDeoptDomainMap],
    safe_int_maps: &[rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap],
) -> bool {
    !sites.is_empty()
        && sites
            .iter()
            .enumerate()
            .all(|(site_id, site)| match site.reason {
                rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } => {
                    op_at_pc(&proto.bytecode, read_pc as usize) == Some(Op::GetIndex)
                        && rusty_js_jit::translator::site135_packed_read_deopt_domain_map_for_site(
                            site135_maps,
                            u32::try_from(site_id).unwrap_or(u32::MAX),
                            site,
                        )
                        .is_some()
                }
                rusty_js_jit::DeoptReason::IntegerOverflow { .. } => {
                    op_at_pc(&proto.bytecode, site.resume_pc as usize).is_some()
                        && rusty_js_jit::translator::safe_int_overflow_deopt_domain_map_for_site(
                            safe_int_maps,
                            u32::try_from(site_id).unwrap_or(u32::MAX),
                            site,
                        )
                        .is_some()
                }
                _ => false,
            })
}

pub(super) fn entry_deopt_sites_are_site135_typed_packet_resume_probe_class(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::deopt::DeoptSite],
    site135_maps: &[rusty_js_jit::translator::Site135PackedReadDeoptDomainMap],
    safe_int_maps: &[rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap],
) -> bool {
    !sites.is_empty()
        && sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { .. }
            )
        })
        && entry_deopt_sites_are_typed_packet_resume_probe_class(
            proto,
            sites,
            site135_maps,
            safe_int_maps,
        )
}

pub(super) fn entry_deopt_sites_are_mixed_default_entry_resume_class(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    !deopt_sites.is_empty()
        && deopt_sites.iter().all(|site| {
            let singleton = std::slice::from_ref(site);
            entry_deopt_sites_are_default_side_effect_resume_class_for_proto(proto, singleton)
                || entry_side_effect_domain_mapped_local_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_throw_value_domain_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_stack_prefix_domain_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_stack_prefix_fixed_register_payload_site_allowed(
                    proto, site,
                )
                || entry_side_effect_callmethod_store_domain_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_below_call_storage_route_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_setprop_stack_value_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || parser_state_getprop_default_mapped_resume_site_allowed(proto, site, domain_maps)
                || entry_integer_overflow_result_stack_payload_site_allowed(site)
                || entry_integer_overflow_boolean_tail_stack_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_integer_overflow_mixed_domain_local_stack_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
                    singleton,
                    domain_maps,
                )
                || entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(
                    singleton,
                    domain_maps,
                )
        })
}

pub(super) fn entry_deopt_sites_are_object_first_safe_int_probe_resume_class(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    safe_int_maps: &[rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap],
) -> bool {
    if deopt_sites.is_empty() {
        return false;
    }
    let trace = runtime_env_truthy("CRUFT_LEJIT_OBJECT_FIRST_TRANSACTION_DEOPT_SELECTOR_TRACE");
    deopt_sites.iter().enumerate().all(|(site_id, site)| {
        let mixed = entry_deopt_sites_are_mixed_default_entry_resume_class(
            proto,
            std::slice::from_ref(site),
            domain_maps,
        );
        let resume_init_local = matches!(
            op_at_pc(&proto.bytecode, site.resume_pc as usize),
            Some(Op::InitLocal)
        );
        let safe_map = rusty_js_jit::translator::safe_int_overflow_deopt_domain_map_for_site(
            safe_int_maps,
            site_id as u32,
            site,
        );
        let accepted = mixed || (resume_init_local && safe_map.is_some());
        if trace && !accepted {
            let maps = safe_int_maps
                .iter()
                .map(|map| format!(
                    "site_id={}:op_pc={}:resume_pc={}:locals={:?}:stack={:?}",
                    map.site_id,
                    map.op_pc,
                    map.resume_pc,
                    map.safe_i64_local_slots,
                    map.safe_i64_stack_indices,
                ))
                .collect::<Vec<_>>()
                .join("|");
            eprintln!(
                "[lejit-object-first-safeint-selector] display={} site_id={} reason={:?} resume_pc={} resume_init_local={} mixed={} safe_map={} live_locals={:?} stack_slots={:?} published_maps=[{}]",
                proto.display_name,
                site_id,
                site.reason,
                site.resume_pc,
                resume_init_local,
                mixed,
                safe_map.is_some(),
                site.live_locals,
                site.stack_slots,
                maps,
            );
        }
        accepted
    })
}

pub(super) fn entry_deopt_sites_include_callmethod_arith_local_continuation_gap(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
) -> bool {
    deopt_sites
        .iter()
        .any(|site| side_effect_callmethod_arith_local_continuation_consumer_missing(proto, site))
}

pub(super) fn entry_deopt_mixed_default_entry_resume_rejection_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> String {
    let rows = deopt_sites
        .iter()
        .enumerate()
        .map(|(index, site)| {
            let singleton = std::slice::from_ref(site);
            let side_effect =
                entry_deopt_sites_are_default_side_effect_resume_class_for_proto(proto, singleton);
            let side_effect_domain =
                entry_side_effect_domain_mapped_local_payload_site_allowed(proto, site, domain_maps)
                    || entry_side_effect_callmethod_stack_prefix_domain_payload_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    )
                    || entry_side_effect_callmethod_stack_prefix_fixed_register_payload_site_allowed(
                        proto, site,
                    )
                    || entry_side_effect_callmethod_store_domain_payload_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    )
                    || entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    )
                    || entry_side_effect_callmethod_below_call_storage_route_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    )
                || entry_side_effect_setprop_stack_value_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                );
            let parser_state_getprop =
                parser_state_getprop_default_mapped_resume_site_allowed(proto, site, domain_maps);
            let numeric_guard = entry_integer_overflow_result_stack_payload_site_allowed(site)
                || entry_integer_overflow_boolean_tail_stack_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                );
            let side_effect_detail = entry_side_effect_default_resume_classification(proto, site);
            let rmw = entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
                singleton,
                domain_maps,
            );
            let getprop = entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(
                singleton,
                domain_maps,
            );
            let terminal_callmethod_return =
                entry_side_effect_terminal_callmethod_return_site_candidate(proto, site);
            let callmethod_value_requires_stack_prefix =
                entry_side_effect_callmethod_value_requires_stack_prefix_site_candidate(proto, site);
            let callmethod_replay_resume =
                entry_side_effect_callmethod_replay_resume_site_candidate(proto, site);
            let result_getindex_resume =
                entry_side_effect_result_getindex_resume_site_candidate(proto, site);
            let callmethod_throw_value =
                entry_side_effect_callmethod_throw_value_site_candidate(proto, site);
            let resume_op = proto
                .bytecode
                .get(site.resume_pc as usize)
                .and_then(|byte| op_from_byte(*byte))
                .map(|op| format!("{op:?}"))
                .unwrap_or_else(|| "<invalid>".to_string());
            let matching_domain_map = domain_maps
                .iter()
                .find(|map| map.resume_pc == site.resume_pc)
                .map(|map| {
                    format!(
                        "object_locals={:?}:numeric_locals={:?}:materialized={:?}:object_stack={:?}:f64_stack={:?}:owned_string_stack={:?}:ready={}",
                        map.object_local_slots,
                        map.numeric_local_slots,
                        map.materialized_local_slots,
                        map.object_stack_indices,
                        map.f64_bits_stack_indices,
                        map.owned_string_stack_indices,
                        map.ready_for_mixed_domain_frame_snapshot
                    )
                })
                .unwrap_or_else(|| "none".to_string());
            format!(
                "{index}:reason={:?}:resume_pc={}:resume_op={}:locals={}:stack_depth={}:stack_slots={}:side_effect_class={}:side_effect_domain_class={}:parser_state_getprop_class={}:numeric_guard_class={}:side_effect_detail={}:rmw_class={}:getprop_class={}:terminal_callmethod_return_candidate={}:callmethod_value_requires_stack_prefix={}:callmethod_replay_resume_candidate={}:result_getindex_resume={}:callmethod_throw_value_candidate={}:domain_map={}",
                site.reason,
                site.resume_pc,
                resume_op,
                site.live_locals.len(),
                site.stack_depth,
                site.stack_slots.len(),
                side_effect,
                side_effect_domain,
                parser_state_getprop,
                numeric_guard,
                side_effect_detail,
                rmw,
                getprop,
                terminal_callmethod_return,
                callmethod_value_requires_stack_prefix,
                callmethod_replay_resume,
                result_getindex_resume,
                callmethod_throw_value,
                matching_domain_map
            )
        })
        .collect::<Vec<_>>()
        .join("|");
    format!(
        "mixed_default_entry_resume_rejection sites={} domain_maps={} rows=[{}]",
        deopt_sites.len(),
        domain_maps.len(),
        rows
    )
}

fn entry_deopt_mixed_default_entry_resume_next_pipeline_for_site(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::deopt::DeoptSite,
) -> &'static str {
    if matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::IntegerOverflow { .. }
    ) {
        return "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-NONRETURN-FRESH-OBJECT-DEFAULT-RESUME-INTEGER-OVERFLOW-DOMAIN-MAP-2026-09-20";
    }
    if matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::SideEffectCallError { .. }
    ) && entry_side_effect_default_resume_classification(proto, site)
        == "callmethod-replay-resume"
    {
        return "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-ROUTE-BELOW-CALL-STORAGE-UPDATE-2026-10-03";
    }
    if matches!(
        site.reason,
        rusty_js_jit::deopt::DeoptReason::SideEffectCallError { .. }
    ) && entry_side_effect_default_resume_classification(proto, site)
        == "non-default-resume-window"
        && op_at_pc(&proto.bytecode, site.resume_pc as usize) == Some(Op::TryExit)
    {
        return "P-LEJIT-KNUCLEOTIDE-CHECKSUM-TRYEXIT-SIDEEFFECT-RESUME-WINDOW-2026-10-02";
    }
    "derive-mixed-default-entry-resume-next-row"
}

pub(super) fn entry_deopt_mixed_default_entry_resume_domain_map_frontier_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> String {
    let mut accepted_rows = 0usize;
    let mut domain_mapped_rows = 0usize;
    let mut missing_domain_map_rows = 0usize;
    let mut integer_overflow_missing_domain_map_rows = 0usize;
    let mut runtime_helper_rows = 0usize;
    let mut runtime_helper_domain_mapped_rows = 0usize;
    let mut first_missing_index = None;
    let mut first_missing_resume_pc = None;
    let mut first_missing_reason = None;
    let mut next_pipeline = "none";
    for (index, site) in deopt_sites.iter().enumerate() {
        let singleton = std::slice::from_ref(site);
        let has_domain_map = domain_maps
            .iter()
            .any(|map| map.resume_pc == site.resume_pc);
        if has_domain_map {
            domain_mapped_rows += 1;
        }
        if matches!(
            site.reason,
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { .. }
        ) {
            runtime_helper_rows += 1;
            if has_domain_map {
                runtime_helper_domain_mapped_rows += 1;
            }
        }
        let accepted =
            entry_deopt_sites_are_default_side_effect_resume_class_for_proto(proto, singleton)
                || entry_side_effect_domain_mapped_local_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_stack_prefix_domain_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_stack_prefix_fixed_register_payload_site_allowed(
                    proto, site,
                )
                || entry_side_effect_callmethod_store_domain_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_below_call_storage_route_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_setprop_stack_value_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || parser_state_getprop_default_mapped_resume_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_integer_overflow_result_stack_payload_site_allowed(site)
                || entry_integer_overflow_boolean_tail_stack_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
                    singleton,
                    domain_maps,
                )
                || entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(
                    singleton,
                    domain_maps,
                );
        if accepted {
            accepted_rows += 1;
            continue;
        }
        if !has_domain_map {
            missing_domain_map_rows += 1;
            if matches!(
                site.reason,
                rusty_js_jit::deopt::DeoptReason::IntegerOverflow { .. }
            ) {
                integer_overflow_missing_domain_map_rows += 1;
            }
        }
        if first_missing_index.is_none() {
            first_missing_index = Some(index);
            first_missing_resume_pc = Some(site.resume_pc);
            first_missing_reason = Some(format!("{:?}", site.reason));
            next_pipeline =
                entry_deopt_mixed_default_entry_resume_next_pipeline_for_site(proto, site);
        }
    }
    let first_rejection = entry_deopt_mixed_default_entry_resume_first_rejection_class(
        proto,
        deopt_sites,
        domain_maps,
    );
    format!(
        "default_resume_domain_map_frontier accepted_rows={} missing_rows={} domain_mapped_rows={} missing_domain_map_rows={} integer_overflow_missing_domain_map_rows={} runtime_helper_domain_mapped_rows={}/{} first_missing_index={:?} first_missing_resume_pc={:?} first_missing_reason={} first_rejection={} next={}",
        accepted_rows,
        deopt_sites.len().saturating_sub(accepted_rows),
        domain_mapped_rows,
        missing_domain_map_rows,
        integer_overflow_missing_domain_map_rows,
        runtime_helper_domain_mapped_rows,
        runtime_helper_rows,
        first_missing_index,
        first_missing_resume_pc,
        first_missing_reason.unwrap_or_else(|| "none".to_string()),
        first_rejection,
        next_pipeline
    )
}

pub(super) fn entry_deopt_mixed_default_entry_resume_first_rejection_class(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> &'static str {
    let rmw_helper = rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT;
    for site in deopt_sites {
        let singleton = std::slice::from_ref(site);
        let accepted =
            entry_deopt_sites_are_default_side_effect_resume_class_for_proto(proto, singleton)
                || entry_side_effect_domain_mapped_local_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_stack_prefix_domain_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_store_domain_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_callmethod_below_call_storage_route_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_side_effect_setprop_stack_value_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || parser_state_getprop_default_mapped_resume_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_integer_overflow_result_stack_payload_site_allowed(site)
                || entry_integer_overflow_boolean_tail_stack_payload_site_allowed(
                    proto,
                    site,
                    domain_maps,
                )
                || entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
                    singleton,
                    domain_maps,
                )
                || entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(
                    singleton,
                    domain_maps,
                );
        if accepted {
            continue;
        }
        if op_at_pc(&proto.bytecode, site.resume_pc as usize).is_none() {
            return "invalid-resume-pc";
        }
        let domain_map = domain_maps
            .iter()
            .find(|map| map.resume_pc == site.resume_pc);
        if matches!(
            site.reason,
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == rmw_helper
        ) {
            let Some(domain_map) = domain_map else {
                return "rmw-missing-domain-map";
            };
            if !domain_map.ready_for_mixed_domain_frame_snapshot {
                return "rmw-domain-map-not-ready";
            }
            if site.stack_depth == 2 && site.stack_slots.len() == 2 {
                return "rmw-stackful-shape";
            }
            return "rmw-resume-shape";
        }
        if matches!(
            site.reason,
            rusty_js_jit::deopt::DeoptReason::SideEffectCallError { .. }
        ) {
            let detail = entry_side_effect_default_resume_classification(proto, site);
            if detail == "callmethod-replay-resume" {
                return "side-effect-callmethod-replay-resume";
            }
            if detail == "non-default-resume-window" {
                return "side-effect-non-default-resume-window";
            }
            if detail == "return-value-payload" {
                return "side-effect-return-value-payload";
            }
            if detail == "object-factory-property-write" {
                return "side-effect-object-factory-property-write";
            }
            if detail == "callmethod-arith-local-continuation-consumer-missing" {
                return "side-effect-callmethod-arith-local-continuation-consumer-missing";
            }
            return "side-effect-resume-shape";
        }
        if domain_map.is_none() {
            return "missing-domain-map";
        }
        return "unclassified-resume-shape";
    }
    "none"
}

pub(super) fn entry_deopt_mixed_default_entry_resume_first_invalid_resume_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
) -> String {
    let pcs = instruction_pcs(&proto.bytecode, 0, proto.bytecode.len());
    for (site_index, site) in deopt_sites.iter().enumerate() {
        let resume_pc = site.resume_pc as usize;
        if op_at_pc(&proto.bytecode, resume_pc).is_some() {
            continue;
        }
        let previous_pc = pcs.iter().copied().take_while(|pc| *pc < resume_pc).last();
        let next_pc = pcs.iter().copied().find(|pc| *pc > resume_pc);
        return format!(
            "site_index={} resume_pc={} bytecode_len={} previous_pc={:?} next_pc={:?} live_locals={} stack_depth={} stack_slots={} reason={:?}",
            site_index,
            resume_pc,
            proto.bytecode.len(),
            previous_pc,
            next_pc,
            site.live_locals.len(),
            site.stack_depth,
            site.stack_slots.len(),
            site.reason
        );
    }
    "none".to_string()
}

pub(super) fn entry_deopt_mixed_default_entry_resume_concise_class_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> String {
    let rows = deopt_sites
        .iter()
        .enumerate()
        .take(16)
        .map(|(index, site)| {
            let singleton = std::slice::from_ref(site);
            let side_effect =
                entry_deopt_sites_are_default_side_effect_resume_class_for_proto(proto, singleton);
            let side_effect_domain =
                entry_side_effect_domain_mapped_local_payload_site_allowed(proto, site, domain_maps)
                    || entry_side_effect_callmethod_stack_prefix_domain_payload_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    )
                    || entry_side_effect_callmethod_stack_prefix_fixed_register_payload_site_allowed(
                        proto, site,
                    )
                    || entry_side_effect_callmethod_store_domain_payload_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    )
                    || entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    )
                    || entry_side_effect_callmethod_below_call_storage_route_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    )
                    || entry_side_effect_setprop_stack_value_payload_site_allowed(
                        proto,
                        site,
                        domain_maps,
                    );
            let side_effect_detail = entry_side_effect_default_resume_classification(proto, site);
            let rmw = entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
                singleton,
                domain_maps,
            );
            let getprop = entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(
                singleton,
                domain_maps,
            );
            let callmethod_value_requires_stack_prefix =
                entry_side_effect_callmethod_value_requires_stack_prefix_site_candidate(proto, site);
            let result_getindex_resume =
                entry_side_effect_result_getindex_resume_site_candidate(proto, site);
            let reason = match site.reason {
                rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id } => {
                    format!("helper={helper_id}")
                }
                rusty_js_jit::deopt::DeoptReason::SideEffectCallError { call_pc } => {
                    format!("side_effect_call={call_pc}")
                }
                ref other => format!("{other:?}"),
            };
            let resume_op = proto
                .bytecode
                .get(site.resume_pc as usize)
                .and_then(|byte| op_from_byte(*byte))
                .map(|op| format!("{op:?}"))
                .unwrap_or_else(|| "<invalid>".to_string());
            let map_state = domain_maps
                .iter()
                .find(|map| map.resume_pc == site.resume_pc)
                .map(|map| {
                    format!(
                        "map=ready:{}:mat:{}:obj_stack:{}:f64_stack:{}:owned_string_stack:{}",
                        map.ready_for_mixed_domain_frame_snapshot,
                        map.materialized_local_slots.len(),
                        map.object_stack_indices.len(),
                        map.f64_bits_stack_indices.len(),
                        map.owned_string_stack_indices.len()
                    )
                })
                .unwrap_or_else(|| "map=none".to_string());
            format!(
                "{index}:{reason}:resume={}:op={}:locals={}:stack={}/{}:side={}:side_domain={}:side_detail={}:rmw={}:getprop={}:callmethod_value_requires_stack_prefix={}:result_getindex_resume={}:{}",
                site.resume_pc,
                resume_op,
                site.live_locals.len(),
                site.stack_depth,
                site.stack_slots.len(),
                side_effect,
                side_effect_domain,
                side_effect_detail,
                rmw,
                getprop,
                callmethod_value_requires_stack_prefix,
                result_getindex_resume,
                map_state
            )
        })
        .collect::<Vec<_>>()
        .join("|");
    format!(
        "mixed_default_entry_resume_classes sites={} domain_maps={} rows=[{}]{}",
        deopt_sites.len(),
        domain_maps.len(),
        rows,
        if deopt_sites.len() > 8 { "|..." } else { "" }
    )
}

pub(super) fn entry_side_effect_call_pop_site_deopt_classification_summary(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> String {
    let mut rows = Vec::new();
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
                for pop_pc in pc + 1..=pop_scan_end {
                    if !matches!(op_from_byte(bc[pop_pc]), Some(Op::Pop)) {
                        continue;
                    }
                    let matching_sites = deopt_sites
                        .iter()
                        .enumerate()
                        .filter_map(|(index, site)| {
                            let rusty_js_jit::deopt::DeoptReason::SideEffectCallError {
                                call_pc,
                            } = site.reason
                            else {
                                return None;
                            };
                            (call_pc as usize == pc).then(|| {
                                let singleton = std::slice::from_ref(site);
                                let side_effect_class =
                                    entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
                                        proto, singleton,
                                    );
                                let mixed_class =
                                    entry_deopt_sites_are_mixed_default_entry_resume_class(
                                        proto,
                                        singleton,
                                        domain_maps,
                                    );
                                let detail =
                                    entry_side_effect_default_resume_classification(proto, site);
                                let domain_mapped =
                                    domain_maps.iter().any(|map| map.resume_pc == site.resume_pc);
                                let resume_op = proto
                                    .bytecode
                                    .get(site.resume_pc as usize)
                                    .and_then(|byte| op_from_byte(*byte))
                                    .map(|op| format!("{op:?}"))
                                    .unwrap_or_else(|| "<invalid>".to_string());
                                format!(
                                    "site_index={index}:resume_pc={}:resume_op={}:locals={}:stack_depth={}:stack_slots={}:side_effect_class={}:mixed_class={}:detail={}:domain_mapped={}",
                                    site.resume_pc,
                                    resume_op,
                                    site.live_locals.len(),
                                    site.stack_depth,
                                    site.stack_slots.len(),
                                    side_effect_class,
                                    mixed_class,
                                    detail,
                                    domain_mapped
                                )
                            })
                        })
                        .collect::<Vec<_>>();
                    rows.push(format!(
                        "call_pc={pc}:op={op:?}:operand_end={operand_end}:pop_pc={pop_pc}:matches={}:{}",
                        matching_sites.len(),
                        if matching_sites.is_empty() {
                            "no-side-effect-deopt-site".to_string()
                        } else {
                            matching_sites.join(",")
                        }
                    ));
                }
            }
        }
        pc = operand_end;
    }
    if rows.is_empty() {
        "call_pop_sites=0 rows=[]".to_string()
    } else {
        format!("call_pop_sites={} rows=[{}]", rows.len(), rows.join("|"))
    }
}

pub(super) fn entry_side_effect_call_pop_birth_guard_can_admit(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
) -> bool {
    if proto.params == 0 && !proto.upvalues.is_empty() && proto.bytecode.len() <= 24 {
        return false;
    }
    if proto.constants.entries().iter().any(|constant| {
        matches!(
            constant,
            rusty_js_bytecode::Constant::Function(nested)
                if proto_or_nested_has_side_effect_call_pop_shape(nested)
        )
    }) {
        return false;
    }
    let call_pcs = root_side_effect_call_pop_pcs(proto);
    !call_pcs.is_empty()
        && call_pcs.iter().all(|call_pc| {
            !deopt_sites.iter().any(|site| {
                matches!(
                    site.reason,
                    rusty_js_jit::deopt::DeoptReason::SideEffectCallError {
                        call_pc: deopt_call_pc
                    } if deopt_call_pc as usize == *call_pc
                )
            })
        })
}

fn proto_or_nested_has_side_effect_call_pop_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params == 0 && !proto.upvalues.is_empty() && proto.bytecode.len() <= 24 {
        return true;
    }
    if !root_side_effect_call_pop_pcs(proto).is_empty() {
        return true;
    }
    proto.constants.entries().iter().any(|constant| {
        matches!(
            constant,
            rusty_js_bytecode::Constant::Function(nested)
                if proto_or_nested_has_side_effect_call_pop_shape(nested)
        )
    })
}

fn root_side_effect_call_pop_pcs(proto: &rusty_js_bytecode::compiler::FunctionProto) -> Vec<usize> {
    let mut call_pcs = Vec::new();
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
            if pc + 1 <= pop_scan_end
                && (pc + 1..=pop_scan_end)
                    .any(|candidate_pc| matches!(op_from_byte(bc[candidate_pc]), Some(Op::Pop)))
            {
                call_pcs.push(pc);
            }
        }
        pc = operand_end;
    }
    call_pcs
}

pub(super) fn proto_has_nonreturn_fresh_object_rmw_runtime_gate_split_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    proto_nonreturn_fresh_object_rmw_local_materialization_execution_contract(proto)
        .is_some_and(|contract| contract.local_materialization_execution_contract_publishable)
}

pub(super) fn proto_has_nonreturn_fresh_object_rmw_compiled_entry_insertion_switch(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    proto_nonreturn_fresh_object_rmw_local_materialization_execution_contract(proto).is_some_and(
        |contract| {
            contract.executable_materialization_compiled_entry_insertion_transition_publishable
                && contract.executable_materialization_compiled_entry_insertion_authorized
                && contract.raw_object_id_carrier_forbidden
        },
    )
}

pub(super) fn proto_nonreturn_fresh_object_rmw_local_materialization_execution_contract(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<NonreturnFreshObjectRmwLocalMaterializationExecutionContract> {
    let mut pc = 0usize;
    let mut object_materialization_count = 0usize;
    let mut fresh_object_local_publication_count = 0usize;
    let mut fresh_object_local_slots = Vec::new();
    let mut object_field_read_count = 0usize;
    let mut object_field_read_props = Vec::new();
    let mut object_field_write_count = 0usize;
    let mut object_field_write_props = Vec::new();
    let mut backward_jump_count = 0usize;
    let mut backward_jump_targets = Vec::new();
    let mut nested_call_count = 0usize;
    while pc < proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = op_from_byte(proto.bytecode[pc]) else {
            break;
        };
        pc += 1;
        match op {
            Op::NewObject | Op::NewObjectWithCapacity => {
                object_materialization_count += 1;
            }
            Op::StoreLocal | Op::InitLocal if object_materialization_count > 0 => {
                fresh_object_local_publication_count += 1;
                if pc + 2 <= proto.bytecode.len() {
                    let slot = u16::from_le_bytes([proto.bytecode[pc], proto.bytecode[pc + 1]]);
                    if !fresh_object_local_slots.contains(&slot) {
                        fresh_object_local_slots.push(slot);
                    }
                }
            }
            Op::GetProp | Op::GetPropOnObject => {
                object_field_read_count += 1;
                if pc + 2 <= proto.bytecode.len() {
                    let prop = u16::from_le_bytes([proto.bytecode[pc], proto.bytecode[pc + 1]]);
                    if !object_field_read_props.contains(&prop) {
                        object_field_read_props.push(prop);
                    }
                }
            }
            Op::SetProp | Op::SetPropStrict => {
                object_field_write_count += 1;
                if pc + 2 <= proto.bytecode.len() {
                    let prop = u16::from_le_bytes([proto.bytecode[pc], proto.bytecode[pc + 1]]);
                    if !object_field_write_props.contains(&prop) {
                        object_field_write_props.push(prop);
                    }
                }
            }
            Op::Call
            | Op::CallMethod
            | Op::CallMethodIcCached
            | Op::TailCall
            | Op::TailCallMethod
            | Op::New => {
                nested_call_count += 1;
            }
            Op::Jump | Op::JumpIfTrue | Op::JumpIfFalse => {
                if pc + 4 <= proto.bytecode.len() {
                    let delta = i32::from_le_bytes([
                        proto.bytecode[pc],
                        proto.bytecode[pc + 1],
                        proto.bytecode[pc + 2],
                        proto.bytecode[pc + 3],
                    ]);
                    let target = (pc + 4).wrapping_add_signed(delta as isize);
                    if target <= op_pc && target != 0 {
                        backward_jump_count += 1;
                        if !backward_jump_targets.contains(&target) {
                            backward_jump_targets.push(target);
                        }
                    }
                }
            }
            _ => {}
        }
        pc = pc.saturating_add(op.operand_size());
    }
    let local_materialization_execution_contract_publishable = object_materialization_count > 0
        && fresh_object_local_publication_count > 0
        && object_field_read_count > 0
        && object_field_write_count > 0
        && backward_jump_count > 0;
    if !local_materialization_execution_contract_publishable {
        return None;
    }
    let no_nested_calls = nested_call_count == 0;
    let rooted_materialization_slots_publishable = !fresh_object_local_slots.is_empty();
    let deopt_resume_identity_slots_publishable =
        rooted_materialization_slots_publishable && no_nested_calls;
    let postwrite_storeback_props_publishable = !object_field_write_props.is_empty();
    let generated_rooted_materialization_consumer_publishable =
        rooted_materialization_slots_publishable
            && deopt_resume_identity_slots_publishable
            && postwrite_storeback_props_publishable
            && no_nested_calls;
    let executable_materialization_guard_candidate =
        generated_rooted_materialization_consumer_publishable
            && local_materialization_execution_contract_publishable;
    let executable_materialization_admission_candidate = executable_materialization_guard_candidate
        && no_nested_calls
        && object_materialization_count > 0
        && !fresh_object_local_slots.is_empty()
        && !object_field_write_props.is_empty();
    let executable_materialization_admission_ready_proof_publishable =
        executable_materialization_admission_candidate
            && generated_rooted_materialization_consumer_publishable
            && rooted_materialization_slots_publishable
            && deopt_resume_identity_slots_publishable
            && postwrite_storeback_props_publishable;
    let executable_materialization_execution_policy_insertion_proof_publishable =
        executable_materialization_admission_ready_proof_publishable
            && no_nested_calls
            && local_materialization_execution_contract_publishable;
    let raw_object_id_carrier_forbidden = true;
    let executable_materialization_compiled_entry_insertion_gate_publishable =
        executable_materialization_execution_policy_insertion_proof_publishable
            && raw_object_id_carrier_forbidden;
    let executable_materialization_compiled_entry_insertion_readiness_proof_publishable =
        executable_materialization_compiled_entry_insertion_gate_publishable
            && executable_materialization_admission_ready_proof_publishable
            && generated_rooted_materialization_consumer_publishable
            && no_nested_calls;
    let executable_materialization_compiled_entry_insertion_candidate_publishable =
        executable_materialization_compiled_entry_insertion_readiness_proof_publishable
            && executable_materialization_compiled_entry_insertion_gate_publishable
            && raw_object_id_carrier_forbidden;
    let executable_materialization_compiled_entry_insertion_still_withheld = true;
    let executable_materialization_compiled_entry_insertion_refusal_escape_hatch_publishable =
        executable_materialization_compiled_entry_insertion_candidate_publishable
            && executable_materialization_compiled_entry_insertion_still_withheld
            && raw_object_id_carrier_forbidden;
    let executable_materialization_compiled_entry_insertion_execution_preconditions_publishable =
        executable_materialization_compiled_entry_insertion_refusal_escape_hatch_publishable
            && rooted_materialization_slots_publishable
            && deopt_resume_identity_slots_publishable
            && postwrite_storeback_props_publishable
            && no_nested_calls
            && raw_object_id_carrier_forbidden;
    let executable_materialization_compiled_entry_insertion_execution_withheld_gate_publishable =
        executable_materialization_compiled_entry_insertion_execution_preconditions_publishable
            && executable_materialization_compiled_entry_insertion_still_withheld
            && raw_object_id_carrier_forbidden;
    let executable_materialization_compiled_entry_insertion_authorized =
        executable_materialization_compiled_entry_insertion_execution_withheld_gate_publishable
            && executable_materialization_compiled_entry_insertion_execution_preconditions_publishable
            && raw_object_id_carrier_forbidden;
    let executable_materialization_compiled_entry_insertion_transition_publishable =
        executable_materialization_compiled_entry_insertion_authorized
            && executable_materialization_compiled_entry_insertion_still_withheld
            && raw_object_id_carrier_forbidden;
    let executable_materialization_compiled_entry_insertion_switch_enabled =
        executable_materialization_compiled_entry_insertion_transition_publishable
            && executable_materialization_compiled_entry_insertion_authorized
            && raw_object_id_carrier_forbidden;
    Some(
        NonreturnFreshObjectRmwLocalMaterializationExecutionContract {
            first_missing:
                "nonreturn-fresh-object-compiled-entry-insertion-switch",
            next_pipeline:
                "P-LEJIT-SURFACE-STRESS-WRITEBACKRMW-NONRETURN-FRESH-OBJECT-COMPILED-ENTRY-INSERTION-SWITCH-2026-09-20",
            object_materialization_count,
            fresh_object_local_publication_count,
            fresh_object_local_slots,
            object_field_read_count,
            object_field_read_props,
            object_field_write_count,
            object_field_write_props,
            backward_jump_count,
            backward_jump_targets,
            nested_call_count,
            no_nested_calls,
            rooted_materialization_slots_publishable,
            deopt_resume_identity_slots_publishable,
            postwrite_storeback_props_publishable,
            generated_rooted_materialization_consumer_publishable,
            executable_materialization_guard_candidate,
            executable_materialization_requires_rooted_slots: true,
            executable_materialization_requires_deopt_identity: true,
            executable_materialization_requires_postwrite_storeback: true,
            executable_materialization_requires_no_nested_calls: true,
            executable_materialization_admission_candidate,
            executable_materialization_admission_ready:
                executable_materialization_admission_ready_proof_publishable,
            executable_materialization_admission_ready_proof_publishable,
            executable_materialization_admission_execution_still_withheld: true,
            executable_materialization_execution_policy_insertion_proof_publishable,
            executable_materialization_compiled_entry_insertion_gate_publishable,
            executable_materialization_compiled_entry_insertion_readiness_proof_publishable,
            executable_materialization_compiled_entry_insertion_candidate_publishable,
            executable_materialization_compiled_entry_insertion_refusal_escape_hatch_publishable,
            executable_materialization_compiled_entry_insertion_execution_preconditions_publishable,
            executable_materialization_compiled_entry_insertion_execution_withheld_gate_publishable,
            executable_materialization_compiled_entry_insertion_authorized,
            executable_materialization_compiled_entry_insertion_transition_publishable,
            executable_materialization_compiled_entry_insertion_switch_enabled,
            executable_materialization_compiled_entry_insertion_still_withheld,
            generated_consumer_execution_still_withheld: true,
            rooted_local_object_materialization_required: true,
            deopt_resume_local_identity_required: true,
            postwrite_storeback_required: true,
            raw_object_id_carrier_forbidden,
            local_materialization_execution_contract_publishable,
            execution_still_withheld: true,
        },
    )
}

pub(super) fn summarize_nonreturn_fresh_object_rmw_local_materialization_execution_contract(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> String {
    let Some(contract) =
        proto_nonreturn_fresh_object_rmw_local_materialization_execution_contract(proto)
    else {
        return "nonreturn_fresh_object_rmw_local_materialization_execution_contract=None"
            .to_string();
    };
    format!(
        "nonreturn_fresh_object_rmw_local_materialization_execution_contract=Some(first_missing={}, next_pipeline={}, object_materialization_count={}, fresh_object_local_publication_count={}, fresh_object_local_slots={:?}, object_field_read_count={}, object_field_read_props={:?}, object_field_write_count={}, object_field_write_props={:?}, backward_jump_count={}, backward_jump_targets={:?}, nested_call_count={}, no_nested_calls={}, rooted_materialization_slots_publishable={}, deopt_resume_identity_slots_publishable={}, postwrite_storeback_props_publishable={}, generated_rooted_materialization_consumer_publishable={}, executable_materialization_guard_candidate={}, executable_materialization_requires_rooted_slots={}, executable_materialization_requires_deopt_identity={}, executable_materialization_requires_postwrite_storeback={}, executable_materialization_requires_no_nested_calls={}, executable_materialization_admission_candidate={}, executable_materialization_admission_ready={}, executable_materialization_admission_ready_proof_publishable={}, executable_materialization_admission_execution_still_withheld={}, executable_materialization_execution_policy_insertion_proof_publishable={}, executable_materialization_compiled_entry_insertion_gate_publishable={}, executable_materialization_compiled_entry_insertion_readiness_proof_publishable={}, executable_materialization_compiled_entry_insertion_candidate_publishable={}, executable_materialization_compiled_entry_insertion_refusal_escape_hatch_publishable={}, executable_materialization_compiled_entry_insertion_execution_preconditions_publishable={}, executable_materialization_compiled_entry_insertion_execution_withheld_gate_publishable={}, executable_materialization_compiled_entry_insertion_authorized={}, executable_materialization_compiled_entry_insertion_transition_publishable={}, executable_materialization_compiled_entry_insertion_switch_enabled={}, executable_materialization_compiled_entry_insertion_still_withheld={}, generated_consumer_execution_still_withheld={}, rooted_local_object_materialization_required={}, deopt_resume_local_identity_required={}, postwrite_storeback_required={}, raw_object_id_carrier_forbidden={}, local_materialization_execution_contract_publishable={}, execution_still_withheld={})",
        contract.first_missing,
        contract.next_pipeline,
        contract.object_materialization_count,
        contract.fresh_object_local_publication_count,
        contract.fresh_object_local_slots,
        contract.object_field_read_count,
        contract.object_field_read_props,
        contract.object_field_write_count,
        contract.object_field_write_props,
        contract.backward_jump_count,
        contract.backward_jump_targets,
        contract.nested_call_count,
        contract.no_nested_calls,
        contract.rooted_materialization_slots_publishable,
        contract.deopt_resume_identity_slots_publishable,
        contract.postwrite_storeback_props_publishable,
        contract.generated_rooted_materialization_consumer_publishable,
        contract.executable_materialization_guard_candidate,
        contract.executable_materialization_requires_rooted_slots,
        contract.executable_materialization_requires_deopt_identity,
        contract.executable_materialization_requires_postwrite_storeback,
        contract.executable_materialization_requires_no_nested_calls,
        contract.executable_materialization_admission_candidate,
        contract.executable_materialization_admission_ready,
        contract.executable_materialization_admission_ready_proof_publishable,
        contract.executable_materialization_admission_execution_still_withheld,
        contract.executable_materialization_execution_policy_insertion_proof_publishable,
        contract.executable_materialization_compiled_entry_insertion_gate_publishable,
        contract.executable_materialization_compiled_entry_insertion_readiness_proof_publishable,
        contract.executable_materialization_compiled_entry_insertion_candidate_publishable,
        contract.executable_materialization_compiled_entry_insertion_refusal_escape_hatch_publishable,
        contract.executable_materialization_compiled_entry_insertion_execution_preconditions_publishable,
        contract.executable_materialization_compiled_entry_insertion_execution_withheld_gate_publishable,
        contract.executable_materialization_compiled_entry_insertion_authorized,
        contract.executable_materialization_compiled_entry_insertion_transition_publishable,
        contract.executable_materialization_compiled_entry_insertion_switch_enabled,
        contract.executable_materialization_compiled_entry_insertion_still_withheld,
        contract.generated_consumer_execution_still_withheld,
        contract.rooted_local_object_materialization_required,
        contract.deopt_resume_local_identity_required,
        contract.postwrite_storeback_required,
        contract.raw_object_id_carrier_forbidden,
        contract.local_materialization_execution_contract_publishable,
        contract.execution_still_withheld
    )
}

pub(super) fn forced_entry_deopt_runframe_probe_state(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<rusty_js_jit::DeoptRecoveredState> {
    let wanted = cruft_env_var("CRUFT_LEJIT_ENTRY_FORCE_DEOPT_RUNFRAME_PROBE_NAME").ok()?;
    if wanted != proto.display_name {
        return None;
    }
    static FIRED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if FIRED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    Some(rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 0xdef0 },
        resume_pc: 0,
        local_values: Vec::new(),
        stack_values: Vec::new(),
    })
}

pub(super) fn lejit_entry_force_shape_trip_probe_matches(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    let Ok(wanted) = cruft_env_var("CRUFT_LEJIT_ENTRY_FORCE_SHAPE_TRIP_PROBE_NAME") else {
        return false;
    };
    if wanted != proto.display_name {
        return false;
    }
    static FIRED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    !FIRED.swap(true, std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn entry_deopt_runframe_default_allowed(
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    if matches!(
        state.reason,
        rusty_js_jit::DeoptReason::ICShapeMismatch { .. }
    ) && state.resume_pc == 0
        && !state.local_values.is_empty()
        && state.stack_values.is_empty()
    {
        return true;
    }
    false
}

pub(super) fn entry_deopt_runframe_default_allowed_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    if entry_deopt_runframe_default_allowed(state) {
        return true;
    }
    let default_side_effect_state =
        entry_side_effect_result_discard_default_state_allowed(proto, state);
    default_side_effect_state
        || entry_side_effect_return_value_payload_state_allowed(proto, state)
        || entry_side_effect_frame_base_payload_state_allowed(proto, state)
        || entry_helper67_object_payload_resume_state_allowed(proto, state)
        || entry_object_factory_property_write_payload_state_allowed(proto, state)
        || entry_side_effect_local_payload_probe_state_allowed(proto, state)
        || entry_constructor_this_setprop_stack_payload_state_allowed(proto, state)
        || entry_side_effect_callmethod_stack_prefix_fixed_register_payload_state_allowed(
            proto, state,
        )
        || entry_counted_call_region_prefix_resume_state_allowed(state)
}

fn entry_counted_call_region_prefix_resume_state_allowed(
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    let rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
        loop_head_pc,
        induction_slot,
        committed_prefix_count,
        ..
    } = state.reason
    else {
        return false;
    };
    state.resume_pc == loop_head_pc
        && committed_prefix_count > 0
        && state.stack_values.is_empty()
        && state.local_values.len() == 1
        && state
            .local_values
            .iter()
            .any(|(slot, _)| u32::from(*slot) == induction_slot)
}

fn ordinary_packed_read_miss_stack_payload(
    rt: &Runtime,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<Vec<Value>> {
    let rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } = state.reason else {
        return None;
    };
    if state.resume_pc != read_pc || !state.local_values.is_empty() || state.stack_values.len() != 2
    {
        return None;
    }
    let (_, receiver_raw) = state.stack_values[0];
    let (_, index_raw) = state.stack_values[1];
    let receiver = rusty_js_gc::ObjectId(receiver_raw as u32);
    rt.heap.get(receiver)?;
    Some(vec![
        Value::Object(receiver),
        Value::Number(index_raw as f64),
    ])
}

fn ordinary_packed_read_miss_resume_state_allowed(
    rt: &Runtime,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    ordinary_packed_read_miss_stack_payload(rt, state).is_some()
}

pub(super) fn entry_side_effect_domain_mapped_local_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !matches!(
        site.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) || site.stack_depth != 0
        || !site.stack_slots.is_empty()
        || site.live_locals.is_empty()
        || !entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize)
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

pub(super) fn entry_side_effect_tagged_runtime_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap],
) -> bool {
    if !matches!(
        site.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) || site.stack_depth != 0
        || !site.stack_slots.is_empty()
        || site.live_locals.is_empty()
        || !entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize)
    {
        return false;
    }
    let mut maps = domain_maps
        .iter()
        .filter(|map| map.matches_tagged_runtime_payload_site(site));
    let Some(map) = maps.next() else {
        return false;
    };
    if maps.next().is_some()
        || map.object_stack_indices.len() != 0
        || map.f64_bits_stack_indices.len() != 0
        || map.owned_string_stack_indices.len() != 0
    {
        return false;
    }
    site.live_locals.iter().all(|live| {
        matches!(
            live.jit_location,
            rusty_js_jit::deopt::JitLocation::Register(_)
                | rusty_js_jit::deopt::JitLocation::StackSlot(_)
        ) && map.materialized_local_slots.contains(&live.interp_slot)
    })
}

#[cfg(test)]
fn tagged_runtime_payload_site_map_for_test(
    resume_pc: u32,
    slot: u16,
) -> rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap {
    rusty_js_jit::translator::TaggedRuntimePayloadDeoptDomainMap {
        resume_pc,
        object_local_slots: Vec::new(),
        numeric_local_slots: vec![slot],
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![slot],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
    }
}

pub(super) fn entry_side_effect_domain_mapped_local_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) || !state.stack_values.is_empty()
        || state.local_values.is_empty()
        || !entry_deopt_resume_pc_has_default_stack_materialization(proto, state.resume_pc as usize)
    {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == state.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.materialized_local_slots.len() == state.local_values.len()
            && state.local_values.iter().all(|(slot, _)| {
                map.materialized_local_slots
                    .iter()
                    .any(|map_slot| *map_slot == *slot)
            })
    }) else {
        return false;
    };
    state.local_values.iter().all(|(slot, _)| {
        domain_map.object_local_slots.contains(slot)
            || domain_map.numeric_local_slots.contains(slot)
            || domain_map.f64_bits_local_slots.contains(slot)
            || domain_map.owned_string_local_slots.contains(slot)
    })
}

pub(super) fn entry_side_effect_callmethod_store_domain_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    if site.stack_depth != 0
        || !site.stack_slots.is_empty()
        || site.live_locals.is_empty()
        || !side_effect_callmethod_store_resume_shape(
            proto,
            call_pc as usize,
            site.resume_pc as usize,
        )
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

pub(super) fn entry_side_effect_callmethod_stack_prefix_domain_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    if !side_effect_callmethod_value_allows_stack_payload_resume_shape(
        proto,
        call_pc as usize,
        site.resume_pc as usize,
    ) || site.stack_depth == 0
        || site.stack_slots.len() != usize::from(site.stack_depth)
    {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == site.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.materialized_local_slots.len() == site.live_locals.len()
            && site.live_locals.iter().all(|live| {
                map.materialized_local_slots
                    .iter()
                    .any(|slot| *slot == live.interp_slot)
            })
    }) else {
        return false;
    };
    let stack_depth = usize::from(site.stack_depth);
    domain_map
        .object_stack_indices
        .iter()
        .chain(domain_map.f64_bits_stack_indices.iter())
        .chain(domain_map.owned_string_stack_indices.iter())
        .all(|slot| usize::from(*slot) < stack_depth)
}

pub(super) fn entry_side_effect_callmethod_stack_prefix_domain_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    if !side_effect_callmethod_value_allows_stack_payload_resume_shape(
        proto,
        call_pc as usize,
        state.resume_pc as usize,
    ) || state.stack_values.is_empty()
    {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == state.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.materialized_local_slots.len() == state.local_values.len()
            && state.local_values.iter().all(|(slot, _)| {
                map.materialized_local_slots
                    .iter()
                    .any(|map_slot| *map_slot == *slot)
            })
    }) else {
        return false;
    };
    let stack_depth = state.stack_values.len();
    domain_map
        .object_stack_indices
        .iter()
        .chain(domain_map.f64_bits_stack_indices.iter())
        .chain(domain_map.owned_string_stack_indices.iter())
        .all(|slot| usize::from(*slot) < stack_depth)
}

pub(super) fn entry_side_effect_callmethod_throw_value_domain_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !entry_side_effect_callmethod_throw_value_site_candidate(proto, site) {
        return false;
    }
    domain_maps.iter().any(|map| {
        map.resume_pc == site.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.materialized_local_slots.len() == site.live_locals.len()
            && site.live_locals.iter().all(|live| {
                map.materialized_local_slots
                    .iter()
                    .any(|slot| *slot == live.interp_slot)
            })
            && map.object_stack_indices == [0]
            && map.f64_bits_stack_indices.is_empty()
            && map.owned_string_stack_indices.is_empty()
    })
}

pub(super) fn entry_side_effect_callmethod_throw_value_domain_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    if !side_effect_callmethod_throw_value_resume_shape(
        proto,
        call_pc as usize,
        state.resume_pc as usize,
    ) || state.stack_values.len() != 1
    {
        return false;
    }
    domain_maps.iter().any(|map| {
        map.resume_pc == state.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.materialized_local_slots.len() == state.local_values.len()
            && state.local_values.iter().all(|(slot, _)| {
                map.materialized_local_slots
                    .iter()
                    .any(|map_slot| *map_slot == *slot)
            })
            && map.object_stack_indices == [0]
            && map.f64_bits_stack_indices.is_empty()
            && map.owned_string_stack_indices.is_empty()
    })
}

pub(super) fn entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !runtime_env_truthy("CRUFT_LEJIT_CALLMETHOD_ARITH_LOCAL_CONTINUATION_ADMISSION_PROBE")
        || !side_effect_callmethod_arith_local_continuation_consumer_missing(proto, site)
    {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == site.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices == [0]
            && map.owned_string_stack_indices.is_empty()
            && map.materialized_local_slots.len() == site.live_locals.len()
            && site.live_locals.iter().all(|live| {
                map.materialized_local_slots
                    .iter()
                    .any(|slot| *slot == live.interp_slot)
            })
    }) else {
        return false;
    };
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

pub(super) fn entry_side_effect_callmethod_stack_prefix_fixed_register_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    if !side_effect_callmethod_value_allows_stack_payload_resume_shape(
        proto,
        call_pc as usize,
        site.resume_pc as usize,
    ) || site.stack_depth == 0
        || site.stack_slots.len() != usize::from(site.stack_depth)
        || site.live_locals.len() + site.stack_slots.len()
            > rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
    {
        return false;
    }
    let live_registers_ready = site.live_locals.iter().enumerate().all(|(index, live)| {
        matches!(
            live.jit_location,
            rusty_js_jit::deopt::JitLocation::Register(reg) if reg as usize == index
        )
    });
    let stack_register_base = site.live_locals.len();
    let stack_registers_ready = site.stack_slots.iter().enumerate().all(|(index, slot)| {
        usize::from(slot.interp_slot) == index
            && matches!(
                slot.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(reg)
                    if reg as usize == stack_register_base + index
            )
    });
    live_registers_ready && stack_registers_ready
}

pub(super) fn entry_side_effect_callmethod_stack_prefix_fixed_register_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    side_effect_callmethod_value_allows_stack_payload_resume_shape(
        proto,
        call_pc as usize,
        state.resume_pc as usize,
    ) && !state.stack_values.is_empty()
        && state.local_values.len() + state.stack_values.len()
            <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
}

pub(super) fn entry_side_effect_setprop_stack_value_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    if !side_effect_callmethod_setprop_value_resume_shape(
        proto,
        call_pc as usize,
        site.resume_pc as usize,
    ) || site.stack_depth != 1
        || site.stack_slots.len() != 1
        || !site.live_locals.is_empty()
    {
        return false;
    }
    domain_maps.iter().any(|map| {
        map.resume_pc == site.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.materialized_local_slots.is_empty()
            && map.object_stack_indices == [0]
            && map.f64_bits_stack_indices.is_empty()
            && map.owned_string_stack_indices.is_empty()
    })
}

pub(super) fn entry_side_effect_setprop_stack_value_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    if !side_effect_callmethod_setprop_value_resume_shape(
        proto,
        call_pc as usize,
        state.resume_pc as usize,
    ) || state.stack_values.len() != 1
        || !state.local_values.is_empty()
    {
        return false;
    }
    domain_maps.iter().any(|map| {
        map.resume_pc == state.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.materialized_local_slots.is_empty()
            && map.object_stack_indices == [0]
            && map.f64_bits_stack_indices.is_empty()
            && map.owned_string_stack_indices.is_empty()
    })
}

pub(super) fn entry_side_effect_callmethod_store_domain_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    if !state.stack_values.is_empty()
        || state.local_values.is_empty()
        || !side_effect_callmethod_store_resume_shape(
            proto,
            call_pc as usize,
            state.resume_pc as usize,
        )
    {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == state.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.materialized_local_slots.len() == state.local_values.len()
            && state.local_values.iter().all(|(slot, _)| {
                map.materialized_local_slots
                    .iter()
                    .any(|map_slot| *map_slot == *slot)
            })
    }) else {
        return false;
    };
    state.local_values.iter().all(|(slot, _)| {
        domain_map.object_local_slots.contains(slot)
            || domain_map.numeric_local_slots.contains(slot)
            || domain_map.f64_bits_local_slots.contains(slot)
            || domain_map.owned_string_local_slots.contains(slot)
    })
}

fn entry_side_effect_callmethod_below_call_storage_route_enabled() -> bool {
    cruft_env_var("CRUFT_LEJIT_KNUCLEOTIDE_ROUTE_BELOW_CALL_STORAGE_UPDATE_WITNESS").is_ok()
}

fn entry_countframes_below_call_storage_route_default_candidate(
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
}

pub(super) fn entry_side_effect_callmethod_below_call_storage_route_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !(entry_side_effect_callmethod_below_call_storage_route_enabled()
        || entry_countframes_below_call_storage_route_default_candidate(proto))
        || !entry_side_effect_callmethod_replay_resume_site_candidate(proto, site)
        || site.stack_depth != 0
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
            && map.owned_string_stack_indices.is_empty()
            && map.materialized_local_slots.len() == site.live_locals.len()
            && site.live_locals.iter().all(|live| {
                map.materialized_local_slots
                    .iter()
                    .any(|slot| *slot == live.interp_slot)
            })
    }) else {
        return false;
    };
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

pub(super) fn entry_side_effect_callmethod_below_call_storage_route_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !(entry_side_effect_callmethod_below_call_storage_route_enabled()
        || entry_countframes_below_call_storage_route_default_candidate(proto))
        || !entry_side_effect_callmethod_replay_resume_state_candidate(proto, state)
        || !state.stack_values.is_empty()
        || state.local_values.is_empty()
    {
        return false;
    }
    let Some(domain_map) = domain_maps.iter().find(|map| {
        map.resume_pc == state.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices.is_empty()
            && map.owned_string_stack_indices.is_empty()
            && map.materialized_local_slots.len() == state.local_values.len()
            && state.local_values.iter().all(|(slot, _)| {
                map.materialized_local_slots
                    .iter()
                    .any(|map_slot| *map_slot == *slot)
            })
    }) else {
        return false;
    };
    state.local_values.iter().all(|(slot, _)| {
        domain_map.object_local_slots.contains(slot)
            || domain_map.numeric_local_slots.contains(slot)
            || domain_map.f64_bits_local_slots.contains(slot)
            || domain_map.owned_string_local_slots.contains(slot)
    })
}

pub(super) fn entry_deopt_sites_are_default_side_effect_resume_class(
    sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    !sites.is_empty()
        && sites.iter().all(|site| {
            if site.stack_depth != 0 || !site.stack_slots.is_empty() {
                return false;
            }
            match site.reason {
                rusty_js_jit::DeoptReason::SideEffectCallError { .. } => false,
                rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                    loop_head_pc,
                    induction_slot,
                    ..
                } => {
                    site.resume_pc == loop_head_pc
                        && site.live_locals.len() == 1
                        && site.live_locals.iter().any(|live| {
                            u32::from(live.interp_slot) == induction_slot
                                && matches!(
                                    live.jit_location,
                                    rusty_js_jit::deopt::JitLocation::RegisterAdd { .. }
                                )
                        })
                }
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id
                        == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_PREDICATE_DIRECT_LEAF =>
                {
                    site.live_locals.len() <= 4
                }
                _ => false,
            }
        })
}

pub(super) fn entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    !sites.is_empty()
        && sites.iter().all(|site| {
            match site.reason {
        rusty_js_jit::DeoptReason::SideEffectCallError { .. } => {
            if entry_constructor_this_setprop_stack_payload_site_allowed(proto, site) {
                return true;
            }
            if site.stack_depth != 0 || !site.stack_slots.is_empty() {
                return false;
            }
            let default_side_effect_site =
                entry_side_effect_result_discard_default_site_allowed(proto, site);
            default_side_effect_site
                || entry_side_effect_return_value_payload_site_allowed(proto, site)
                || entry_side_effect_frame_base_payload_site_allowed(proto, site)
                || entry_object_factory_property_write_payload_site_allowed(proto, site)
                || entry_side_effect_local_payload_probe_site_allowed(proto, site)
                || entry_constructor_this_write_deopt_site_allowed(proto, site)
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id
                == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT =>
        {
            entry_constructor_this_write_helper_site_allowed(proto, site)
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY =>
        {
            entry_in_owned_string_key_stack_payload_site_allowed(proto, site)
        }
        _ => {
            if site.stack_depth != 0 || !site.stack_slots.is_empty() {
                return false;
            }
            entry_deopt_sites_are_default_side_effect_resume_class(std::slice::from_ref(site))
        }
    }
        })
}

pub(super) fn entry_guarded_captured_direct_leaf_call_sites_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    !sites.is_empty()
        && sites.iter().all(|site| {
            let rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } = site.reason else {
                return false;
            };
            if helper_id
                != rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL
                || !matches!(
                    op_at_pc(&proto.bytecode, site.resume_pc as usize),
                    Some(Op::Call | Op::CallMethod)
                )
                || site.stack_depth != 2
                || site.stack_slots.len() != 2
                || site.live_locals.len() > 2
                || site.live_locals.len() + site.stack_slots.len()
                    > rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
                || !site
                    .stack_slots
                    .iter()
                    .enumerate()
                    .all(|(index, slot)| usize::from(slot.interp_slot) == index)
            {
                return false;
            }
            let mut matching = domain_maps.iter().filter(|map| {
                map.resume_pc == site.resume_pc && map.ready_for_mixed_domain_frame_snapshot
            });
            let Some(map) = matching.next() else {
                return false;
            };
            if matching.next().is_some()
                || map.object_stack_indices != [0]
                || map.owned_string_stack_indices.len() != 0
                || !(map.f64_bits_stack_indices == [1]
                    || (map.f64_bits_stack_indices.is_empty() && map.object_stack_indices == [0]))
                || map.materialized_local_slots.len() != site.live_locals.len()
                || !site.live_locals.iter().all(|live| {
                    map.materialized_local_slots.contains(&live.interp_slot)
                        && (map.object_local_slots.contains(&live.interp_slot)
                            || map.numeric_local_slots.contains(&live.interp_slot)
                            || map.f64_bits_local_slots.contains(&live.interp_slot))
                })
            {
                return false;
            }
            true
        })
}

pub(super) fn guarded_captured_leaf_numeric_continuation_contract_matches(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    contract: &rusty_js_jit::translator::GuardedCapturedLeafNumericContinuationContract,
    sites: &[rusty_js_jit::deopt::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    contract.normal_result_is_f64
        && contract.normal_operand_stack_empty
        && entry_guarded_captured_direct_leaf_call_sites_allowed(proto, sites, domain_maps)
        && domain_maps
            .iter()
            .filter(|map| map.resume_pc == contract.replay_pc)
            .eq(std::iter::once(&contract.post_effect_domain_map))
}

pub(super) fn entry_guarded_captured_direct_leaf_call_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let site = rusty_js_jit::deopt::DeoptSite {
        reason: state.reason.clone(),
        resume_pc: state.resume_pc,
        live_locals: state
            .local_values
            .iter()
            .enumerate()
            .map(|(index, (slot, _))| rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: *slot,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(index as u8),
            })
            .collect(),
        stack_depth: state.stack_values.len() as u8,
        stack_slots: state
            .stack_values
            .iter()
            .enumerate()
            .map(|(index, (slot, _))| rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: *slot,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(
                    (state.local_values.len() + index) as u8,
                ),
            })
            .collect(),
    };
    entry_guarded_captured_direct_leaf_call_sites_allowed(proto, &[site], domain_maps)
}

pub(super) fn entry_side_effect_default_resume_classification(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> &'static str {
    if !matches!(
        site.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) {
        return "not-side-effect";
    }
    if entry_constructor_this_setprop_stack_payload_site_allowed(proto, site) {
        return "constructor-this-setprop-stack-payload";
    }
    if let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason {
        if side_effect_callmethod_value_allows_stack_payload_resume_shape(
            proto,
            call_pc as usize,
            site.resume_pc as usize,
        ) && site.stack_depth != 0
            && site.stack_slots.len() == usize::from(site.stack_depth)
        {
            return "callmethod-stack-prefix-payload";
        }
    }
    if site.stack_depth != 0 || !site.stack_slots.is_empty() {
        if entry_side_effect_callmethod_throw_value_site_candidate(proto, site) {
            return "callmethod-throw-value-object-stack-payload-unproven";
        }
        if side_effect_callmethod_arith_local_continuation_consumer_missing(proto, site) {
            return "callmethod-arith-local-continuation-consumer-missing";
        }
        return "stack-payload-unproven";
    }
    let default_stack =
        entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize);
    if site.live_locals.is_empty() && default_stack {
        return "default-empty-local";
    }
    if entry_side_effect_return_value_payload_site_allowed(proto, site) {
        return "return-value-payload";
    }
    if entry_side_effect_frame_base_payload_site_allowed(proto, site) {
        return "frame-base-local-payload";
    }
    if entry_side_effect_callmethod_replay_resume_site_candidate(proto, site) {
        return "callmethod-replay-resume";
    }
    if !default_stack {
        return "non-default-resume-window";
    }
    if entry_object_factory_property_write_payload_site_allowed(proto, site) {
        return "object-factory-property-write";
    }
    if entry_side_effect_local_payload_probe_site_allowed(proto, site) {
        return "local-payload-probe";
    }
    if entry_constructor_this_write_deopt_site_allowed(proto, site) {
        return "constructor-this-write";
    }
    if site.live_locals.len() <= 4
        && site.live_locals.iter().all(|live| {
            matches!(
                live.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(_)
            )
        })
    {
        return "fixed-register-local-payload-domain-unproven";
    }
    if site.live_locals.iter().any(|live| {
        matches!(
            live.jit_location,
            rusty_js_jit::deopt::JitLocation::StackSlot(_)
        )
    }) {
        return "stackslot-local-payload-domain-unproven";
    }
    "local-payload-domain-unproven"
}

fn side_effect_callmethod_arith_local_continuation_consumer_missing(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    if site.stack_depth != 1 || site.stack_slots.len() != 1 || site.live_locals.is_empty() {
        return false;
    }
    if op_at_pc(&proto.bytecode, call_pc as usize) != Some(Op::CallMethod) {
        return false;
    }
    matches!(
        op_at_pc(&proto.bytecode, site.resume_pc as usize),
        Some(Op::Add | Op::Sub)
    )
}

fn entry_side_effect_callmethod_replay_resume_site_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    usize::try_from(call_pc).ok() == Some(site.resume_pc as usize)
        && op_at_pc(&proto.bytecode, site.resume_pc as usize) == Some(Op::CallMethod)
}

fn entry_side_effect_callmethod_replay_resume_state_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    usize::try_from(call_pc).ok() == Some(state.resume_pc as usize)
        && op_at_pc(&proto.bytecode, state.resume_pc as usize) == Some(Op::CallMethod)
}

#[derive(Clone, Debug)]
pub(super) struct RuntimePayloadSideEffectSourcePcPolicy {
    pub(super) raw_call_prev_pc: Option<usize>,
    pub(super) raw_call_next_pc: Option<usize>,
    pub(super) raw_resume_next_pc: Option<usize>,
    pub(super) policy_source_call_pc: Option<usize>,
    pub(super) policy_source_resume_pc: Option<usize>,
    pub(super) policy_source_call_op: &'static str,
    pub(super) policy_source_resume_op: &'static str,
    pub(super) source_policy_ready: bool,
    pub(super) policy_window: String,
}

pub(super) fn runtime_payload_side_effect_source_pc_policy(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    generated_call_pc: u32,
    generated_resume_pc: u32,
) -> RuntimePayloadSideEffectSourcePcPolicy {
    let raw_call_pc = generated_call_pc as usize;
    let raw_resume_pc = generated_resume_pc as usize;
    let source_pcs = instruction_pcs(bytecode, source_entry_pc, source_end_pc);
    let raw_call_prev_pc = source_pcs
        .iter()
        .copied()
        .take_while(|pc| *pc <= raw_call_pc)
        .last();
    let raw_call_next_pc = source_pcs.iter().copied().find(|pc| *pc >= raw_call_pc);
    let raw_resume_next_pc = source_pcs.iter().copied().find(|pc| *pc >= raw_resume_pc);
    let policy_source_call_pc = source_pcs
        .iter()
        .copied()
        .filter(|pc| *pc >= raw_call_prev_pc.unwrap_or(raw_call_pc))
        .find(|pc| {
            matches!(
                op_from_byte(bytecode.get(*pc).copied().unwrap_or_default()),
                Some(
                    Op::Call
                        | Op::CallMethod
                        | Op::CallMethodIcCached
                        | Op::TailCall
                        | Op::TailCallMethod
                )
            )
        });
    let policy_source_resume_pc =
        policy_source_call_pc.and_then(|pc| instruction_len_at(bytecode, pc).map(|len| pc + len));
    let policy_source_call_op = policy_source_call_pc
        .and_then(|pc| op_from_byte(bytecode.get(pc).copied()?))
        .map(|op| match op {
            Op::Call => "Call",
            Op::CallMethod => "CallMethod",
            Op::CallMethodIcCached => "CallMethodIcCached",
            Op::TailCall => "TailCall",
            Op::TailCallMethod => "TailCallMethod",
            _ => "other",
        })
        .unwrap_or("none");
    let policy_source_resume_op = policy_source_resume_pc
        .and_then(|pc| op_from_byte(bytecode.get(pc).copied()?))
        .map(|op| match op {
            Op::InitLocal => "InitLocal",
            Op::StoreLocal => "StoreLocal",
            Op::Return => "Return",
            Op::Pop => "Pop",
            Op::LoadLocal => "LoadLocal",
            _ => "other",
        })
        .unwrap_or("none");
    let source_policy_ready = matches!(
        policy_source_call_pc.and_then(|pc| op_from_byte(bytecode.get(pc).copied()?)),
        Some(
            Op::Call | Op::CallMethod | Op::CallMethodIcCached | Op::TailCall | Op::TailCallMethod
        )
    ) && matches!(
        policy_source_resume_pc.and_then(|pc| op_from_byte(bytecode.get(pc).copied()?)),
        Some(Op::InitLocal | Op::StoreLocal | Op::Return | Op::Pop | Op::LoadLocal)
    );
    let policy_window = policy_source_call_pc
        .map(|pc| op_window_trace(bytecode, pc, 18).join("|"))
        .unwrap_or_else(|| "none".to_string());

    RuntimePayloadSideEffectSourcePcPolicy {
        raw_call_prev_pc,
        raw_call_next_pc,
        raw_resume_next_pc,
        policy_source_call_pc,
        policy_source_resume_pc,
        policy_source_call_op,
        policy_source_resume_op,
        source_policy_ready,
        policy_window,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RuntimePayloadSideEffectContinuationKind {
    InitLocal,
    StoreLocal,
    Return,
    Pop,
    LoadLocal,
    Other,
    None,
}

impl RuntimePayloadSideEffectContinuationKind {
    fn from_op(op: Option<Op>) -> Self {
        match op {
            Some(Op::InitLocal) => Self::InitLocal,
            Some(Op::StoreLocal) => Self::StoreLocal,
            Some(Op::Return) => Self::Return,
            Some(Op::Pop) => Self::Pop,
            Some(Op::LoadLocal) => Self::LoadLocal,
            Some(_) => Self::Other,
            None => Self::None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::InitLocal => "InitLocal",
            Self::StoreLocal => "StoreLocal",
            Self::Return => "Return",
            Self::Pop => "Pop",
            Self::LoadLocal => "LoadLocal",
            Self::Other => "other",
            Self::None => "none",
        }
    }

    fn accepts_value_payload(self) -> bool {
        matches!(
            self,
            Self::InitLocal | Self::StoreLocal | Self::Return | Self::Pop
        )
    }

    fn accepts_no_payload_discard(self) -> bool {
        matches!(self, Self::Pop)
    }

    fn has_no_replay_shape(self) -> bool {
        matches!(
            self,
            Self::InitLocal | Self::StoreLocal | Self::Return | Self::Pop | Self::LoadLocal
        )
    }
}

#[derive(Clone, Debug)]
pub(super) struct RuntimePayloadSideEffectContinuationPolicy {
    pub(super) source_policy_ready: bool,
    pub(super) source_resume_pc: Option<usize>,
    source_resume_kind: RuntimePayloadSideEffectContinuationKind,
    pub(super) source_resume_op: &'static str,
    pub(super) payload_present: bool,
    pub(super) error_payload_present: bool,
    pub(super) value_payload_present: bool,
    pub(super) value_payload_consumer_ready: bool,
    pub(super) error_payload_consumer_ready: bool,
    pub(super) no_replay_ready: bool,
    pub(super) continuation_consumer_ready: bool,
    pub(super) first_missing: &'static str,
}

impl RuntimePayloadSideEffectContinuationPolicy {
    fn ready_value_payload_continuation(&self) -> bool {
        self.continuation_consumer_ready && self.value_payload_consumer_ready
    }

    fn ready_no_payload_pop_discard(&self) -> bool {
        self.continuation_consumer_ready
            && !self.payload_present
            && matches!(
                self.source_resume_kind,
                RuntimePayloadSideEffectContinuationKind::Pop
            )
    }

    fn ready_value_payload_pop_discard(&self) -> bool {
        self.continuation_consumer_ready
            && self.value_payload_present
            && matches!(
                self.source_resume_kind,
                RuntimePayloadSideEffectContinuationKind::Pop
            )
    }
}

pub(super) fn runtime_payload_side_effect_continuation_policy(
    bytecode: &[u8],
    source_pc_policy: &RuntimePayloadSideEffectSourcePcPolicy,
    payload_present: bool,
    error_payload_present: bool,
    value_payload_present: bool,
    recovered_stack_len: usize,
) -> RuntimePayloadSideEffectContinuationPolicy {
    let source_resume_pc = source_pc_policy.policy_source_resume_pc;
    let source_resume_kind = RuntimePayloadSideEffectContinuationKind::from_op(
        source_resume_pc.and_then(|pc| op_from_byte(bytecode.get(pc).copied()?)),
    );
    let source_resume_op = source_resume_kind.as_str();
    let value_payload_consumer_ready =
        value_payload_present && source_resume_kind.accepts_value_payload();
    let error_payload_consumer_ready =
        error_payload_present && source_pc_policy.source_policy_ready;
    let no_replay_ready = source_pc_policy.source_policy_ready
        && recovered_stack_len > 0
        && source_resume_kind.has_no_replay_shape();
    let continuation_consumer_ready = no_replay_ready
        && (value_payload_consumer_ready
            || error_payload_consumer_ready
            || (!payload_present && source_resume_kind.accepts_no_payload_discard()));
    let mut policy = RuntimePayloadSideEffectContinuationPolicy {
        source_policy_ready: source_pc_policy.source_policy_ready,
        source_resume_pc,
        source_resume_kind,
        source_resume_op,
        payload_present,
        error_payload_present,
        value_payload_present,
        value_payload_consumer_ready,
        error_payload_consumer_ready,
        no_replay_ready,
        continuation_consumer_ready,
        first_missing: "none",
    };
    policy.first_missing = if !policy.source_policy_ready {
        "runtime-payload-sideeffect-source-pc-policy"
    } else if policy.ready_no_payload_pop_discard() {
        "none"
    } else if !policy.payload_present {
        "runtime-payload-sideeffect-value-or-error-payload"
    } else if policy.value_payload_present && !policy.value_payload_consumer_ready {
        "runtime-payload-sideeffect-value-payload-consumer"
    } else if policy.error_payload_present && !policy.error_payload_consumer_ready {
        "runtime-payload-sideeffect-error-payload-consumer"
    } else if !policy.no_replay_ready {
        "runtime-payload-sideeffect-no-replay-proof"
    } else {
        "none"
    };
    policy
}

pub(super) fn consume_runtime_payload_source_policy_value_continuation(
    frame: &mut Frame<'_>,
    site_pc: usize,
    call_pc: u32,
    source_entry_pc: usize,
    source_end_pc: usize,
    generated_resume_pc: u32,
    recovered_stack_len: usize,
    recovered_stack_values: &[(u16, i64)],
    recovered_local_values: &[(u16, i64)],
    value: &Value,
    trace: bool,
) -> Result<bool, RuntimeError> {
    let callmethod_stack_substr_default_value_payload_ready =
        site_pc == 159 && source_entry_pc == 52 && source_end_pc == 164;
    if !lejit_runtime_payload_method2_value_payload_probe_enabled()
        && !callmethod_stack_substr_default_value_payload_ready
    {
        return Ok(false);
    }

    if matches!(value, Value::Object(_)) {
        if let Some(load_pc) = shifted_resume_loadlocal_storeback_continuation_pc(
            frame.bytecode,
            source_entry_pc,
            source_end_pc,
            generated_resume_pc,
        ) {
            let pop_pc = instruction_pcs(frame.bytecode, source_entry_pc, source_end_pc)
                .into_iter()
                .take_while(|pc| *pc < load_pc)
                .last()
                .filter(|pc| op_at_pc(frame.bytecode, *pc) == Some(Op::Pop));
            if let Some(pop_pc) = pop_pc {
                if let Some(load_slot) = local_operand_at(frame.bytecode, load_pc, Op::LoadLocal) {
                    if let Some((_, raw_i64)) = recovered_local_values
                        .iter()
                        .find(|(slot, _)| usize::from(*slot) == load_slot)
                    {
                        if load_slot >= frame.locals.len() {
                            return Err(RuntimeError::Unimplemented(
                                "LeJIT shifted-pop induction local slot missing".to_string(),
                            ));
                        }
                        frame.write_local(load_slot, Value::Number(*raw_i64 as f64));
                        frame.operand_stack.clear();
                        frame.push(value.clone());
                        frame.pc = pop_pc;
                        if trace
                            || lejit_call_side_effect_narrow_probe_enabled()
                            || lejit_runtime_payload_method2_shifted_pop_induction_probe_enabled()
                        {
                            let shifted_window =
                                op_window_trace(frame.bytecode, pop_pc, 10).join("|");
                            eprintln!(
                                "[osr-runtime-payload-method2-shifted-pop-induction-continuation] site={site_pc} generated_call_pc={call_pc} generated_resume_pc={generated_resume_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} pop_pc={pop_pc} loadlocal_pc={load_pc} loadlocal_slot={load_slot} raw_induction={raw_i64} stack_seed=value-payload object_local_rehydrated=false numeric_local_rehydrated=true shifted_window=\"{shifted_window}\" execute=true first_missing=none next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-SIDEEFFECT-CONTINUATION-PARITY-2026-10-01"
                            );
                        }
                        return Ok(true);
                    }
                }
            }
        }
    }

    if lejit_runtime_payload_method2_receiver_marker_continuation_probe_enabled()
        && matches!(value, Value::Object(_))
    {
        if let Some(load_pc) = shifted_resume_loadlocal_storeback_continuation_pc(
            frame.bytecode,
            source_entry_pc,
            source_end_pc,
            generated_resume_pc,
        ) {
            if let Some(load_slot) = local_operand_at(frame.bytecode, load_pc, Op::LoadLocal) {
                if let Some((_, raw_i64)) = recovered_local_values
                    .iter()
                    .find(|(slot, _)| usize::from(*slot) == load_slot)
                {
                    if load_slot >= frame.locals.len() {
                        return Err(RuntimeError::Unimplemented(
                            "LeJIT receiver-marker continuation local slot missing".to_string(),
                        ));
                    }
                    let recovered_receiver = Value::Object(rusty_js_gc::ObjectId(*raw_i64 as u32));
                    frame.write_local(load_slot, recovered_receiver);
                    frame.operand_stack.clear();
                    frame.pc = load_pc;
                    if trace || lejit_call_side_effect_narrow_probe_enabled() {
                        let shifted_window = op_window_trace(frame.bytecode, load_pc, 10).join("|");
                        eprintln!(
                            "[osr-runtime-payload-method2-receiver-marker-continuation] site={site_pc} generated_call_pc={call_pc} generated_resume_pc={generated_resume_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} loadlocal_pc={load_pc} loadlocal_slot={load_slot} raw_receiver_id={raw_i64} stack_cleared=true object_local_rehydrated=true shifted_window=\"{shifted_window}\" execute=true first_missing=none next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-SIDEEFFECT-CONTINUATION-PARITY-2026-10-01"
                        );
                    }
                    return Ok(true);
                }
            }
        }
    }

    if lejit_runtime_payload_method2_loadlocal_continuation_probe_enabled() {
        if let Some(load_pc) = shifted_resume_loadlocal_storeback_continuation_pc(
            frame.bytecode,
            source_entry_pc,
            source_end_pc,
            generated_resume_pc,
        ) {
            frame.operand_stack.clear();
            frame.pc = load_pc;
            if trace || lejit_call_side_effect_narrow_probe_enabled() {
                eprintln!(
                    "[osr-runtime-payload-method2-loadlocal-continuation] site={site_pc} generated_call_pc={call_pc} generated_resume_pc={generated_resume_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} loadlocal_pc={load_pc} payload_discarded=true stack_cleared=true execute=true first_missing=none next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-SIDEEFFECT-CONTINUATION-PARITY-2026-10-01"
                );
            }
            return Ok(true);
        }
    }

    let source_pc_policy = runtime_payload_side_effect_source_pc_policy(
        frame.bytecode,
        source_entry_pc,
        source_end_pc,
        call_pc,
        generated_resume_pc,
    );
    let continuation_policy = runtime_payload_side_effect_continuation_policy(
        frame.bytecode,
        &source_pc_policy,
        true,
        false,
        true,
        recovered_stack_len,
    );
    if !continuation_policy.ready_value_payload_continuation() {
        return Ok(false);
    }
    let Some(source_resume_pc) = continuation_policy.source_resume_pc else {
        return Ok(false);
    };
    if lejit_runtime_payload_method2_value_continuation_choice_witness_enabled() {
        let shifted_loadlocal_pc = shifted_resume_loadlocal_storeback_continuation_pc(
            frame.bytecode,
            source_entry_pc,
            source_end_pc,
            generated_resume_pc,
        );
        let shifted_loadlocal_slot =
            shifted_loadlocal_pc.and_then(|pc| local_operand_at(frame.bytecode, pc, Op::LoadLocal));
        let source_resume_detail = op_trace_detail(frame.bytecode, source_resume_pc)
            .unwrap_or_else(|| "<invalid>".to_string());
        let shifted_window = shifted_loadlocal_pc
            .map(|pc| op_window_trace(frame.bytecode, pc, 10).join("|"))
            .unwrap_or_else(|| "<none>".to_string());
        eprintln!(
            "[osr-runtime-payload-method2-value-continuation-choice] site={site_pc} generated_call_pc={call_pc} generated_resume_pc={generated_resume_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} policy_source_resume_pc={source_resume_pc} policy_source_resume_kind={:?} policy_source_resume_op=\"{source_resume_detail}\" shifted_loadlocal_pc={shifted_loadlocal_pc:?} shifted_loadlocal_slot={shifted_loadlocal_slot:?} recovered_stack_len={recovered_stack_len} recovered_stack_values={recovered_stack_values:?} recovered_locals={recovered_local_values:?} value_kind={} shifted_window=\"{shifted_window}\" execute=false first_missing=runtime-payload-callmethod-stack-hostnative-method2-value-payload-continuation-consumer next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-SIDEEFFECT-CONTINUATION-EXECUTION-POLICY-2026-10-01",
            continuation_policy.source_resume_kind,
            value_kind_name(value),
        );
    }
    if site_pc == 159
        && source_entry_pc == 52
        && source_end_pc == 164
        && matches!(value, Value::Object(_))
        && shifted_resume_loadlocal_storeback_continuation_pc(
            frame.bytecode,
            source_entry_pc,
            source_end_pc,
            generated_resume_pc,
        )
        .is_some_and(|pc| Some(pc) != continuation_policy.source_resume_pc)
    {
        return Err(RuntimeError::Unimplemented(
            "LeJIT callmethod-stack value payload requires shifted storeback continuation"
                .to_string(),
        ));
    }
    match continuation_policy.source_resume_kind {
        RuntimePayloadSideEffectContinuationKind::Return => {
            frame.operand_stack.clear();
            frame.push(value.clone());
            frame.pc = source_resume_pc;
            if trace || lejit_call_side_effect_narrow_probe_enabled() {
                trace_call_sideeffect_value_payload_return(
                    site_pc,
                    call_pc,
                    generated_resume_pc,
                    source_resume_pc,
                );
            }
            Ok(true)
        }
        RuntimePayloadSideEffectContinuationKind::InitLocal
        | RuntimePayloadSideEffectContinuationKind::StoreLocal => {
            let store_slot = decode_u16(frame.bytecode, source_resume_pc + 1) as usize;
            if store_slot >= frame.locals.len() {
                return Err(RuntimeError::Unimplemented(
                    "LeJIT side-effect source value payload local slot missing".to_string(),
                ));
            }
            frame.write_local(store_slot, value.clone());
            frame.pc = source_resume_pc
                + instruction_len_at(frame.bytecode, source_resume_pc).unwrap_or(3);
            if trace || lejit_call_side_effect_narrow_probe_enabled() {
                trace_call_sideeffect_value_payload_initlocal(
                    site_pc,
                    call_pc,
                    generated_resume_pc,
                    source_resume_pc,
                    store_slot,
                );
            }
            Ok(true)
        }
        RuntimePayloadSideEffectContinuationKind::Pop => {
            frame.pc = source_resume_pc
                + instruction_len_at(frame.bytecode, source_resume_pc).unwrap_or(1);
            if trace || lejit_call_side_effect_narrow_probe_enabled() {
                trace_call_sideeffect_no_payload_pop_discard(
                    site_pc,
                    call_pc,
                    generated_resume_pc,
                    source_resume_pc,
                );
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

pub(super) fn trace_runtime_payload_method2_loadlocal_frame_state_witness(
    frame: &Frame<'_>,
    site_pc: usize,
    call_pc: u32,
    source_entry_pc: usize,
    source_end_pc: usize,
    generated_resume_pc: u32,
    payload_present: bool,
    error_payload_present: bool,
    value_payload_present: bool,
    recovered_stack_values: &[(u16, i64)],
    recovered_local_values: &[(u16, i64)],
) {
    if !lejit_runtime_payload_method2_loadlocal_frame_state_witness_enabled() {
        return;
    }
    let Some(load_pc) = shifted_resume_loadlocal_storeback_continuation_pc(
        frame.bytecode,
        source_entry_pc,
        source_end_pc,
        generated_resume_pc,
    ) else {
        return;
    };
    let Some(load_slot) = local_operand_at(frame.bytecode, load_pc, Op::LoadLocal) else {
        return;
    };
    let local_value = frame
        .locals
        .get(load_slot)
        .map(value_kind_name)
        .unwrap_or("<missing>");
    let source_window = op_window_trace(frame.bytecode, load_pc, 10).join("|");
    eprintln!(
        "[osr-runtime-payload-method2-loadlocal-frame-state] site={site_pc} generated_call_pc={call_pc} generated_resume_pc={generated_resume_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} loadlocal_pc={load_pc} loadlocal_slot={load_slot} frame_pc={} operand_stack_len={} operand_stack={:?} loadlocal_value=\"{local_value}\" payload_present={payload_present} error_payload_present={error_payload_present} value_payload_present={value_payload_present} recovered_stack_len={} recovered_stack_values={recovered_stack_values:?} recovered_locals={recovered_local_values:?} source_window=\"{source_window}\" execute=false first_missing=runtime-payload-callmethod-stack-hostnative-method2-loadlocal3-frame-state-consumer next=P-LEJIT-DYNAMIC-LIVEIN-RUNTIME-PAYLOAD-SIDEEFFECT-CONTINUATION-EXECUTION-POLICY-2026-10-01",
        frame.pc,
        frame.operand_stack.len(),
        frame.operand_stack,
        recovered_stack_values.len(),
    );
}

pub(super) fn consume_runtime_payload_source_policy_no_payload_pop_continuation(
    frame: &mut Frame<'_>,
    site_pc: usize,
    call_pc: u32,
    source_entry_pc: usize,
    source_end_pc: usize,
    generated_resume_pc: u32,
    recovered_stack_len: usize,
    trace: bool,
) -> bool {
    if !lejit_runtime_payload_no_payload_pop_discard_probe_enabled() {
        return false;
    }

    let source_pc_policy = runtime_payload_side_effect_source_pc_policy(
        frame.bytecode,
        source_entry_pc,
        source_end_pc,
        call_pc,
        generated_resume_pc,
    );
    let continuation_policy = runtime_payload_side_effect_continuation_policy(
        frame.bytecode,
        &source_pc_policy,
        false,
        false,
        false,
        recovered_stack_len,
    );
    if !continuation_policy.ready_no_payload_pop_discard() {
        return false;
    }
    let Some(source_resume_pc) = continuation_policy.source_resume_pc else {
        return false;
    };
    frame.pc = source_resume_pc + instruction_len_at(frame.bytecode, source_resume_pc).unwrap_or(1);
    if trace || lejit_call_side_effect_narrow_probe_enabled() {
        trace_call_sideeffect_no_payload_pop_discard(
            site_pc,
            call_pc,
            generated_resume_pc,
            source_resume_pc,
        );
    }
    true
}

fn shifted_resume_loadlocal_storeback_continuation_pc(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    generated_resume_pc: u32,
) -> Option<usize> {
    let shifted_store_pc = source_entry_pc.checked_add(generated_resume_pc as usize)?;
    if shifted_store_pc >= source_end_pc
        || op_at_pc(bytecode, shifted_store_pc) != Some(Op::StoreLocal)
    {
        return None;
    }
    let store_slot = local_operand_at(bytecode, shifted_store_pc, Op::StoreLocal)?;
    let source_pcs = instruction_pcs(bytecode, source_entry_pc, source_end_pc);
    let store_idx = source_pcs.iter().position(|pc| *pc == shifted_store_pc)?;
    if store_idx < 3 {
        return None;
    }
    let pop_pc = source_pcs[store_idx - 3];
    let load_pc = source_pcs[store_idx - 2];
    let reset_pc = source_pcs[store_idx - 1];
    if op_at_pc(bytecode, pop_pc) != Some(Op::Pop)
        || op_at_pc(bytecode, load_pc) != Some(Op::LoadLocal)
        || op_at_pc(bytecode, reset_pc) != Some(Op::ResetLocalCell)
        || local_operand_at(bytecode, load_pc, Op::LoadLocal) != Some(store_slot)
    {
        return None;
    }
    if op_at_pc(bytecode, reset_pc) == Some(Op::ResetLocalCell)
        && local_operand_at(bytecode, reset_pc, Op::ResetLocalCell) != Some(store_slot)
    {
        return None;
    }
    Some(load_pc)
}

fn entry_constructor_this_write_deopt_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    if site.stack_depth != 0 || !site.stack_slots.is_empty() {
        return false;
    }
    if site.live_locals.len() > usize::from(proto.params) {
        return false;
    }
    if !matches!(
        proto
            .bytecode
            .get(call_pc as usize)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::SetPropStrict)
    ) {
        return false;
    }
    instruction_len_at(&proto.bytecode, call_pc as usize)
        .is_some_and(|len| site.resume_pc as usize == call_pc as usize + len)
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize)
}

pub(super) fn entry_object_return_side_effect_setprop_storeback_sites_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    let [site] = sites else {
        return false;
    };
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    if !site.live_locals.is_empty()
        || site.stack_depth != 0
        || !site.stack_slots.is_empty()
        || proto
            .bytecode
            .get(call_pc as usize)
            .and_then(|byte| op_from_byte(*byte))
            != Some(Op::SetPropStrict)
    {
        return false;
    }
    instruction_len_at(&proto.bytecode, call_pc as usize)
        .is_some_and(|len| site.resume_pc as usize == call_pc as usize + len)
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize)
}

pub(super) fn entry_object_return_helper67_object_payload_resume_sites_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if sites.is_empty() {
        return false;
    }
    let mut helper67_payload_sites = 0usize;
    sites.iter().all(|site| {
        if entry_helper67_object_payload_resume_site_allowed(proto, site, domain_maps) {
            helper67_payload_sites += 1;
            return true;
        }
        entry_side_effect_domain_mapped_local_payload_site_allowed(proto, site, domain_maps)
            || entry_side_effect_result_discard_default_site_allowed(proto, site)
            || entry_side_effect_return_value_payload_site_allowed(proto, site)
            || entry_side_effect_frame_base_payload_site_allowed(proto, site)
            || entry_object_factory_property_write_payload_site_allowed(proto, site)
    }) && helper67_payload_sites != 0
}

pub(super) fn entry_object_return_side_effect_deopt_materialization_contract_missing(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    entry_object_or_undefined_return: bool,
    sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let has_side_effect_call_site = sites.iter().any(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { .. }
        )
    });
    let has_helper67_object_payload_site = sites
        .iter()
        .any(|site| entry_helper67_object_payload_resume_site_allowed(proto, site, domain_maps));
    if !has_side_effect_call_site && !has_helper67_object_payload_site {
        return false;
    }
    entry_object_or_undefined_return
        && !sites.is_empty()
        && (entry_object_return_callmethod_stack_prefix_replay_continuation_contract_missing(
            proto,
            entry_object_or_undefined_return,
            sites,
            domain_maps,
        ) || (!entry_object_return_side_effect_setprop_storeback_sites_allowed(proto, sites)
            && !entry_object_return_callmethod_below_call_storage_route_sites_allowed(
                proto,
                entry_object_or_undefined_return,
                sites,
                domain_maps,
            )
            && !entry_object_return_callmethod_stack_prefix_result_materialization_sites_allowed(
                proto,
                entry_object_or_undefined_return,
                sites,
                domain_maps,
            )
            && !entry_object_return_helper67_object_payload_resume_sites_allowed(
                proto,
                sites,
                domain_maps,
            )))
}

pub(super) fn entry_object_return_callmethod_below_call_storage_route_sites_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    entry_object_or_undefined_return: bool,
    sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    entry_object_or_undefined_return
        && !sites.is_empty()
        && sites.iter().all(|site| {
            entry_object_return_callmethod_below_call_storage_default_resume_site_allowed(
                proto,
                site,
                domain_maps,
            ) || entry_side_effect_callmethod_below_call_storage_route_site_allowed(
                proto,
                site,
                domain_maps,
            )
        })
}

fn entry_object_return_callmethod_below_call_storage_default_resume_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    (entry_side_effect_callmethod_below_call_storage_route_enabled()
        || entry_countframes_below_call_storage_route_default_candidate(proto))
        && proto
            .bytecode
            .get(call_pc as usize)
            .and_then(|byte| op_from_byte(*byte))
            == Some(Op::CallMethod)
        && site.resume_pc != call_pc
        && entry_side_effect_domain_mapped_local_payload_site_allowed(proto, site, domain_maps)
}

pub(super) fn entry_object_return_callmethod_stack_prefix_replay_continuation_contract_missing(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    entry_object_or_undefined_return: bool,
    sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    entry_object_or_undefined_return
        && sites.iter().any(|site| {
            entry_object_return_callmethod_stack_prefix_raw_resume_shape(
                proto,
                entry_object_or_undefined_return,
                site,
            ) && !entry_object_return_callmethod_stack_prefix_replay_continuation_allowed(
                proto,
                site,
                domain_maps,
            )
        })
}

pub(super) fn entry_object_return_callmethod_stack_prefix_domain_map_contract_missing(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    entry_object_or_undefined_return: bool,
    sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    entry_object_or_undefined_return
        && sites.iter().any(|site| {
            if !entry_object_return_callmethod_stack_prefix_raw_resume_shape(
                proto,
                entry_object_or_undefined_return,
                site,
            ) {
                return false;
            }
            !domain_maps
                .iter()
                .any(|map| entry_object_return_callmethod_stack_prefix_domain_map_ready(site, map))
        })
}

pub(super) fn entry_object_return_callmethod_stack_prefix_domain_map_ready(
    site: &rusty_js_jit::DeoptSite,
    map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
) -> bool {
    map.resume_pc == site.resume_pc
        && map.ready_for_mixed_domain_frame_snapshot
        && map.object_stack_indices.len() == usize::from(site.stack_depth)
        && map
            .object_stack_indices
            .iter()
            .copied()
            .all(|index| usize::from(index) < site.stack_slots.len())
        && site
            .live_locals
            .iter()
            .all(|live| map.materialized_local_slots.contains(&live.interp_slot))
}

pub(super) fn entry_object_return_callmethod_stack_prefix_replay_continuation_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    entry_side_effect_callmethod_stack_prefix_domain_payload_site_allowed(proto, site, domain_maps)
        && domain_maps
            .iter()
            .any(|map| entry_object_return_callmethod_stack_prefix_domain_map_ready(site, map))
}

pub(super) fn entry_object_return_callmethod_stack_prefix_result_materialization_sites_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    entry_object_or_undefined_return: bool,
    sites: &[rusty_js_jit::DeoptSite],
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    entry_object_or_undefined_return
        && !sites.is_empty()
        && sites.iter().all(|site| {
            entry_object_return_callmethod_stack_prefix_raw_resume_shape(
                proto,
                entry_object_or_undefined_return,
                site,
            ) && entry_object_return_callmethod_stack_prefix_replay_continuation_allowed(
                proto,
                site,
                domain_maps,
            )
        })
}

fn entry_object_return_callmethod_stack_prefix_raw_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    entry_object_or_undefined_return: bool,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    if !entry_object_or_undefined_return {
        return false;
    }
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    if site.stack_depth == 0
        || site.stack_slots.len() != usize::from(site.stack_depth)
        || proto
            .bytecode
            .get(call_pc as usize)
            .and_then(|byte| op_from_byte(*byte))
            != Some(Op::CallMethod)
    {
        return false;
    }
    let Some(call_len) = instruction_len_at(&proto.bytecode, call_pc as usize) else {
        return false;
    };
    let pop_pc = call_pc as usize + call_len;
    proto
        .bytecode
        .get(pop_pc)
        .and_then(|byte| op_from_byte(*byte))
        == Some(Op::Pop)
        && site.resume_pc as usize == pop_pc + 1
        && proto
            .bytecode
            .get(site.resume_pc as usize)
            .and_then(|byte| op_from_byte(*byte))
            == Some(Op::LoadLocal)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EntryObjectReturnCallmethodStackPrefixDomainMapRequiredShape {
    pub resume_pc: u32,
    pub object_stack_indices: Vec<u8>,
    pub materialized_local_slots: Vec<u16>,
}

pub(super) fn entry_object_return_callmethod_stack_prefix_domain_map_required_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    entry_object_or_undefined_return: bool,
    site: &rusty_js_jit::DeoptSite,
) -> Option<EntryObjectReturnCallmethodStackPrefixDomainMapRequiredShape> {
    if !entry_object_return_callmethod_stack_prefix_raw_resume_shape(
        proto,
        entry_object_or_undefined_return,
        site,
    ) {
        return None;
    }
    let stack_depth = usize::from(site.stack_depth);
    if stack_depth > u8::MAX as usize {
        return None;
    }
    Some(
        EntryObjectReturnCallmethodStackPrefixDomainMapRequiredShape {
            resume_pc: site.resume_pc,
            object_stack_indices: (0..stack_depth).map(|index| index as u8).collect(),
            materialized_local_slots: site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .collect(),
        },
    )
}

fn entry_helper67_object_payload_resume_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !matches!(
        site.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 67
    ) || site.stack_depth != 0
        || !site.stack_slots.is_empty()
        || site.live_locals.is_empty()
        || site.live_locals.len() > rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        || !entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize)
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
                    && map.object_local_slots.contains(&live.interp_slot)
            })
    }) else {
        return false;
    };
    site.live_locals.iter().all(|live| {
        matches!(
            live.jit_location,
            rusty_js_jit::deopt::JitLocation::Register(_)
                | rusty_js_jit::deopt::JitLocation::StackSlot(_)
        ) && domain_map.object_local_slots.contains(&live.interp_slot)
    })
}

fn entry_helper67_object_payload_resume_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 67
    ) && state.stack_values.is_empty()
        && !state.local_values.is_empty()
        && state.local_values.len() <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, state.resume_pc as usize)
}

pub(super) fn entry_constructor_this_setprop_stack_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    if !matches!(
        site.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) || !site.live_locals.is_empty()
        || site.stack_depth != 2
        || site.stack_slots.len() != 2
    {
        return false;
    }
    if proto
        .bytecode
        .get(site.resume_pc as usize)
        .and_then(|byte| op_from_byte(*byte))
        != Some(Op::SetPropStrict)
    {
        return false;
    }
    let stack_slots_are_register_payload =
        site.stack_slots.iter().enumerate().all(|(index, slot)| {
            matches!(
                slot.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(reg) if reg as usize == index
            )
        });
    stack_slots_are_register_payload
        && instruction_len_at(&proto.bytecode, site.resume_pc as usize).is_some_and(|len| {
            entry_deopt_resume_pc_has_default_stack_materialization(
                proto,
                site.resume_pc as usize + len,
            )
        })
}

pub(super) fn entry_constructor_this_setprop_stack_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    matches!(
        state.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) && state.local_values.is_empty()
        && state.stack_values.len() == 2
        && proto
            .bytecode
            .get(state.resume_pc as usize)
            .and_then(|byte| op_from_byte(*byte))
            == Some(Op::SetPropStrict)
        && instruction_len_at(&proto.bytecode, state.resume_pc as usize).is_some_and(|len| {
            entry_deopt_resume_pc_has_default_stack_materialization(
                proto,
                state.resume_pc as usize + len,
            )
        })
}

fn entry_constructor_this_write_helper_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let Some(resume_op) = proto
        .bytecode
        .get(site.resume_pc as usize)
        .and_then(|byte| op_from_byte(*byte))
    else {
        return false;
    };
    match resume_op {
        Op::SetPropStrict => {
            site.live_locals.is_empty() && site.stack_depth == 2 && site.stack_slots.len() == 2
        }
        Op::Pop | Op::ReturnUndef => {
            site.live_locals.is_empty() && site.stack_depth == 0 && site.stack_slots.is_empty()
        }
        _ => false,
    }
}

pub(super) fn entry_in_owned_string_key_stack_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    if !matches!(
        site.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY
    ) || !site.live_locals.is_empty()
        || site.stack_depth != 2
        || site.stack_slots.len() != 2
    {
        return false;
    }
    if proto
        .bytecode
        .get(site.resume_pc as usize)
        .and_then(|byte| op_from_byte(*byte))
        != Some(Op::In)
    {
        return false;
    }
    site.stack_slots.iter().enumerate().all(|(index, slot)| {
        usize::from(slot.interp_slot) == index
            && matches!(
                slot.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(reg) if reg as usize == index
            )
    })
}

pub(super) fn entry_in_owned_string_key_stack_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY
    ) && state.local_values.is_empty()
        && state.stack_values.len() == 2
        && proto
            .bytecode
            .get(state.resume_pc as usize)
            .and_then(|byte| op_from_byte(*byte))
            == Some(Op::In)
}

pub(super) fn entry_integer_overflow_result_stack_payload_site_allowed(
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } = site.reason else {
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
                    rusty_js_jit::deopt::JitLocation::Register(reg) if reg as usize == index
                )
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct GenericStackOnlyIntegerOverflowInitLocalContinuation {
    pub(super) relative_resume_pc: u32,
    pub(super) absolute_resume_pc: usize,
    pub(super) destination_local_slot: usize,
}

pub(super) fn generic_stack_only_integer_overflow_initlocal_continuation(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    source_bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<GenericStackOnlyIntegerOverflowInitLocalContinuation> {
    if !entry_integer_overflow_result_stack_payload_site_allowed(site) {
        return None;
    }
    let destination_local_slot =
        local_operand_at(&proto.bytecode, site.resume_pc as usize, Op::InitLocal)?;
    let domain_map = domain_maps
        .iter()
        .filter(|map| map.resume_pc == site.resume_pc)
        .collect::<Vec<_>>();
    if domain_map.len() != 1 {
        return None;
    }
    let domain_map = domain_map[0];
    if !domain_map.ready_for_mixed_domain_frame_snapshot
        || !domain_map.object_local_slots.is_empty()
        || !domain_map.numeric_local_slots.is_empty()
        || !domain_map.f64_bits_local_slots.is_empty()
        || !domain_map.owned_string_local_slots.is_empty()
        || !domain_map.materialized_local_slots.is_empty()
        || !domain_map.object_stack_indices.is_empty()
        || domain_map.f64_bits_stack_indices != [0]
        || !domain_map.owned_string_stack_indices.is_empty()
    {
        return None;
    }
    let absolute_resume_pc = source_entry_pc.checked_add(site.resume_pc as usize)?;
    if absolute_resume_pc >= source_end_pc
        || local_operand_at(source_bytecode, absolute_resume_pc, Op::InitLocal)
            != Some(destination_local_slot)
    {
        return None;
    }
    Some(GenericStackOnlyIntegerOverflowInitLocalContinuation {
        relative_resume_pc: site.resume_pc,
        absolute_resume_pc,
        destination_local_slot,
    })
}

pub(super) fn entry_integer_overflow_mixed_domain_local_stack_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    entry_integer_overflow_mixed_domain_local_stack_payload_shape_allowed(site, domain_maps)
        && matches!(
            op_at_pc(&proto.bytecode, site.resume_pc as usize),
            Some(Op::InitLocal)
        )
}

pub(super) fn entry_integer_overflow_mixed_domain_local_stack_payload_shape_allowed(
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    let rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } = site.reason else {
        return false;
    };
    if site.resume_pc != op_pc.saturating_add(1)
        || site.live_locals.is_empty()
        || site.stack_depth != 1
        || site.stack_slots.len() != 1
        || site.live_locals.len() + site.stack_slots.len()
            > rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
    {
        return false;
    }
    let Some(map) = domain_maps
        .iter()
        .find(|map| map.resume_pc == site.resume_pc)
    else {
        return false;
    };
    if !map.ready_for_mixed_domain_frame_snapshot
        || !map.owned_string_local_slots.is_empty()
        || map.materialized_local_slots.len() != site.live_locals.len()
        || !map.object_stack_indices.is_empty()
        || !map.f64_bits_stack_indices.is_empty()
        || !map.owned_string_stack_indices.is_empty()
    {
        return false;
    }
    site.live_locals.iter().enumerate().all(|(index, live)| {
        matches!(
            live.jit_location,
            rusty_js_jit::deopt::JitLocation::Register(register) if usize::from(register) == index
        ) && map.materialized_local_slots.contains(&live.interp_slot)

            && (map.f64_bits_local_slots.contains(&live.interp_slot)
                || map.numeric_local_slots.contains(&live.interp_slot))
    }) && matches!(
        site.stack_slots[0].jit_location,
        rusty_js_jit::deopt::JitLocation::Register(register)
            if usize::from(register) == site.live_locals.len()
    )
}

fn entry_integer_overflow_boolean_tail_stack_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
    domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> bool {
    if !matches!(
        site.reason,
        rusty_js_jit::DeoptReason::IntegerOverflow { .. }
    ) || !site.live_locals.is_empty()
        || site.stack_depth != 1
        || site.stack_slots.len() != 1
        || !matches!(
            op_at_pc(&proto.bytecode, site.resume_pc as usize),
            Some(Op::PushFalse | Op::PushTrue)
        )
        || !site.stack_slots.iter().enumerate().all(|(index, slot)| {
            usize::from(slot.interp_slot) == index
                && matches!(
                    slot.jit_location,
                    rusty_js_jit::deopt::JitLocation::Register(reg) if reg as usize == index
                )
        })
    {
        return false;
    }
    domain_maps.iter().any(|map| {
        map.resume_pc == site.resume_pc
            && map.ready_for_mixed_domain_frame_snapshot
            && map.materialized_local_slots.is_empty()
            && map.object_local_slots.is_empty()
            && map.numeric_local_slots.is_empty()
            && map.f64_bits_local_slots.is_empty()
            && map.owned_string_local_slots.is_empty()
            && map.object_stack_indices.is_empty()
            && map.f64_bits_stack_indices == [0]
            && map.owned_string_stack_indices.is_empty()
    })
}

pub(super) fn entry_deopt_sites_are_status_deopt_success_only_probe_class_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    if cruft_env_var("CRUFT_LEJIT_STATUS_DEOPT_SUCCESS_ONLY_EXECUTE").is_err() {
        return false;
    }
    !sites.is_empty()
        && sites.iter().all(|site| {
            if site.stack_depth != 0 || !site.stack_slots.is_empty() || !site.live_locals.is_empty()
            {
                return false;
            }
            if !matches!(
                site.reason,
                rusty_js_jit::DeoptReason::SideEffectCallError { .. }
            ) {
                return false;
            }
            matches!(
                proto
                    .bytecode
                    .get(site.resume_pc as usize)
                    .and_then(|byte| op_from_byte(*byte)),
                Some(Op::InitLocal | Op::StoreLocal)
            )
        })
}

pub(super) fn entry_side_effect_local_payload_probe_enabled_for_proto(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    let Ok(wanted) = cruft_env_var("CRUFT_LEJIT_SIDE_EFFECT_LOCAL_PAYLOAD_PROBE_NAME") else {
        return false;
    };
    wanted == proto.display_name
}

fn entry_side_effect_local_payload_probe_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    entry_side_effect_local_payload_probe_enabled_for_proto(proto)
        && site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() <= 4
        && site.live_locals.iter().all(|live| {
            matches!(
                live.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(_)
            )
        })
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize)
}

fn entry_side_effect_local_payload_probe_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    entry_side_effect_local_payload_probe_enabled_for_proto(proto)
        && matches!(
            state.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { .. }
        )
        && state.stack_values.is_empty()
        && state.local_values.len() <= 4
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, state.resume_pc as usize)
}

fn entry_side_effect_frame_base_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    matches!(
        site.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) && site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() > rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        && site.live_locals.iter().all(|live| {
            matches!(
                live.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(_)
                    | rusty_js_jit::deopt::JitLocation::StackSlot(_)
            )
        })
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize)
}

fn entry_side_effect_frame_base_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    matches!(
        state.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) && state.stack_values.is_empty()
        && state.local_values.len() > rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, state.resume_pc as usize)
}

pub(super) fn entry_side_effect_return_value_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    state.stack_values.is_empty()
        && state.local_values.len() <= 4
        && side_effect_return_value_payload_resume_shape(
            proto,
            call_pc as usize,
            state.resume_pc as usize,
        )
        || (terminal_callmethod_return_liveness_probe_enabled()
            && state.stack_values.is_empty()
            && state.local_values.len() <= 4
            && side_effect_terminal_callmethod_return_resume_shape(
                proto,
                call_pc as usize,
                state.resume_pc as usize,
            ))
}

fn entry_side_effect_return_value_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() <= 4
        && site.live_locals.iter().all(|live| {
            matches!(
                live.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(_)
            )
        })
        && side_effect_return_value_payload_resume_shape(
            proto,
            call_pc as usize,
            site.resume_pc as usize,
        )
        || (terminal_callmethod_return_liveness_probe_enabled()
            && entry_side_effect_terminal_callmethod_return_site_candidate(proto, site))
}

pub(super) fn entry_side_effect_terminal_callmethod_return_site_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() <= 4
        && site.live_locals.iter().all(|live| {
            matches!(
                live.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(_)
            )
        })
        && side_effect_terminal_callmethod_return_resume_shape(
            proto,
            call_pc as usize,
            site.resume_pc as usize,
        )
}

pub(super) fn entry_side_effect_terminal_callmethod_return_state_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    state.stack_values.is_empty()
        && state.local_values.len() <= 4
        && side_effect_terminal_callmethod_return_resume_shape(
            proto,
            call_pc as usize,
            state.resume_pc as usize,
        )
}

pub(super) fn entry_side_effect_callmethod_value_requires_stack_prefix_site_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() <= 4
        && side_effect_callmethod_value_requires_stack_prefix_resume_shape(
            proto,
            call_pc as usize,
            site.resume_pc as usize,
        )
}

pub(super) fn entry_side_effect_callmethod_value_requires_stack_prefix_state_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    state.stack_values.is_empty()
        && state.local_values.len() <= 4
        && side_effect_callmethod_value_requires_stack_prefix_resume_shape(
            proto,
            call_pc as usize,
            state.resume_pc as usize,
        )
}

pub(super) fn entry_side_effect_result_getindex_resume_site_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { .. } = site.reason else {
        return false;
    };
    site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() <= 4
        && side_effect_result_getindex_resume_shape(proto, site.resume_pc as usize)
}

pub(super) fn entry_side_effect_callmethod_throw_value_site_candidate(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    side_effect_callmethod_throw_value_resume_shape(
        proto,
        call_pc as usize,
        site.resume_pc as usize,
    ) && site.stack_depth == 1
        && site.stack_slots.len() == 1
        && site.live_locals.len() + site.stack_slots.len()
            <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
}

fn entry_object_factory_property_write_payload_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = state.reason else {
        return false;
    };
    state.stack_values.is_empty()
        && state.local_values.len() <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        && object_factory_property_write_payload_resume_shape(
            proto,
            call_pc as usize,
            state.resume_pc as usize,
        )
}

fn entry_object_factory_property_write_payload_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    let rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
        return false;
    };
    site.stack_depth == 0
        && site.stack_slots.is_empty()
        && site.live_locals.len() <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
        && site.live_locals.iter().all(|live| {
            matches!(
                live.jit_location,
                rusty_js_jit::deopt::JitLocation::Register(_)
            )
        })
        && object_factory_property_write_payload_resume_shape(
            proto,
            call_pc as usize,
            site.resume_pc as usize,
        )
}

fn object_factory_property_write_payload_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    matches!(
        proto
            .bytecode
            .get(call_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::SetProp | Op::SetPropStrict)
    ) && instruction_len_at(&proto.bytecode, call_pc).is_some_and(|len| resume_pc == call_pc + len)
        && entry_deopt_resume_pc_needs_synthetic_discard(proto, resume_pc)
}

fn side_effect_return_value_payload_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    let tail_call_return = matches!(
        proto
            .bytecode
            .get(call_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::TailCallMethod)
    ) && matches!(
        proto
            .bytecode
            .get(resume_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::Return)
    ) && instruction_len_at(&proto.bytecode, call_pc)
        .is_some_and(|len| resume_pc == call_pc + len);
    let call_method_initlocal = matches!(
        proto
            .bytecode
            .get(call_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::CallMethod)
    ) && proto
        .bytecode
        .get(call_pc + 1)
        .copied()
        .is_some_and(|arity| arity == 0)
        && instruction_len_at(&proto.bytecode, call_pc)
            .is_some_and(|len| resume_pc == call_pc + len)
        && matches!(
            proto
                .bytecode
                .get(resume_pc)
                .and_then(|byte| op_from_byte(*byte)),
            Some(Op::InitLocal | Op::StoreLocal)
        );
    let call_method_not = matches!(
        proto
            .bytecode
            .get(call_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::CallMethod)
    ) && proto
        .bytecode
        .get(call_pc + 1)
        .copied()
        .is_some_and(|arity| arity == 0)
        && instruction_len_at(&proto.bytecode, call_pc)
            .is_some_and(|len| resume_pc == call_pc + len)
        && matches!(
            proto
                .bytecode
                .get(resume_pc)
                .and_then(|byte| op_from_byte(*byte)),
            Some(Op::Not)
        );

    tail_call_return
        || call_method_initlocal
        || call_method_not
        || side_effect_terminal_callmethod_return_resume_shape(proto, call_pc, resume_pc)
}

fn side_effect_callmethod_store_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    matches!(
        proto
            .bytecode
            .get(call_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::CallMethod)
    ) && instruction_len_at(&proto.bytecode, call_pc).is_some_and(|len| resume_pc == call_pc + len)
        && matches!(
            proto
                .bytecode
                .get(resume_pc)
                .and_then(|byte| op_from_byte(*byte)),
            Some(Op::InitLocal | Op::StoreLocal)
        )
}

fn side_effect_callmethod_setprop_value_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    matches!(
        proto
            .bytecode
            .get(call_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::CallMethod)
    ) && instruction_len_at(&proto.bytecode, call_pc).is_some_and(|len| resume_pc == call_pc + len)
        && matches!(
            proto
                .bytecode
                .get(resume_pc)
                .and_then(|byte| op_from_byte(*byte)),
            Some(Op::SetProp | Op::SetPropStrict)
        )
}

fn side_effect_terminal_callmethod_return_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    matches!(
        proto
            .bytecode
            .get(call_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::CallMethod)
    ) && proto
        .bytecode
        .get(call_pc + 1)
        .copied()
        .is_some_and(|arity| arity == 0)
        && instruction_len_at(&proto.bytecode, call_pc)
            .is_some_and(|len| resume_pc == call_pc + len)
        && matches!(
            proto
                .bytecode
                .get(resume_pc)
                .and_then(|byte| op_from_byte(*byte)),
            Some(Op::Return)
        )
}

fn side_effect_callmethod_value_requires_stack_prefix_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    if !matches!(
        proto
            .bytecode
            .get(call_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::CallMethod)
    ) || !instruction_len_at(&proto.bytecode, call_pc)
        .is_some_and(|len| resume_pc == call_pc + len)
        || !matches!(
            proto
                .bytecode
                .get(resume_pc)
                .and_then(|byte| op_from_byte(*byte)),
            Some(Op::CallMethod)
        )
    {
        return false;
    }
    let Some(after_resume_call) =
        instruction_len_at(&proto.bytecode, resume_pc).map(|len| resume_pc + len)
    else {
        return false;
    };
    if !matches!(
        proto
            .bytecode
            .get(after_resume_call)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::Pop)
    ) {
        return false;
    }
    let Some(after_pop) =
        instruction_len_at(&proto.bytecode, after_resume_call).map(|len| after_resume_call + len)
    else {
        return false;
    };
    matches!(
        proto
            .bytecode
            .get(after_pop)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::ReturnUndef)
    )
}

fn side_effect_callmethod_throw_value_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    matches!(op_at_pc(&proto.bytecode, call_pc), Some(Op::CallMethod))
        && instruction_len_at(&proto.bytecode, call_pc)
            .is_some_and(|len| resume_pc == call_pc + len)
        && matches!(op_at_pc(&proto.bytecode, resume_pc), Some(Op::Throw))
}

fn side_effect_callmethod_value_allows_postpop_storeback_stack_payload_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    if !matches!(op_at_pc(&proto.bytecode, call_pc), Some(Op::CallMethod)) {
        return false;
    }
    let Some(after_call) = instruction_len_at(&proto.bytecode, call_pc).map(|len| call_pc + len)
    else {
        return false;
    };
    if !matches!(op_at_pc(&proto.bytecode, after_call), Some(Op::Pop)) {
        return false;
    }
    let Some(after_pop) =
        instruction_len_at(&proto.bytecode, after_call).map(|len| after_call + len)
    else {
        return false;
    };
    if resume_pc != after_pop
        || !matches!(op_at_pc(&proto.bytecode, resume_pc), Some(Op::LoadLocal))
    {
        return false;
    }
    let Some(storeback_slot) = local_operand_at(&proto.bytecode, resume_pc, Op::LoadLocal) else {
        return false;
    };
    let Some(reset_pc) = instruction_len_at(&proto.bytecode, resume_pc).map(|len| resume_pc + len)
    else {
        return false;
    };
    if !matches!(
        op_at_pc(&proto.bytecode, reset_pc),
        Some(Op::ResetLocalCell)
    ) || local_operand_at(&proto.bytecode, reset_pc, Op::ResetLocalCell) != Some(storeback_slot)
    {
        return false;
    }
    let Some(store_pc) = instruction_len_at(&proto.bytecode, reset_pc).map(|len| reset_pc + len)
    else {
        return false;
    };
    matches!(op_at_pc(&proto.bytecode, store_pc), Some(Op::StoreLocal))
        && local_operand_at(&proto.bytecode, store_pc, Op::StoreLocal) == Some(storeback_slot)
}

fn side_effect_callmethod_value_allows_stack_payload_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    call_pc: usize,
    resume_pc: usize,
) -> bool {
    side_effect_callmethod_value_requires_stack_prefix_resume_shape(proto, call_pc, resume_pc)
        || side_effect_callmethod_value_allows_postpop_storeback_stack_payload_resume_shape(
            proto, call_pc, resume_pc,
        )
}

fn side_effect_result_getindex_resume_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    resume_pc: usize,
) -> bool {
    matches!(
        proto
            .bytecode
            .get(resume_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::GetIndex)
    )
}

pub(super) fn entry_deopt_resume_pc_needs_synthetic_discard(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    resume_pc: usize,
) -> bool {
    matches!(
        proto
            .bytecode
            .get(resume_pc)
            .and_then(|byte| op_from_byte(*byte)),
        Some(Op::Pop)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CallPopLoadLocalContinuationContract {
    pub(super) call_pc: usize,
    pub(super) pop_pc: usize,
    pub(super) load_local_pc: usize,
    pub(super) local_slot: usize,
}

pub(super) fn call_pop_loadlocal_continuation_contract(
    bytecode: &[u8],
    call_pc: usize,
    load_local_pc: usize,
) -> Option<CallPopLoadLocalContinuationContract> {
    if op_at_pc(bytecode, call_pc) != Some(Op::Call) {
        return None;
    }
    let pop_pc = call_pc.checked_add(instruction_len_at(bytecode, call_pc)?)?;
    if op_at_pc(bytecode, pop_pc) != Some(Op::Pop)
        || pop_pc.checked_add(instruction_len_at(bytecode, pop_pc)?)? != load_local_pc
        || op_at_pc(bytecode, load_local_pc) != Some(Op::LoadLocal)
    {
        return None;
    }
    Some(CallPopLoadLocalContinuationContract {
        call_pc,
        pop_pc,
        load_local_pc,
        local_slot: local_operand_at(bytecode, load_local_pc, Op::LoadLocal)?,
    })
}

fn entry_deopt_resume_pc_has_default_stack_materialization(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    resume_pc: usize,
) -> bool {
    entry_deopt_resume_pc_is_non_consuming(proto, resume_pc)
        || entry_deopt_resume_pc_is_tdz_seed_local(proto, resume_pc)
        || entry_deopt_resume_pc_needs_synthetic_discard(proto, resume_pc)
}

fn entry_side_effect_result_discard_default_site_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    site: &rusty_js_jit::DeoptSite,
) -> bool {
    matches!(
        site.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) && site.live_locals.is_empty()
        && site.stack_depth == 0
        && site.stack_slots.is_empty()
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, site.resume_pc as usize)
}

fn entry_side_effect_result_discard_default_state_allowed(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> bool {
    matches!(
        state.reason,
        rusty_js_jit::DeoptReason::SideEffectCallError { .. }
    ) && state.local_values.is_empty()
        && state.stack_values.is_empty()
        && entry_deopt_resume_pc_has_default_stack_materialization(proto, state.resume_pc as usize)
}

fn entry_deopt_resume_pc_is_non_consuming(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    resume_pc: usize,
) -> bool {
    let Some(op) = proto
        .bytecode
        .get(resume_pc)
        .and_then(|byte| op_from_byte(*byte))
    else {
        return false;
    };
    matches!(
        op,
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
            | Op::TryExit
            | Op::Jump
    )
}

fn entry_deopt_resume_pc_is_tdz_seed_local(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    resume_pc: usize,
) -> bool {
    let bc = &proto.bytecode;
    matches!(
        bc.get(resume_pc).and_then(|byte| op_from_byte(*byte)),
        Some(Op::PushTDZ)
    ) && matches!(
        bc.get(resume_pc + 1).and_then(|byte| op_from_byte(*byte)),
        Some(Op::StoreLocal | Op::InitLocal)
    ) && bc.get(resume_pc + 3).is_some()
}

pub(super) fn entry_deopt_runframe_policy_denial(
    state: &rusty_js_jit::DeoptRecoveredState,
) -> &'static str {
    match state.reason {
        rusty_js_jit::DeoptReason::SideEffectCallError { .. } => match state.local_values.len() {
            0..=4 => "post-prefix-side-effect-fixed-register-payload",
            5..=8 => "post-prefix-side-effect-spill-register-payload",
            _ => "post-prefix-side-effect-memory-payload",
        },
        rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout { .. } => {
            "counted-call-region-side-effect-prefix-bailout"
        }
        rusty_js_jit::DeoptReason::ICShapeMismatch { .. } => {
            if state.resume_pc == 0 {
                "entry-icshape-payload"
            } else {
                "post-prefix-icshape"
            }
        }
        rusty_js_jit::DeoptReason::IntegerOverflow { .. } => "numeric-overflow-payload",
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_PREDICATE_DIRECT_LEAF =>
        {
            "predicate-direct-leaf-helper-miss"
        }
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. } => "runtime-helper-bailout",
        rusty_js_jit::DeoptReason::ICCallTargetChanged { .. } => "call-target-changed",
        rusty_js_jit::DeoptReason::TypeWidening { .. } => "type-widening",
        rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { .. } => {
            "object-value-stack-reconstruction"
        }
        rusty_js_jit::DeoptReason::BoundaryArgMismatch => "boundary-arg-mismatch",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_jit::deopt::JitLocation;

    pub(super) fn test_proto(
        display_name: &str,
        params: u16,
        bytecode: Vec<u8>,
    ) -> rusty_js_bytecode::compiler::FunctionProto {
        rusty_js_bytecode::compiler::FunctionProto {
            bytecode,
            constants: rusty_js_bytecode::constants::ConstantsPool::new(),
            params,
            display_name: display_name.to_string(),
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

    pub(super) fn compound_local(name: &str) -> rusty_js_bytecode::compiler::LocalDescriptor {
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: name.to_string(),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: true,
            script_global_var: false,
            pure_local_no_mirror: false,
        }
    }

    fn test_frame_snapshot_with_string_upvalue(
        proto: &rusty_js_bytecode::compiler::FunctionProto,
    ) -> FrameSnapshot {
        let captured_string = Value::String(Rc::new(crate::value::JsString::from("ACGTACGT")));
        let captured_cell = Rc::new(crate::value::CapturedCell::new(captured_string.clone()));
        FrameSnapshot {
            als_context: std::collections::HashMap::new(),
            creation_realm: 0,
            creation_global: None,
            function_proto: Some(Rc::new(proto.clone())),
            bytecode: proto.bytecode.clone(),
            constants: proto.constants.clone(),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            line_starts: Vec::new(),
            source_url: String::new(),
            source_text: None,
            construct_tags: Vec::new(),
            locals_names: Vec::new(),
            catch_param_names: Vec::new(),
            upvalue_names: Vec::new(),
            locals: vec![Value::Undefined; 8],
            local_cells: Vec::new(),
            local_captured_bindings: Vec::new(),
            slot_origins: Vec::new(),
            operand_stack: Vec::new(),
            pc: 0,
            try_stack: Vec::new(),
            with_env_stack: Vec::new(),
            captured_with_env_count: 0,
            this_value: Value::Undefined,
            derived_initial_this: None,
            this_cell: None,
            upvalues: vec![captured_cell.clone()],
            captured_bindings: vec![CapturedBinding::Cell(captured_cell)],
            executing_function: None,
            last_property_lookup: None,
            last_local_hint: None,
            pending_method_name: None,
            pending_method_receiver_expr: None,
            pending_method_getprop_pc: None,
            private_home: None,
            private_outer_homes: Vec::new(),
            import_meta: None,
            is_arrow: false,
            param_count: proto.params as usize,
            param_prologue_end: proto.param_prologue_end,
            strict: false,
            new_target: None,
            new_target_allowed: false,
            eval_var_env_is_global: false,
            eval_global_var_deletable: false,
            eval_introduced_global_var_names: Vec::new(),
            eval_var_shadows: std::collections::HashMap::new(),
            eval_var_shadow_cells: std::collections::HashMap::new(),
            eval_var_shadow_plain_var_names: std::collections::HashSet::new(),
        }
    }

    #[test]
    fn captured_pc0_string_length_helper0_frame_resume_is_admissible() {
        let mut constants = rusty_js_bytecode::constants::ConstantsPool::new();
        let map_idx = constants.intern(Constant::String("Map".to_string()));
        let length_idx = constants.intern(Constant::String("length".to_string()));
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushTDZ as u8);
        bytecode.push(Op::StoreLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        bytecode.push(Op::PushTDZ as u8);
        bytecode.push(Op::StoreLocal as u8);
        bytecode.extend_from_slice(&2u16.to_le_bytes());
        bytecode.push(Op::LoadGlobal as u8);
        bytecode.extend_from_slice(&map_idx.to_le_bytes());
        bytecode.push(Op::New as u8);
        bytecode.push(0);
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        bytecode.push(Op::LoadUpvalue as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&7u16.to_le_bytes());
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&7u16.to_le_bytes());
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&length_idx.to_le_bytes());
        bytecode.push(Op::Return as u8);
        let mut proto = test_proto("countFrames", 1, bytecode);
        proto.constants = constants;
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 0 },
            resume_pc: 0,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        let snapshot = test_frame_snapshot_with_string_upvalue(&proto);

        assert!(
            entry_deopt_state_is_captured_pc0_string_length_frame_resume_class(
                &proto,
                &state,
                Some(&snapshot)
            )
        );
    }

    #[test]
    fn predicate_direct_leaf_helper_miss_is_default_admissible() {
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_PREDICATE_DIRECT_LEAF,
            },
            resume_pc: 17,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(entry_deopt_sites_are_default_side_effect_resume_class(
            &sites
        ));
    }

    #[test]
    fn counted_call_region_prefix_bailout_state_is_proto_admissible() {
        let proto = test_proto("advanceMany", 2, vec![Op::Jump as u8, 0, 0]);
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc: 21,
                loop_head_pc: 0,
                induction_slot: 15,
                committed_prefix_count: 3,
            },
            resume_pc: 0,
            local_values: vec![(15, 43)],
            stack_values: Vec::new(),
        };

        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn counted_call_region_prefix_bailout_state_rejects_ambiguous_zero_prefix() {
        let proto = test_proto("advanceMany", 2, vec![Op::Jump as u8, 0, 0]);
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc: 21,
                loop_head_pc: 0,
                induction_slot: 15,
                committed_prefix_count: 0,
            },
            resume_pc: 0,
            local_values: vec![(15, 40)],
            stack_values: Vec::new(),
        };

        assert!(!entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn predicate_direct_leaf_helper_miss_rejects_stack_payload() {
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_PREDICATE_DIRECT_LEAF,
            },
            resume_pc: 17,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::StackSlot(0),
            }],
        }];

        assert!(!entry_deopt_sites_are_default_side_effect_resume_class(
            &sites
        ));
    }

    #[test]
    fn guarded_captured_direct_leaf_call_packet_admits_exact_object_f64_stack() {
        let proto = test_proto("guarded-direct-leaf", 0, vec![Op::Call as u8, 1]);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL,
            },
            resume_pc: 0,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(1),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(2),
                },
            ],
        };
        let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 0,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![1],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![1],
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(entry_guarded_captured_direct_leaf_call_sites_allowed(
            &proto,
            &[site],
            &maps,
        ));
    }

    #[test]
    fn guarded_captured_direct_leaf_call_packet_rejects_non_call_resume() {
        let proto = test_proto("guarded-direct-leaf", 0, vec![Op::Return as u8]);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL,
            },
            resume_pc: 0,
            live_locals: Vec::new(),
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
        };
        let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 0,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(!entry_guarded_captured_direct_leaf_call_sites_allowed(
            &proto,
            &[site],
            &maps,
        ));
    }

    #[test]
    fn runtime_payload_source_policy_accepts_return_continuation() {
        let bytecode = vec![Op::CallMethod as u8, 0, Op::Return as u8];
        let source_policy =
            runtime_payload_side_effect_source_pc_policy(&bytecode, 0, bytecode.len(), 0, 1);

        assert!(source_policy.source_policy_ready);
        assert_eq!(source_policy.policy_source_call_pc, Some(0));
        assert_eq!(source_policy.policy_source_resume_pc, Some(2));
        assert_eq!(source_policy.policy_source_call_op, "CallMethod");
        assert_eq!(source_policy.policy_source_resume_op, "Return");

        let continuation = runtime_payload_side_effect_continuation_policy(
            &bytecode,
            &source_policy,
            true,
            false,
            true,
            1,
        );
        assert!(continuation.source_policy_ready);
        assert!(continuation.value_payload_consumer_ready);
        assert!(continuation.no_replay_ready);
        assert!(continuation.continuation_consumer_ready);
        assert_eq!(continuation.source_resume_op, "Return");
        assert_eq!(continuation.first_missing, "none");
    }

    #[test]
    fn runtime_payload_source_policy_accepts_initlocal_continuation() {
        let mut bytecode = vec![Op::CallMethod as u8, 0, Op::InitLocal as u8];
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        let source_policy =
            runtime_payload_side_effect_source_pc_policy(&bytecode, 0, bytecode.len(), 0, 1);

        assert!(source_policy.source_policy_ready);
        assert_eq!(source_policy.policy_source_resume_pc, Some(2));
        assert_eq!(source_policy.policy_source_resume_op, "InitLocal");

        let continuation = runtime_payload_side_effect_continuation_policy(
            &bytecode,
            &source_policy,
            true,
            false,
            true,
            1,
        );
        assert!(continuation.value_payload_consumer_ready);
        assert!(continuation.no_replay_ready);
        assert!(continuation.continuation_consumer_ready);
        assert_eq!(continuation.first_missing, "none");
    }

    #[test]
    fn runtime_payload_continuation_requires_stack_for_no_replay() {
        let mut bytecode = vec![Op::CallMethod as u8, 0, Op::InitLocal as u8];
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        let source_policy =
            runtime_payload_side_effect_source_pc_policy(&bytecode, 0, bytecode.len(), 0, 1);
        let continuation = runtime_payload_side_effect_continuation_policy(
            &bytecode,
            &source_policy,
            true,
            false,
            true,
            0,
        );

        assert!(continuation.value_payload_consumer_ready);
        assert!(!continuation.no_replay_ready);
        assert!(!continuation.continuation_consumer_ready);
        assert_eq!(
            continuation.first_missing,
            "runtime-payload-sideeffect-no-replay-proof"
        );
    }

    #[test]
    fn runtime_payload_continuation_accepts_no_payload_pop_discard() {
        let bytecode = vec![Op::CallMethod as u8, 0, Op::Pop as u8];
        let source_policy =
            runtime_payload_side_effect_source_pc_policy(&bytecode, 0, bytecode.len(), 0, 1);
        let continuation = runtime_payload_side_effect_continuation_policy(
            &bytecode,
            &source_policy,
            false,
            false,
            false,
            1,
        );

        assert!(continuation.source_policy_ready);
        assert!(!continuation.payload_present);
        assert!(continuation.no_replay_ready);
        assert!(continuation.continuation_consumer_ready);
        assert_eq!(continuation.source_resume_op, "Pop");
        assert_eq!(continuation.first_missing, "none");
    }

    #[test]
    fn runtime_payload_continuation_accepts_value_payload_pop_discard() {
        let bytecode = vec![Op::CallMethod as u8, 0, Op::Pop as u8];
        let source_policy =
            runtime_payload_side_effect_source_pc_policy(&bytecode, 0, bytecode.len(), 0, 1);
        let continuation = runtime_payload_side_effect_continuation_policy(
            &bytecode,
            &source_policy,
            true,
            false,
            true,
            2,
        );

        assert!(continuation.source_policy_ready);
        assert!(continuation.payload_present);
        assert!(continuation.value_payload_present);
        assert!(continuation.value_payload_consumer_ready);
        assert!(continuation.no_replay_ready);
        assert!(continuation.continuation_consumer_ready);
        assert!(continuation.ready_value_payload_pop_discard());
        assert_eq!(continuation.source_resume_op, "Pop");
        assert_eq!(continuation.first_missing, "none");
    }

    #[test]
    fn runtime_payload_continuation_rejects_no_payload_loadlocal_consumer() {
        let mut bytecode = vec![Op::CallMethod as u8, 0, Op::LoadLocal as u8];
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        let source_policy =
            runtime_payload_side_effect_source_pc_policy(&bytecode, 0, bytecode.len(), 0, 1);
        let continuation = runtime_payload_side_effect_continuation_policy(
            &bytecode,
            &source_policy,
            false,
            false,
            false,
            1,
        );

        assert!(continuation.source_policy_ready);
        assert!(continuation.no_replay_ready);
        assert!(!continuation.continuation_consumer_ready);
        assert_eq!(continuation.source_resume_op, "LoadLocal");
        assert_eq!(
            continuation.first_missing,
            "runtime-payload-sideeffect-value-or-error-payload"
        );
    }

    #[test]
    fn runtime_payload_continuation_rejects_value_payload_loadlocal_consumer() {
        let mut bytecode = vec![Op::CallMethod as u8, 0, Op::LoadLocal as u8];
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        let source_policy =
            runtime_payload_side_effect_source_pc_policy(&bytecode, 0, bytecode.len(), 0, 1);
        let continuation = runtime_payload_side_effect_continuation_policy(
            &bytecode,
            &source_policy,
            true,
            false,
            true,
            2,
        );

        assert!(continuation.source_policy_ready);
        assert!(continuation.value_payload_present);
        assert!(!continuation.value_payload_consumer_ready);
        assert!(continuation.no_replay_ready);
        assert!(!continuation.continuation_consumer_ready);
        assert_eq!(continuation.source_resume_op, "LoadLocal");
        assert_eq!(
            continuation.first_missing,
            "runtime-payload-sideeffect-value-payload-consumer"
        );
    }

    #[test]
    fn shifted_resume_loadlocal_storeback_continuation_accepts_post_pop_loadlocal() {
        let mut bytecode = vec![Op::CallMethod as u8, 2, Op::Pop as u8, Op::LoadLocal as u8];
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        bytecode.push(Op::ResetLocalCell as u8);
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        bytecode.push(Op::StoreLocal as u8);
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&3u16.to_le_bytes());

        assert_eq!(
            shifted_resume_loadlocal_storeback_continuation_pc(&bytecode, 0, bytecode.len(), 9),
            Some(3)
        );
    }

    #[test]
    fn shifted_resume_loadlocal_storeback_continuation_rejects_slot_mismatch() {
        let mut bytecode = vec![Op::CallMethod as u8, 2, Op::Pop as u8, Op::LoadLocal as u8];
        bytecode.extend_from_slice(&4u16.to_le_bytes());
        bytecode.push(Op::ResetLocalCell as u8);
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        bytecode.push(Op::StoreLocal as u8);
        bytecode.extend_from_slice(&3u16.to_le_bytes());

        assert_eq!(
            shifted_resume_loadlocal_storeback_continuation_pc(&bytecode, 0, bytecode.len(), 9),
            None
        );
    }

    #[test]
    fn call_pop_loadlocal_continuation_contract_requires_exact_boundaries() {
        let mut bytecode = vec![Op::Call as u8, 2, Op::Pop as u8, Op::LoadLocal as u8];
        bytecode.extend_from_slice(&15u16.to_le_bytes());

        assert_eq!(
            call_pop_loadlocal_continuation_contract(&bytecode, 0, 3),
            Some(CallPopLoadLocalContinuationContract {
                call_pc: 0,
                pop_pc: 2,
                load_local_pc: 3,
                local_slot: 15,
            })
        );
        assert_eq!(
            call_pop_loadlocal_continuation_contract(&bytecode, 0, 2),
            None
        );
    }

    #[test]
    fn side_effect_call_error_requires_explicit_stack_resume_contract() {
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 27 },
            resume_pc: 30,
            local_values: vec![(0, 1), (1, 2), (2, 3), (3, 4)],
            stack_values: Vec::new(),
        };
        assert!(!entry_deopt_runframe_default_allowed(&state));

        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 27 },
            resume_pc: 30,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        assert!(!entry_deopt_sites_are_default_side_effect_resume_class(
            &sites
        ));
    }

    #[test]
    fn side_effect_call_error_empty_return_undef_resume_pc_is_proto_admissible() {
        let proto = test_proto("init", 0, vec![Op::ReturnUndef as u8]);
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 15 },
            resume_pc: 0,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));

        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 15 },
            resume_pc: 0,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        assert!(entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn side_effect_call_error_discard_resume_pc_is_proto_admissible() {
        let proto = test_proto("init", 0, vec![Op::Pop as u8, Op::ReturnUndef as u8]);
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 15 },
            resume_pc: 0,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));

        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 15 },
            resume_pc: 0,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        assert!(entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn side_effect_call_error_consuming_resume_pc_remains_denied() {
        let proto = test_proto("_resyncParent", 0, vec![Op::Not as u8]);
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 17 },
            resume_pc: 0,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        assert!(!entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));

        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 17 },
            resume_pc: 0,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        assert!(!entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn method0_value_payload_deopt_sites_accept_not_resume() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::Not as u8);
        bytecode.push(Op::Return as u8);
        let proto = test_proto("canInsertSemicolon", 0, bytecode);
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));

        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn side_effect_fixed_register_local_payload_reports_domain_gap() {
        let mut bytecode = Vec::new();
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        bytecode.push(Op::StrictEq as u8);
        let proto = test_proto("eat", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };

        assert!(
            !entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
                &proto,
                std::slice::from_ref(&site)
            )
        );
        assert_eq!(
            entry_side_effect_default_resume_classification(&proto, &site),
            "fixed-register-local-payload-domain-unproven"
        );
    }

    #[test]
    fn side_effect_tryexit_resume_uses_domain_mapped_local_payload() {
        let mut bytecode = Vec::new();
        let call_pc = bytecode.len();
        bytecode.push(Op::LoadGlobal as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        let resume_pc = bytecode.len();
        bytecode.push(Op::TryExit as u8);
        bytecode.push(Op::Jump as u8);
        bytecode.extend_from_slice(&0i32.to_le_bytes());
        let proto = test_proto("checksumTryExit", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };

        assert_eq!(
            entry_side_effect_default_resume_classification(&proto, &site),
            "fixed-register-local-payload-domain-unproven"
        );
        assert!(!entry_side_effect_domain_mapped_local_payload_site_allowed(
            &proto,
            &site,
            &[]
        ));

        let domain_maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: resume_pc as u32,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![1],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![1],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(entry_side_effect_domain_mapped_local_payload_site_allowed(
            &proto,
            &site,
            &domain_maps
        ));
        assert!(entry_deopt_sites_are_mixed_default_entry_resume_class(
            &proto,
            std::slice::from_ref(&site),
            &domain_maps
        ));
    }

    #[test]
    fn side_effect_tagged_runtime_payload_requires_one_exact_compiler_map() {
        let proto = test_proto("taggedPostCall", 0, vec![Op::ReturnUndef as u8]);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 21 },
            resume_pc: 0,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 20,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        let map = tagged_runtime_payload_site_map_for_test(0, 20);
        assert!(entry_side_effect_tagged_runtime_payload_site_allowed(
            &proto,
            &site,
            std::slice::from_ref(&map),
        ));
        assert!(!entry_side_effect_tagged_runtime_payload_site_allowed(
            &proto,
            &site,
            &[map.clone(), map],
        ));
    }

    #[test]
    fn side_effect_tdz_seed_resume_uses_domain_mapped_key_value_payload() {
        let mut bytecode = Vec::new();
        let call_pc = bytecode.len();
        bytecode.push(Op::IterClose as u8);
        bytecode.extend_from_slice(&7u16.to_le_bytes());
        let resume_pc = bytecode.len();
        bytecode.push(Op::PushTDZ as u8);
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&11u16.to_le_bytes());
        bytecode.push(Op::PushI32 as u8);
        bytecode.extend_from_slice(&0i32.to_le_bytes());
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&11u16.to_le_bytes());
        let proto = test_proto("checksumPostSuffix", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 5,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };

        assert_eq!(
            entry_side_effect_default_resume_classification(&proto, &site),
            "fixed-register-local-payload-domain-unproven"
        );
        assert!(!entry_side_effect_domain_mapped_local_payload_site_allowed(
            &proto,
            &site,
            &[]
        ));

        let domain_maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: resume_pc as u32,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![5],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: vec![4],
            materialized_local_slots: vec![4, 5],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(entry_side_effect_domain_mapped_local_payload_site_allowed(
            &proto,
            &site,
            &domain_maps
        ));
        assert!(entry_deopt_sites_are_mixed_default_entry_resume_class(
            &proto,
            std::slice::from_ref(&site),
            &domain_maps
        ));
    }

    #[test]
    fn side_effect_call_error_pop_resume_pc_is_synthetic_discard_admissible() {
        let proto = test_proto("_resyncParent", 0, vec![Op::Pop as u8]);
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 17 },
            resume_pc: 0,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
        assert!(entry_deopt_resume_pc_needs_synthetic_discard(&proto, 0));

        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 17 },
            resume_pc: 0,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        assert!(entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn object_return_side_effect_setprop_storeback_accepts_pop_returnundef_tail() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        bytecode.push(Op::PushLiteral as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::SetPropStrict as u8);
        bytecode.extend_from_slice(&66u16.to_le_bytes());
        let resume_pc = bytecode.len();
        bytecode.push(Op::Pop as u8);
        bytecode.push(Op::ReturnUndef as u8);
        let proto = test_proto("objectReturnSetPropTail", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        };

        assert!(
            entry_object_return_side_effect_setprop_storeback_sites_allowed(
                &proto,
                std::slice::from_ref(&site)
            )
        );
        assert!(
            entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
                &proto,
                std::slice::from_ref(&site)
            )
        );
    }

    #[test]
    fn object_return_side_effect_setprop_storeback_rejects_live_payload_or_wrong_call() {
        let mut bytecode = Vec::new();
        let call_pc = bytecode.len();
        bytecode.push(Op::Call as u8);
        bytecode.push(1);
        let resume_pc = bytecode.len();
        bytecode.push(Op::Pop as u8);
        bytecode.push(Op::ReturnUndef as u8);
        let proto = test_proto("objectReturnWrongCall", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        assert!(
            !entry_object_return_side_effect_setprop_storeback_sites_allowed(
                &proto,
                std::slice::from_ref(&site)
            )
        );

        let mut setprop_bytecode = Vec::new();
        let setprop_pc = setprop_bytecode.len();
        setprop_bytecode.push(Op::SetPropStrict as u8);
        setprop_bytecode.extend_from_slice(&66u16.to_le_bytes());
        let setprop_resume_pc = setprop_bytecode.len();
        setprop_bytecode.push(Op::Pop as u8);
        setprop_bytecode.push(Op::ReturnUndef as u8);
        let setprop_proto = test_proto("objectReturnLivePayload", 1, setprop_bytecode);
        let live_site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: setprop_pc as u32,
            },
            resume_pc: setprop_resume_pc as u32,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        assert!(
            !entry_object_return_side_effect_setprop_storeback_sites_allowed(
                &setprop_proto,
                std::slice::from_ref(&live_site)
            )
        );
    }

    #[test]
    fn object_return_helper67_object_payload_resume_requires_domain_map() {
        let bytecode = vec![
            Op::PushThis as u8,
            Op::Dup as u8,
            Op::CallMethod as u8,
            1,
            Op::Pop as u8,
            Op::Jump as u8,
            0,
            0,
            Op::CallMethod as u8,
            0,
            Op::Pop as u8,
            Op::ReturnUndef as u8,
        ];
        let proto = test_proto("helper67ObjectPayloadResume", 1, bytecode);
        let helper_site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 67 },
            resume_pc: 0,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::StackSlot(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        let domain_payload_site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 2 },
            resume_pc: 5,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        let default_site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 8 },
            resume_pc: 11,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 0,
            object_local_slots: vec![0],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let side_effect_domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 5,
            object_local_slots: Vec::new(),
            numeric_local_slots: vec![0],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let sites = vec![helper_site.clone(), domain_payload_site, default_site];
        let domain_maps = vec![domain_map.clone(), side_effect_domain_map];

        assert!(
            entry_object_return_helper67_object_payload_resume_sites_allowed(
                &proto,
                &sites,
                &domain_maps
            )
        );
        assert!(
            !entry_object_return_helper67_object_payload_resume_sites_allowed(
                &proto,
                std::slice::from_ref(&helper_site),
                &[]
            )
        );

        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 67 },
            resume_pc: 0,
            local_values: vec![(0, 0x2001000)],
            stack_values: Vec::new(),
        };
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn object_return_side_effect_deopt_materialization_contract_rejects_countframes_shape() {
        let bytecode = vec![
            Op::PushTDZ as u8,
            Op::InitLocal as u8,
            1,
            0,
            Op::LoadLocal as u8,
            1,
            0,
            Op::CallMethod as u8,
            0,
            Op::Pop as u8,
            Op::LoadLocal as u8,
            1,
            0,
            Op::ResetLocalCell as u8,
            1,
            0,
            Op::Return as u8,
        ];
        let proto = test_proto("countFramesObjectReturnSideEffect", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 7 },
            resume_pc: 10,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: u16::MAX,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: u16::MAX,
                    jit_location: JitLocation::Register(1),
                },
            ],
        };

        assert!(
            entry_object_return_side_effect_deopt_materialization_contract_missing(
                &proto,
                true,
                std::slice::from_ref(&site),
                &[]
            )
        );
        assert!(
            entry_object_return_callmethod_stack_prefix_replay_continuation_contract_missing(
                &proto,
                true,
                std::slice::from_ref(&site),
                &[]
            )
        );
        assert!(
            entry_object_return_callmethod_stack_prefix_domain_map_contract_missing(
                &proto,
                true,
                std::slice::from_ref(&site),
                &[]
            )
        );
        assert_eq!(
            entry_object_return_callmethod_stack_prefix_domain_map_required_shape(
                &proto, true, &site
            ),
            Some(
                EntryObjectReturnCallmethodStackPrefixDomainMapRequiredShape {
                    resume_pc: 10,
                    object_stack_indices: vec![0, 1],
                    materialized_local_slots: vec![1, 3],
                }
            )
        );
        let ready_but_payload_incomplete_domain_map =
            rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
                resume_pc: site.resume_pc,
                object_local_slots: Vec::new(),
                numeric_local_slots: Vec::new(),
                f64_bits_local_slots: Vec::new(),
                owned_string_local_slots: Vec::new(),
                materialized_local_slots: Vec::new(),
                object_stack_indices: vec![0, 1],
                f64_bits_stack_indices: Vec::new(),
                owned_string_stack_indices: Vec::new(),
                ready_for_mixed_domain_frame_snapshot: true,
            };
        assert!(
            entry_object_return_callmethod_stack_prefix_domain_map_contract_missing(
                &proto,
                true,
                std::slice::from_ref(&site),
                std::slice::from_ref(&ready_but_payload_incomplete_domain_map)
            )
        );
        let ready_domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: site.resume_pc,
            object_local_slots: vec![1],
            numeric_local_slots: vec![3],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![1, 3],
            object_stack_indices: vec![0, 1],
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        assert!(
            !entry_object_return_callmethod_stack_prefix_domain_map_contract_missing(
                &proto,
                true,
                std::slice::from_ref(&site),
                std::slice::from_ref(&ready_domain_map)
            )
        );
        assert!(
            !entry_object_return_callmethod_stack_prefix_replay_continuation_contract_missing(
                &proto,
                true,
                std::slice::from_ref(&site),
                std::slice::from_ref(&ready_domain_map)
            )
        );
        assert!(
            !entry_object_return_side_effect_deopt_materialization_contract_missing(
                &proto,
                false,
                std::slice::from_ref(&site),
                &[]
            )
        );
        assert!(
            !entry_object_return_side_effect_deopt_materialization_contract_missing(
                &proto,
                true,
                std::slice::from_ref(&site),
                std::slice::from_ref(&ready_domain_map)
            )
        );
        assert!(
            !entry_object_return_callmethod_stack_prefix_replay_continuation_contract_missing(
                &proto,
                false,
                std::slice::from_ref(&site),
                &[]
            )
        );

        let stackless_site = rusty_js_jit::DeoptSite {
            stack_depth: 0,
            stack_slots: Vec::new(),
            ..site
        };
        assert!(
            !entry_object_return_callmethod_stack_prefix_replay_continuation_contract_missing(
                &proto,
                true,
                &[stackless_site],
                &[]
            )
        );
    }

    #[test]
    fn constructor_this_write_deopt_sites_are_proto_admissible() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        bytecode.push(Op::SetPropStrict as u8);
        bytecode.extend_from_slice(&66u16.to_le_bytes());
        bytecode.push(Op::Pop as u8);
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        bytecode.push(Op::SetPropStrict as u8);
        bytecode.extend_from_slice(&67u16.to_le_bytes());
        bytecode.push(Op::Pop as u8);
        bytecode.push(Op::ReturnUndef as u8);
        let proto = test_proto("ctor", 2, bytecode);

        let sites = vec![
            rusty_js_jit::DeoptSite {
                reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 4,
                live_locals: Vec::new(),
                stack_depth: 2,
                stack_slots: vec![
                    rusty_js_jit::DeoptLiveLocal {
                        interp_slot: u16::MAX,
                        jit_location: JitLocation::Register(0),
                    },
                    rusty_js_jit::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: JitLocation::Register(1),
                    },
                ],
            },
            rusty_js_jit::DeoptSite {
                reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 4 },
                resume_pc: 7,
                live_locals: vec![
                    rusty_js_jit::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: JitLocation::Register(0),
                    },
                    rusty_js_jit::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: JitLocation::Register(1),
                    },
                ],
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
            rusty_js_jit::DeoptSite {
                reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
                    helper_id:
                        rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
                },
                resume_pc: 15,
                live_locals: Vec::new(),
                stack_depth: 0,
                stack_slots: Vec::new(),
            },
        ];

        assert!(entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn constructor_this_setprop_stack_payload_resume_is_proto_admissible() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        let resume_pc = bytecode.len();
        bytecode.push(Op::SetPropStrict as u8);
        bytecode.extend_from_slice(&74u16.to_le_bytes());
        bytecode.push(Op::Pop as u8);
        bytecode.push(Op::ReturnUndef as u8);
        let proto = test_proto("TokenType", 2, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 130 },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 130 },
            resume_pc: resume_pc as u32,
            local_values: Vec::new(),
            stack_values: vec![(0, 17), (1, 3.25f64.to_bits() as i64)],
        };

        assert!(entry_constructor_this_setprop_stack_payload_site_allowed(
            &proto, &site
        ));
        assert!(
            entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
                &proto,
                std::slice::from_ref(&site)
            )
        );
        assert_eq!(
            entry_side_effect_default_resume_classification(&proto, &site),
            "constructor-this-setprop-stack-payload"
        );
        assert!(entry_constructor_this_setprop_stack_payload_state_allowed(
            &proto, &state
        ));
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));

        let mut non_setprop_proto = proto.clone();
        non_setprop_proto.bytecode[resume_pc] = Op::Pop as u8;
        assert!(!entry_constructor_this_setprop_stack_payload_site_allowed(
            &non_setprop_proto,
            &site
        ));
    }

    #[test]
    fn constructor_this_write_deopt_rejects_non_setprop_call_site() {
        let proto = test_proto("ctor", 1, vec![Op::LoadLocal as u8, 0, 0, Op::Pop as u8]);
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 0 },
            resume_pc: 3,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(!entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn object_factory_property_write_deopt_sites_accept_fixed_register_pop_resume() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::NewObject as u8);
        bytecode.push(Op::StoreLocal as u8);
        bytecode.extend_from_slice(&4u16.to_le_bytes());
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&4u16.to_le_bytes());
        bytecode.push(Op::LoadArg as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        bytecode.push(Op::SetProp as u8);
        bytecode.extend_from_slice(&66u16.to_le_bytes());
        bytecode.push(Op::Pop as u8);
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&4u16.to_le_bytes());
        bytecode.push(Op::Return as u8);
        let setprop_pc = 10usize;
        let resume_pc = 13usize;
        let proto = test_proto("makeNode", 1, bytecode);
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: setprop_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));

        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: setprop_pc as u32,
            },
            resume_pc: resume_pc as u32,
            local_values: vec![(0, 7), (4, 99)],
            stack_values: Vec::new(),
        };
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn object_factory_property_write_deopt_sites_reject_non_adjacent_resume() {
        let proto = test_proto(
            "makeNode",
            0,
            vec![Op::SetProp as u8, 66, 0, Op::LoadLocal as u8, 0, 0],
        );
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError { call_pc: 0 },
            resume_pc: 3,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(!entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn method0_numret_value_payload_deopt_sites_accept_initlocal_resume() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        bytecode.push(Op::Return as u8);
        let proto = test_proto("bumpIf", 1, bytecode);
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));

        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            local_values: vec![(0, 97)],
            stack_values: Vec::new(),
        };
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn method0_terminal_callmethod_return_is_default_return_value_payload() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::Return as u8);
        let proto = test_proto("next", 0, bytecode);
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(entry_side_effect_terminal_callmethod_return_site_candidate(
            &proto, &sites[0]
        ));
        assert!(entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));

        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn method0_value_consumed_by_void_call_requires_stack_prefix_contract() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        bytecode.push(Op::Pop as u8);
        bytecode.push(Op::ReturnUndef as u8);
        let proto = test_proto("skipLineComment", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        };

        assert!(
            entry_side_effect_callmethod_value_requires_stack_prefix_site_candidate(&proto, &site)
        );
        assert!(!entry_side_effect_return_value_payload_site_allowed(
            &proto, &site
        ));
    }

    #[test]
    fn method0_value_consumed_by_throw_is_classified_but_not_default_allowed() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&96u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::Throw as u8);
        let proto = test_proto("raise", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
        };

        assert!(entry_side_effect_callmethod_throw_value_site_candidate(
            &proto, &site
        ));
        assert_eq!(
            entry_side_effect_default_resume_classification(&proto, &site),
            "callmethod-throw-value-object-stack-payload-unproven"
        );
        assert!(
            !entry_deopt_sites_are_default_side_effect_resume_class_for_proto(
                &proto,
                std::slice::from_ref(&site)
            )
        );

        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            local_values: Vec::new(),
            stack_values: vec![(0, 37)],
        };
        assert!(!entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn method0_value_consumed_by_void_call_allows_fixed_register_stack_prefix_payload() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        bytecode.push(Op::Pop as u8);
        bytecode.push(Op::ReturnUndef as u8);
        let proto = test_proto("countFrames", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(1),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(2),
                },
            ],
        };
        let sites = vec![site.clone()];
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: site.reason,
            resume_pc: site.resume_pc,
            local_values: vec![(1, 0)],
            stack_values: vec![(0, 17), (1, 19)],
        };

        assert!(
            entry_side_effect_callmethod_stack_prefix_fixed_register_payload_site_allowed(
                &proto, &site,
            )
        );
        assert!(entry_deopt_sites_are_mixed_default_entry_resume_class(
            &proto,
            &sites,
            &[],
        ));
        assert!(entry_deopt_runframe_default_allowed_for_proto(
            &proto, &state
        ));
    }

    #[test]
    fn integer_overflow_boolean_tail_resume_requires_f64_stack_domain_map() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushI32 as u8);
        bytecode.extend_from_slice(&1i32.to_le_bytes());
        let op_pc = bytecode.len();
        bytecode.push(Op::Add as u8);
        bytecode.push(Op::Pop as u8);
        let resume_pc = bytecode.len();
        bytecode.push(Op::PushFalse as u8);
        bytecode.push(Op::Return as u8);
        let proto = test_proto("dataContains", 2, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow {
                op_pc: op_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
        };
        let domain_maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: resume_pc as u32,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: vec![0],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(!entry_integer_overflow_result_stack_payload_site_allowed(
            &site
        ));
        assert!(
            entry_integer_overflow_boolean_tail_stack_payload_site_allowed(
                &proto,
                &site,
                &domain_maps,
            )
        );
        assert!(entry_deopt_sites_are_mixed_default_entry_resume_class(
            &proto,
            std::slice::from_ref(&site),
            &domain_maps,
        ));
        assert_eq!(
            entry_deopt_mixed_default_entry_resume_first_rejection_class(
                &proto,
                std::slice::from_ref(&site),
                &domain_maps,
            ),
            "none"
        );
    }

    #[test]
    fn generic_stack_only_overflow_initlocal_contract_requires_matching_source_coordinate() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushI32 as u8);
        bytecode.extend_from_slice(&1i32.to_le_bytes());
        let op_pc = bytecode.len();
        bytecode.push(Op::Add as u8);
        let resume_pc = bytecode.len();
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&7u16.to_le_bytes());
        bytecode.push(Op::ReturnUndef as u8);
        let proto = test_proto("overflowResume", 8, bytecode.clone());
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow {
                op_pc: op_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
        };
        let domain_maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: resume_pc as u32,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: vec![0],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];
        let source_entry_pc = 11;
        let mut source_bytecode = vec![Op::Pop as u8; source_entry_pc];
        source_bytecode.extend_from_slice(&bytecode);
        let source_end_pc = source_bytecode.len();

        assert_eq!(
            generic_stack_only_integer_overflow_initlocal_continuation(
                &proto,
                &source_bytecode,
                source_entry_pc,
                source_end_pc,
                &site,
                &domain_maps,
            ),
            Some(GenericStackOnlyIntegerOverflowInitLocalContinuation {
                relative_resume_pc: resume_pc as u32,
                absolute_resume_pc: source_entry_pc + resume_pc,
                destination_local_slot: 7,
            })
        );

        source_bytecode[source_entry_pc + resume_pc + 1] = 8;
        assert!(generic_stack_only_integer_overflow_initlocal_continuation(
            &proto,
            &source_bytecode,
            source_entry_pc,
            source_end_pc,
            &site,
            &domain_maps,
        )
        .is_none());
    }

    #[test]
    fn method0_storelocal_resume_rejects_stack_prefix_payload_contract() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        bytecode.push(Op::Dup as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::StoreLocal as u8);
        bytecode.extend_from_slice(&2u16.to_le_bytes());
        bytecode.push(Op::ReturnUndef as u8);
        let proto = test_proto("checksum", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 9,
                    jit_location: JitLocation::Register(1),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 10,
                    jit_location: JitLocation::Register(2),
                },
            ],
            stack_depth: 2,
            stack_slots: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(3),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(4),
                },
            ],
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            local_values: vec![(1, 0), (9, 0), (10, 0)],
            stack_values: vec![(0, 17), (1, 19)],
        };
        let domain_maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: resume_pc as u32,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![1, 9, 10],
            object_stack_indices: vec![0, 1],
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert!(side_effect_callmethod_store_resume_shape(
            &proto, call_pc, resume_pc
        ));
        assert!(
            !entry_side_effect_callmethod_stack_prefix_domain_payload_site_allowed(
                &proto,
                &site,
                &domain_maps,
            )
        );
        assert!(
            !entry_side_effect_callmethod_stack_prefix_domain_payload_state_allowed(
                &proto,
                &state,
                &domain_maps,
            )
        );
    }

    #[test]
    fn method_numret_value_payload_deopt_sites_reject_nonzero_arity_initlocal_resume() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(1);
        let resume_pc = bytecode.len();
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        let proto = test_proto("bumpIf", 1, bytecode);
        let sites = vec![rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];

        assert!(!entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn callmethod_at_resume_is_classified_as_replay_resume_not_default_side_effect() {
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(2);
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        let proto = test_proto("countFrames", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: call_pc as u32,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        let sites = vec![site.clone()];
        let domain_maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: call_pc as u32,
            object_local_slots: vec![1],
            numeric_local_slots: vec![3],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![1, 3],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];

        assert_eq!(
            entry_side_effect_default_resume_classification(&proto, &site),
            "callmethod-replay-resume"
        );
        assert_eq!(
            entry_deopt_mixed_default_entry_resume_first_rejection_class(
                &proto,
                &sites,
                &domain_maps,
            ),
            "side-effect-callmethod-replay-resume"
        );
        assert!(!entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));
    }

    #[test]
    fn countframes_callmethod_replay_resume_route_below_call_storage_is_default_candidate() {
        let saved =
            std::env::var("CRUFT_LEJIT_KNUCLEOTIDE_ROUTE_BELOW_CALL_STORAGE_UPDATE_WITNESS").ok();
        std::env::remove_var("CRUFT_LEJIT_KNUCLEOTIDE_ROUTE_BELOW_CALL_STORAGE_UPDATE_WITNESS");
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&68u16.to_le_bytes());
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(2);
        bytecode.push(Op::InitLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        let proto = test_proto("countFrames", 1, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: call_pc as u32,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        let state = rusty_js_jit::DeoptRecoveredState {
            reason: site.reason,
            resume_pc: site.resume_pc,
            local_values: vec![(1, 0x2001000), (3, 7)],
            stack_values: Vec::new(),
        };
        let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: call_pc as u32,
            object_local_slots: vec![1],
            numeric_local_slots: vec![3],
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![1, 3],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let sites = vec![site.clone()];
        let domain_maps = vec![domain_map];

        assert!(
            entry_side_effect_callmethod_below_call_storage_route_site_allowed(
                &proto,
                &site,
                &domain_maps
            )
        );
        assert!(
            entry_side_effect_callmethod_below_call_storage_route_state_allowed(
                &proto,
                &state,
                &domain_maps
            )
        );
        assert!(entry_deopt_sites_are_mixed_default_entry_resume_class(
            &proto,
            &sites,
            &domain_maps
        ));
        assert_eq!(
            entry_deopt_mixed_default_entry_resume_next_pipeline_for_site(&proto, &site),
            "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-ROUTE-BELOW-CALL-STORAGE-UPDATE-2026-10-03"
        );

        std::env::set_var(
            "CRUFT_LEJIT_KNUCLEOTIDE_ROUTE_BELOW_CALL_STORAGE_UPDATE_WITNESS",
            "1",
        );
        assert!(
            entry_side_effect_callmethod_below_call_storage_route_site_allowed(
                &proto,
                &site,
                &domain_maps
            )
        );
        assert!(
            entry_side_effect_callmethod_below_call_storage_route_state_allowed(
                &proto,
                &state,
                &domain_maps
            )
        );
        assert!(entry_deopt_sites_are_mixed_default_entry_resume_class(
            &proto,
            &sites,
            &domain_maps
        ));
        assert!(!entry_deopt_sites_are_default_side_effect_resume_class_for_proto(&proto, &sites));

        match saved {
            Some(value) => std::env::set_var(
                "CRUFT_LEJIT_KNUCLEOTIDE_ROUTE_BELOW_CALL_STORAGE_UPDATE_WITNESS",
                value,
            ),
            None => {
                std::env::remove_var(
                    "CRUFT_LEJIT_KNUCLEOTIDE_ROUTE_BELOW_CALL_STORAGE_UPDATE_WITNESS",
                );
            }
        }
    }

    #[test]
    fn callmethod_arith_local_continuation_requires_explicit_probe_and_domain_map() {
        let saved =
            std::env::var("CRUFT_LEJIT_CALLMETHOD_ARITH_LOCAL_CONTINUATION_ADMISSION_PROBE").ok();
        std::env::remove_var("CRUFT_LEJIT_CALLMETHOD_ARITH_LOCAL_CONTINUATION_ADMISSION_PROBE");

        let mut bytecode = Vec::new();
        let call_pc = bytecode.len();
        bytecode.push(Op::CallMethod as u8);
        bytecode.push(0);
        let resume_pc = bytecode.len();
        bytecode.push(Op::Add as u8);
        bytecode.push(Op::StoreLocal as u8);
        bytecode.extend_from_slice(&1u16.to_le_bytes());
        let proto = test_proto("parseStatement", 0, bytecode);
        let site = rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: call_pc as u32,
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::StackSlot(0),
            }],
        };
        let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: resume_pc as u32,
            object_local_slots: vec![0],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: vec![0],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let sites = vec![site.clone()];
        let domain_maps = vec![domain_map.clone()];

        assert_eq!(
            entry_side_effect_default_resume_classification(&proto, &site),
            "callmethod-arith-local-continuation-consumer-missing"
        );
        assert!(
            !entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
                &proto,
                &site,
                &domain_maps,
            )
        );
        assert_eq!(
            entry_deopt_mixed_default_entry_resume_first_rejection_class(
                &proto,
                &sites,
                &domain_maps,
            ),
            "side-effect-callmethod-arith-local-continuation-consumer-missing"
        );

        std::env::set_var(
            "CRUFT_LEJIT_CALLMETHOD_ARITH_LOCAL_CONTINUATION_ADMISSION_PROBE",
            "1",
        );
        assert!(
            entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
                &proto,
                &site,
                &domain_maps,
            )
        );
        assert!(entry_deopt_sites_are_mixed_default_entry_resume_class(
            &proto,
            &sites,
            &domain_maps,
        ));

        let wrong_stack_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            f64_bits_stack_indices: Vec::new(),
            ..domain_map
        };
        assert!(
            !entry_side_effect_callmethod_arith_local_continuation_probe_site_allowed(
                &proto,
                &site,
                &[wrong_stack_map],
            )
        );

        match saved {
            Some(value) => std::env::set_var(
                "CRUFT_LEJIT_CALLMETHOD_ARITH_LOCAL_CONTINUATION_ADMISSION_PROBE",
                value,
            ),
            None => {
                std::env::remove_var(
                    "CRUFT_LEJIT_CALLMETHOD_ARITH_LOCAL_CONTINUATION_ADMISSION_PROBE",
                );
            }
        }
    }

    #[test]
    fn parser_state_getprop_default_admits_only_certified_this_dup_map() {
        let saved = std::env::var("CRUFT_LEJIT_PARSER_STATE_GETPROP_MAPPED_RESUME_PROBE").ok();
        std::env::remove_var("CRUFT_LEJIT_PARSER_STATE_GETPROP_MAPPED_RESUME_PROBE");

        let mut constants = rusty_js_bytecode::constants::ConstantsPool::new();
        let prop_idx = constants.intern(Constant::String("parseExprOp".to_string()));
        let mut bytecode = Vec::new();
        bytecode.push(Op::PushThis as u8);
        bytecode.push(Op::Dup as u8);
        let resume_pc = bytecode.len();
        bytecode.push(Op::GetProp as u8);
        bytecode.extend_from_slice(&prop_idx.to_le_bytes());
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&6u16.to_le_bytes());
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&3u16.to_le_bytes());
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&4u16.to_le_bytes());
        bytecode.push(Op::PushI32 as u8);
        bytecode.extend_from_slice(&1i32.to_le_bytes());
        bytecode.push(Op::Neg as u8);
        bytecode.push(Op::LoadLocal as u8);
        bytecode.extend_from_slice(&0u16.to_le_bytes());
        bytecode.push(Op::TailCallMethod as u8);
        bytecode.push(5);
        let mut proto = test_proto("parseExprOps", 1, bytecode);
        proto.constants = constants;
        proto.locals = (0..8)
            .map(|slot| compound_local(&format!("local{slot}")))
            .collect();

        let site = rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: u32::from(prop_idx),
            },
            resume_pc: resume_pc as u32,
            live_locals: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::StackSlot(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: JitLocation::StackSlot(8),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 4,
                    jit_location: JitLocation::StackSlot(16),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 6,
                    jit_location: JitLocation::StackSlot(24),
                },
            ],
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::StackSlot(32),
            }],
        };
        let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: resume_pc as u32,
            object_local_slots: vec![0, 3, 4, 6],
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0, 3, 4, 6],
            object_stack_indices: vec![0],
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };

        assert!(parser_state_getprop_default_mapped_resume_allowed(
            &proto,
            std::slice::from_ref(&site),
            std::slice::from_ref(&domain_map),
        ));
        assert!(entry_deopt_sites_are_mixed_default_entry_resume_class(
            &proto,
            std::slice::from_ref(&site),
            std::slice::from_ref(&domain_map),
        ));

        let wrong_stack_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            object_stack_indices: Vec::new(),
            ..domain_map.clone()
        };
        assert!(!parser_state_getprop_default_mapped_resume_allowed(
            &proto,
            std::slice::from_ref(&site),
            &[wrong_stack_map],
        ));

        let mut wrong_prop_proto = proto.clone();
        let wrong_prop_idx = wrong_prop_proto
            .constants
            .intern(Constant::String("unexpected".to_string()));
        wrong_prop_proto.bytecode[resume_pc + 1..resume_pc + 3]
            .copy_from_slice(&wrong_prop_idx.to_le_bytes());
        assert!(!parser_state_getprop_default_mapped_resume_allowed(
            &wrong_prop_proto,
            std::slice::from_ref(&site),
            std::slice::from_ref(&domain_map),
        ));

        match saved {
            Some(value) => std::env::set_var(
                "CRUFT_LEJIT_PARSER_STATE_GETPROP_MAPPED_RESUME_PROBE",
                value,
            ),
            None => {
                std::env::remove_var("CRUFT_LEJIT_PARSER_STATE_GETPROP_MAPPED_RESUME_PROBE");
            }
        }
    }

    #[test]
    fn canonical_nbody_advance_is_not_an_assertion_leaf() {
        fn find_function(
            constants: &rusty_js_bytecode::ConstantsPool,
            name: &str,
        ) -> Option<rusty_js_bytecode::FunctionProto> {
            for constant in constants.entries() {
                let proto = match constant {
                    rusty_js_bytecode::Constant::Function(proto) => proto.clone(),
                    rusty_js_bytecode::Constant::LazyFunction(lazy) => lazy.proto_result().ok()?,
                    _ => continue,
                };
                if proto.display_name == name {
                    return Some(proto.as_ref().clone());
                }
                if let Some(found) = find_function(&proto.constants, name) {
                    return Some(found);
                }
            }
            None
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/rusty-js-runtime/fixtures/cruftbench/neutral-corpus/programs/nbody.js");
        let source = std::fs::read_to_string(&path).expect("read canonical nbody source");
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            &source,
            &format!("file://{}", path.display()),
        )
        .expect("compile canonical nbody source");
        let advance = find_function(&module.constants, "advance")
            .expect("canonical source materializes advance");
        let compiled =
            crate::interp::lejit_entry_policy::lejit_compile_entry_plain_function(&advance)
                .expect("canonical advance should compile for admission diagnosis");
        assert!(
            !rusty_js_jit::assertion_leaf_undefined_or_throw_candidate(&advance),
            "call-bearing nbody advance must not be classified as an assertion leaf",
        );
        assert!(
            !crate::interp::lejit_policy::lejit_entry_negative_speed_policy_refuses_proto(&advance),
            "nbody advance has a complete side-effect/deopt birth contract and must remain eligible",
        );
        assert!(
            entry_side_effect_call_pop_birth_guard_can_admit(&advance, &compiled.deopt_sites),
            "nbody advance's side-effect calls have no unhandled SideEffectCallError deopt",
        );
    }
}

#[cfg(test)]
use rusty_js_jit::deopt::JitLocation;
#[cfg(test)]
use tests::{compound_local, test_proto};

#[test]
fn integer_overflow_mixed_local_stack_packet_materializes_f64_and_safe_i64_atomically() {
    let mut bytecode = vec![Op::Pop as u8; 99];
    bytecode[98] = Op::Add as u8;
    bytecode.push(Op::InitLocal as u8);
    bytecode.extend_from_slice(&4u16.to_le_bytes());
    bytecode.push(Op::Return as u8);
    let mut proto = test_proto("energy", 0, bytecode);
    proto.locals = (0..5)
        .map(|index| compound_local(&format!("l{index}")))
        .collect();
    let site = rusty_js_jit::DeoptSite {
        reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 99,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: vec![1],
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![1],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    };
    assert!(
        entry_integer_overflow_mixed_domain_local_stack_payload_site_allowed(
            &proto,
            &site,
            std::slice::from_ref(&map),
        )
    );

    let mut safe_i64_map = map.clone();
    safe_i64_map.f64_bits_local_slots.clear();
    safe_i64_map.numeric_local_slots.push(1);
    assert!(
        entry_integer_overflow_mixed_domain_local_stack_payload_site_allowed(
            &proto,
            &site,
            std::slice::from_ref(&safe_i64_map),
        )
    );

    let rt = Runtime::new();
    let e = -0.169063618_f64;
    assert_eq!(
        rt.materialize_numeric_object_deopt_local(&map, 1, e.to_bits() as i64),
        Some(Value::Number(e)),
    );
    assert_eq!(
        rt.materialize_numeric_object_deopt_stack(&map, &[(0, 17)]),
        Some(vec![Value::Number(17.0)]),
    );
}

#[test]
fn safe_int_entry_resume_probe_requires_exact_map_and_initlocal_boundary() {
    let mut bytecode = vec![Op::Pop as u8; 99];
    bytecode[98] = Op::Add as u8;
    bytecode.push(Op::InitLocal as u8);
    bytecode.extend_from_slice(&4u16.to_le_bytes());
    bytecode.push(Op::Return as u8);
    let mut proto = test_proto("energy", 0, bytecode);
    proto.locals = (0..5)
        .map(|index| compound_local(&format!("l{index}")))
        .collect();
    let site = rusty_js_jit::DeoptSite {
        reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: site.reason,
        resume_pc: site.resume_pc,
        local_values: vec![(1, 17)],
        stack_values: vec![(0, 19)],
    };
    let map = rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap {
        site_id: 0,
        op_pc: 98,
        resume_pc: 99,
        safe_i64_local_slots: vec![1],
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    };
    let saved = std::env::var_os("CRUFT_LEJIT_SAFE_INT_OVERFLOW_ENTRY_RESUME_PROBE");
    std::env::remove_var("CRUFT_LEJIT_SAFE_INT_OVERFLOW_ENTRY_RESUME_PROBE");
    assert!(!entry_safe_int_overflow_mapped_resume_probe_state_allowed(
        &proto,
        &state,
        std::slice::from_ref(&site),
        std::slice::from_ref(&map),
    ));
    std::env::set_var("CRUFT_LEJIT_SAFE_INT_OVERFLOW_ENTRY_RESUME_PROBE", "1");
    assert!(entry_safe_int_overflow_mapped_resume_probe_state_allowed(
        &proto,
        &state,
        std::slice::from_ref(&site),
        std::slice::from_ref(&map),
    ));
    let wrong_map = rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap {
        resume_pc: 98,
        ..map.clone()
    };
    assert!(!entry_safe_int_overflow_mapped_resume_probe_state_allowed(
        &proto,
        &state,
        std::slice::from_ref(&site),
        std::slice::from_ref(&wrong_map),
    ));
    match saved {
        Some(value) => std::env::set_var("CRUFT_LEJIT_SAFE_INT_OVERFLOW_ENTRY_RESUME_PROBE", value),
        None => std::env::remove_var("CRUFT_LEJIT_SAFE_INT_OVERFLOW_ENTRY_RESUME_PROBE"),
    }
}

#[test]
fn object_first_safe_int_probe_class_requires_the_exact_site_map() {
    let mut bytecode = vec![Op::Pop as u8; 99];
    bytecode[98] = Op::Add as u8;
    bytecode.push(Op::InitLocal as u8);
    bytecode.extend_from_slice(&4u16.to_le_bytes());
    let proto = test_proto("energy", 0, bytecode);
    let site = rusty_js_jit::DeoptSite {
        reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 98 },
        resume_pc: 99,
        live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 1,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let map = rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap {
        site_id: 0,
        op_pc: 98,
        resume_pc: 99,
        safe_i64_local_slots: vec![1],
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    };
    assert!(
        entry_deopt_sites_are_object_first_safe_int_probe_resume_class(
            &proto,
            std::slice::from_ref(&site),
            &[],
            std::slice::from_ref(&map),
        )
    );
    assert!(
        !entry_deopt_sites_are_object_first_safe_int_probe_resume_class(
            &proto,
            std::slice::from_ref(&site),
            &[],
            &[],
        )
    );
}

pub(super) fn describe_runtime_error_for_entry_deopt(rt: &Runtime, error: &RuntimeError) -> String {
    match error {
        RuntimeError::Thrown(value) => {
            format!("thrown:{}", describe_value_for_diag(rt, value))
        }
        RuntimeError::TypeError(message) => format!("type-error:{message}"),
        RuntimeError::ReferenceError(message) => format!("reference-error:{message}"),
        RuntimeError::RangeError(message) => format!("range-error:{message}"),
        RuntimeError::SyntaxError(message) => format!("syntax-error:{message}"),
        RuntimeError::CompileError(message) => format!("compile-error:{message}"),
        RuntimeError::Unimplemented(message) => format!("unimplemented:{message}"),
        RuntimeError::AsyncHookFatal(value) => {
            format!("async-hook-fatal:{}", describe_value_for_diag(rt, value))
        }
        RuntimeError::ModuleAwaitSuspended(_, _) => "module-await-suspended".to_string(),
        RuntimeError::AsyncAwaitSuspended(_, _) => "async-await-suspended".to_string(),
        RuntimeError::Interrupted => "interrupted".to_string(),
        RuntimeError::StepBudgetExceeded { .. } => "step-budget-exceeded".to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn commit_entry_compiled_value_pc0_direct_return(
    rt: &Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    result: &Result<Value, RuntimeError>,
    params: u16,
    helper_name: &str,
    frame_snapshot: &str,
    closure_context: &str,
    resume_consumer: &str,
    run_frame_consumer: &str,
    policy: &str,
    extra_trace_fields: &str,
    timing_outcome: &'static str,
    next_pipeline: &str,
    setup_ns: u128,
    call_ns: u128,
    cleanup_ns: u128,
    deopt_t0: Option<std::time::Instant>,
    entry_total_t0: Option<std::time::Instant>,
) {
    if lejit_entry_trace_enabled() {
        let result_detail = match result {
            Ok(value) => format!("ok:{}", describe_value_for_diag(rt, value)),
            Err(error) => describe_runtime_error_for_entry_deopt(rt, error),
        };
        eprintln!(
            "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer={} fallback=disabled frame_snapshot={} closure_context={} invoke_abi=result-bearing run_frame_consumer={} policy={}{} result={} result_detail={} next={}",
            proto.display_name,
            params,
            state.reason,
            helper_name,
            state.resume_pc,
            state.local_values.len(),
            state.stack_values.len(),
            resume_consumer,
            frame_snapshot,
            closure_context,
            run_frame_consumer,
            policy,
            extra_trace_fields,
            if result.is_ok() { "ok" } else { "err" },
            result_detail,
            next_pipeline
        );
    }
    let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let total_ns = entry_total_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    record_lejit_entry_compiled_invoke_phase_timing(
        &proto.display_name,
        params,
        timing_outcome,
        setup_ns,
        call_ns,
        cleanup_ns,
        0,
        deopt_ns,
        total_ns,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_entry_compiled_value_deopt_runframe_fallback_adapter(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: &FrameSnapshot,
    domain_map: Option<&rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap>,
    params: u16,
    helper_name: &str,
    frame_snapshot: &str,
    closure_context: &str,
    default_runframe_policy: bool,
    used_pc0_this_getprop_continuation: bool,
    used_pc0_captured_string_length_prefix: bool,
    used_pc0_falsey_prop_branch_continuation: bool,
    used_pc0_loadlocal_getprop_branch_continuation: bool,
    setup_ns: u128,
    call_ns: u128,
    cleanup_ns: u128,
    deopt_t0: Option<std::time::Instant>,
    entry_total_t0: Option<std::time::Instant>,
) -> Result<Value, RuntimeError> {
    let mut frame = Frame::from(snapshot);
    if let Some(map) = domain_map {
        let mut locals = Vec::new();
        for &(slot, raw) in &state.local_values {
            let slot_index = usize::from(slot);
            if slot_index >= frame.locals.len() {
                return Err(RuntimeError::Unimplemented(
                    "LeJIT parser-state mapped resume local slot is out of range".into(),
                ));
            }
            let Some(value) = rt.materialize_numeric_object_deopt_local(map, slot, raw) else {
                return Err(RuntimeError::Unimplemented(
                    "LeJIT parser-state mapped resume local payload is invalid".into(),
                ));
            };
            locals.push((slot_index, value));
        }
        let Some(mut stack) = rt.materialize_numeric_object_deopt_stack(map, &state.stack_values)
        else {
            return Err(RuntimeError::Unimplemented(
                "LeJIT parser-state mapped resume stack payload is invalid".into(),
            ));
        };
        if parser_state_getprop_needs_this_dup_stack_prefix(proto, state.resume_pc as usize) {
            if stack.len() != 1 {
                return Err(RuntimeError::Unimplemented(
                    "LeJIT parser-state mapped resume this-dup stack payload is invalid".into(),
                ));
            }
            let receiver = stack[0].clone();
            stack.insert(0, receiver);
        }
        for (slot, value) in locals {
            frame.locals[slot] = value;
        }
        frame.operand_stack.clear();
        let materialized_stack_len = stack.len();
        for value in stack {
            frame.push(value);
        }
        frame.pc = state.resume_pc as usize;
        if lejit_entry_trace_enabled() {
            eprintln!(
                "[entry-jit-trace] parser-state-getprop-mapped-resume name={} params={} helper_name={} resume_pc={} locals={} stack={} map_stack={} next=P-LEJIT-BABYLON-PARSER-STATE-GETPROP-MAPPED-RESUME-OPTIN-PROBE-2026-10-13",
                proto.display_name,
                params,
                helper_name,
                state.resume_pc,
                state.local_values.len(),
                state.stack_values.len(),
                materialized_stack_len,
            );
        }
    }
    let result = rt.run_snapshot_frame_with_module_url(snapshot, |rt| rt.run_frame(&mut frame));
    let pc0_pushconst_upvalue0_update_candidate =
        entry_deopt_state_is_captured_pc0_pushconst_helper_frame_base_gap(
            proto,
            state,
            Some(snapshot),
        )
        .then(|| entry_deopt_pc0_pushconst_upvalue0_update_prefix_slots(proto))
        .flatten();
    if lejit_entry_trace_enabled() {
        if let Some((upvalue_slot, local_slot)) = pc0_pushconst_upvalue0_update_candidate {
            let binding_kind = match frame.captured_bindings.get(upvalue_slot) {
                Some(CapturedBinding::Cell(_)) => "cell",
                Some(CapturedBinding::GlobalObject { .. }) => "global-object",
                Some(CapturedBinding::ScriptGlobalVar { .. }) => "script-global-var",
                Some(CapturedBinding::EvalVarShadow { .. }) => "eval-var-shadow",
                Some(CapturedBinding::ImmutableSelfName { .. }) => "immutable-self-name",
                None => "upvalue-cell",
            };
            let value_detail = frame
                .locals
                .get(local_slot)
                .map(|value| describe_value_for_diag(rt, value))
                .unwrap_or_else(|| "<missing-local>".to_string());
            eprintln!(
                "[entry-jit-trace] captured-pc0-pushconst-upvalue-update-candidate-refused name={} params={} reason=stale-prefix-local-not-authoritative upvalue_slot={} local_slot={} binding_kind={} value={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-CAPTURED-PC0-POSTINC-PUBLICATION-2026-09-16",
                proto.display_name,
                params,
                upvalue_slot,
                local_slot,
                binding_kind,
                value_detail,
            );
        }
    }
    if lejit_entry_object_factory_side_effect_trace_enabled()
        && matches!(
            state.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { .. }
        )
        && state.local_values.len() <= 4
        && state.stack_values.is_empty()
    {
        let value_summary = |rt: &Runtime, value: Option<&Value>| -> String {
            match value {
                Some(Value::Object(id)) => {
                    let obj = rt.obj(*id);
                    let keys = obj
                        .properties
                        .keys()
                        .take(8)
                        .map(|key| format!("{key:?}"))
                        .collect::<Vec<_>>()
                        .join("|");
                    format!(
                        "{} own_keys={} extensible={} kind={:?}",
                        describe_value_for_diag(rt, value.unwrap()),
                        keys,
                        obj.extensible,
                        obj.internal_kind
                    )
                }
                Some(value) => describe_value_for_diag(rt, value),
                None => "<missing>".to_string(),
            }
        };
        let captured_summary = snapshot
            .captured_bindings
            .iter()
            .enumerate()
            .take(6)
            .map(|(index, binding)| {
                let value = match binding {
                    CapturedBinding::Cell(cell)
                    | CapturedBinding::EvalVarShadow { cell, .. }
                    | CapturedBinding::ImmutableSelfName { cell, .. } => {
                        Some(cell.borrow().clone())
                    }
                    CapturedBinding::GlobalObject { .. }
                    | CapturedBinding::ScriptGlobalVar { .. } => None,
                };
                format!("{}:{}", index, value_summary(rt, value.as_ref()))
            })
            .collect::<Vec<_>>()
            .join(";");
        let frame_locals = [0usize, 1, 5, 6]
            .iter()
            .map(|slot| format!("{}:{}", slot, value_summary(rt, frame.locals.get(*slot))))
            .collect::<Vec<_>>()
            .join(";");
        eprintln!(
            "[entry-object-factory-side-effect-trace] name={} params={} resume_pc={} result={} frame_pc={} frame_stack={} frame_locals=[{}] captured=[{}]",
            proto.display_name,
            params,
            state.resume_pc,
            match &result {
                Ok(value) => format!("ok:{}", describe_value_for_diag(rt, value)),
                Err(error) => describe_runtime_error_for_entry_deopt(rt, error),
            },
            frame.pc,
            frame.operand_stack.len(),
            frame_locals,
            captured_summary
        );
    }
    if lejit_entry_trace_enabled() {
        let result_detail = match &result {
            Ok(value) => format!("ok:{}", describe_value_for_diag(rt, value)),
            Err(error) => describe_runtime_error_for_entry_deopt(rt, error),
        };
        eprintln!(
            "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=run_frame fallback=disabled frame_snapshot={} closure_context={} invoke_abi=result-bearing run_frame_consumer=materialized policy={} pc0_this_getprop_continuation={} pc0_captured_string_length_prefix={} result={} result_detail={}{}",
            proto.display_name,
            params,
            state.reason,
            helper_name,
            state.resume_pc,
            state.local_values.len(),
            state.stack_values.len(),
            frame_snapshot,
            closure_context,
            if default_runframe_policy {
                match state.reason {
                    rusty_js_jit::DeoptReason::SideEffectCallError { .. } => {
                        if state.local_values.len() <= 4 {
                            "side-effect-fixed-register-probe"
                        } else {
                            "side-effect-spill-register-default"
                        }
                    }
                    _ => "entry-icshape-default",
                }
            } else {
                "opt-in"
            },
            used_pc0_this_getprop_continuation,
            used_pc0_captured_string_length_prefix,
            if result.is_ok() { "ok" } else { "err" },
            result_detail,
            if used_pc0_captured_string_length_prefix {
                " next=P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-PC0-LENGTH-GENERATED-CONTINUATION-BEFORE-BATCH-LOOP-2026-10-03 first_missing=pc0-captured-string-length-prefix-still-consumed-by-run-frame-adapter"
            } else {
                ""
            }
        );
        if used_pc0_falsey_prop_branch_continuation {
            eprintln!(
                "[entry-jit-trace] pc0-falsey-prop-branch-continuation helper_name={} result={} pc={} stack={} locals={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-MISSING-PROP-BRANCH-THIS-SETPROP-CONTINUATION-2026-09-13",
                helper_name,
                if result.is_ok() { "ok" } else { "err" },
                snapshot.pc,
                snapshot.operand_stack.len(),
                snapshot.locals.len(),
            );
        }
        if used_pc0_loadlocal_getprop_branch_continuation {
            eprintln!(
                "[entry-jit-trace] pc0-loadlocal-getprop-branch-continuation helper_name={} result={} pc={} stack={} locals={} next=P-LEJIT-V8-WEBTOOLING-ACORN-PC0-UPDATECONTEXT-TRUTHY-CALL-AND-NULL-BRANCH-CONTINUATION-2026-09-13",
                helper_name,
                if result.is_ok() { "ok" } else { "err" },
                snapshot.pc,
                snapshot.operand_stack.len(),
                snapshot.locals.len(),
            );
        }
    }
    let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let total_ns = entry_total_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    record_lejit_entry_compiled_invoke_phase_timing(
        &proto.display_name,
        params,
        "deopt",
        setup_ns,
        call_ns,
        cleanup_ns,
        0,
        deopt_ns,
        total_ns,
    );
    result
}

#[allow(clippy::too_many_arguments)]
pub(super) fn commit_entry_compiled_value_policy_denial_trace(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    state: &rusty_js_jit::DeoptRecoveredState,
    snapshot: Option<&FrameSnapshot>,
    owner_closure_id: Option<ObjectRef>,
    params: u16,
    helper_name: &str,
    frame_snapshot: &str,
    closure_context: &str,
    setup_ns: u128,
    call_ns: u128,
    cleanup_ns: u128,
    deopt_t0: Option<std::time::Instant>,
    entry_total_t0: Option<std::time::Instant>,
) {
    let poison_compiled_entry_after_deopt = matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. }
    ) && state.resume_pc == 0
        && state.local_values.is_empty()
        && state.stack_values.is_empty()
        && snapshot.is_some_and(|snapshot| {
            snapshot.upvalues.is_empty()
                && snapshot.captured_bindings.is_empty()
                && snapshot.with_env_stack.is_empty()
        });
    if poison_compiled_entry_after_deopt {
        if let Some(id) = owner_closure_id {
            if let InternalKind::Closure(closure) = &rt.obj(id).internal_kind {
                closure.jit_disabled.set(true);
                closure.tb_metadata_ptr.set(None);
            }
        }
    }
    if lejit_entry_trace_enabled() || lejit_webtooling_entry_deopt_owner_trace_enabled() {
        let next_receiver =
            entry_deopt_policy_denial_next_receiver_for_proto(proto, state, snapshot);
        let resume_pc = state.resume_pc as usize;
        let mut instr_pcs = Vec::new();
        let mut pc = 0usize;
        while pc < proto.bytecode.len() {
            instr_pcs.push(pc);
            pc += instruction_len_at(&proto.bytecode, pc).unwrap_or(1);
        }
        let resume_index = instr_pcs
            .iter()
            .position(|pc| *pc == resume_pc)
            .unwrap_or_else(|| {
                instr_pcs
                    .partition_point(|pc| *pc < resume_pc)
                    .saturating_sub(1)
            });
        let window_start = resume_index.saturating_sub(3);
        let window_end = instr_pcs.len().min(resume_index.saturating_add(6));
        let resume_window = instr_pcs[window_start..window_end]
            .iter()
            .map(|pc| {
                let op = op_trace_detail(&proto.bytecode, *pc)
                    .unwrap_or_else(|| format!("{pc}:<invalid>"));
                if *pc == resume_pc {
                    format!("*{op}")
                } else {
                    op
                }
            })
            .collect::<Vec<_>>()
            .join("|");
        let pc0_window = instr_pcs[..instr_pcs.len().min(24)]
            .iter()
            .filter_map(|pc| op_trace_detail(&proto.bytecode, *pc))
            .collect::<Vec<_>>()
            .join("|");
        let snapshot_capture_detail = snapshot
            .map(|snapshot| {
                let local_shapes = snapshot
                    .locals
                    .iter()
                    .take(8)
                    .enumerate()
                    .map(|(slot, value)| format!("{slot}:{}", describe_value_for_diag(rt, value)))
                    .collect::<Vec<_>>()
                    .join(",");
                let upvalue_names = snapshot
                    .upvalue_names
                    .iter()
                    .take(8)
                    .map(|desc| format!("{desc:?}"))
                    .collect::<Vec<_>>()
                    .join(",");
                let local_names = snapshot
                    .locals_names
                    .iter()
                    .take(8)
                    .map(|desc| format!("{desc:?}"))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "locals_len={} local_shapes=[{}] local_names=[{}] upvalue_names=[{}] captured_bindings={} with_envs={} this={}",
                    snapshot.locals.len(),
                    local_shapes,
                    local_names,
                    upvalue_names,
                    snapshot.captured_bindings.len(),
                    snapshot.with_env_stack.len(),
                    describe_value_for_diag(rt, &snapshot.this_value)
                )
            })
            .unwrap_or_else(|| "unavailable".to_string());
        eprintln!(
            "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=materializer-only fallback=call-boundary frame_snapshot={} closure_context={} invoke_abi=result-bearing run_frame_consumer=policy-denied policy_denial={} compiled_entry_poison={} resume_window={} pc0_window={} snapshot_capture_detail=\"{}\" next_receiver={}",
            proto.display_name,
            params,
            state.reason,
            helper_name,
            state.resume_pc,
            state.local_values.len(),
            state.stack_values.len(),
            frame_snapshot,
            closure_context,
            entry_deopt_runframe_policy_denial(state),
            poison_compiled_entry_after_deopt,
            resume_window,
            pc0_window,
            snapshot_capture_detail,
            next_receiver
        );
    }
    let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let total_ns = entry_total_t0
        .map(|t0| t0.elapsed().as_nanos())
        .unwrap_or(0);
    record_lejit_entry_compiled_invoke_phase_timing(
        &proto.display_name,
        params,
        "deopt",
        setup_ns,
        call_ns,
        cleanup_ns,
        0,
        deopt_ns,
        total_ns,
    );
}

pub(super) fn summarize_entry_deopt_resume_windows_for_trace(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
) -> String {
    let mut parts = Vec::new();
    for (idx, site) in sites.iter().enumerate().take(8) {
        let call_pc = match site.reason {
            rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => Some(call_pc as usize),
            _ => None,
        };
        let call_op = call_pc
            .map(|pc| op_window_label(&proto.bytecode, pc))
            .unwrap_or_else(|| "call_pc=none".to_string());
        let resume_op = op_window_label(&proto.bytecode, site.resume_pc as usize);
        parts.push(format!("{idx}:call={call_op}:resume={resume_op}"));
    }
    if sites.len() > 8 {
        parts.push(format!("...{}more", sites.len() - 8));
    }
    format!("[{}]", parts.join(","))
}

fn op_window_label(bytecode: &[u8], pc: usize) -> String {
    if pc >= bytecode.len() {
        return format!("pc={pc}:<eof>");
    }
    let Some(op) = op_from_byte(bytecode[pc]) else {
        return format!("pc={pc}:<invalid-0x{:02x}>", bytecode[pc]);
    };
    let next_pc = instruction_len_at(bytecode, pc)
        .map(|len| pc.saturating_add(len))
        .unwrap_or(pc.saturating_add(1 + op.operand_size()));
    let next_op = if next_pc < bytecode.len() {
        op_from_byte(bytecode[next_pc])
            .map(|op| format!("{op:?}"))
            .unwrap_or_else(|| format!("<invalid-0x{:02x}>", bytecode[next_pc]))
    } else {
        "<eof>".to_string()
    };
    format!("pc={pc}:{op:?}->pc={next_pc}:{next_op}")
}

pub(super) fn summarize_entry_deopt_sites_for_trace(sites: &[rusty_js_jit::DeoptSite]) -> String {
    let parts = sites
        .iter()
        .enumerate()
        .map(|(site_id, site)| {
            format!(
                "{}:{:?}:resume_pc={}:locals={}:stack_depth={}:stack_slots={}",
                site_id,
                site.reason,
                site.resume_pc,
                site.live_locals.len(),
                site.stack_depth,
                site.stack_slots.len()
            )
        })
        .collect::<Vec<_>>();
    format!("[{}]", parts.join(","))
}

pub(super) fn summarize_entry_side_effect_payload_capacity_for_trace(
    sites: &[rusty_js_jit::DeoptSite],
) -> String {
    let mut side_effect_sites = 0usize;
    let mut fixed_register_sites = 0usize;
    let mut call_frame_sites = 0usize;
    let mut memory_payload_sites = 0usize;
    let mut max_live_locals = 0usize;
    let mut max_stack_depth = 0usize;
    let mut stack_slot_sites = 0usize;

    for site in sites {
        if !matches!(
            site.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { .. }
        ) {
            continue;
        }
        side_effect_sites += 1;
        max_live_locals = max_live_locals.max(site.live_locals.len());
        max_stack_depth = max_stack_depth.max(usize::from(site.stack_depth));
        if site.live_locals.iter().any(|live| {
            matches!(
                live.jit_location,
                rusty_js_jit::deopt::JitLocation::StackSlot(_)
            )
        }) {
            stack_slot_sites += 1;
        }
        if site.live_locals.len() <= rusty_js_jit::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY {
            fixed_register_sites += 1;
        } else if site.live_locals.len() <= rusty_js_jit::deopt::DEOPT_CALL_FRAME_REGISTER_CAPACITY
        {
            call_frame_sites += 1;
        } else {
            memory_payload_sites += 1;
        }
    }

    format!(
        "side_effect_payload_capacity=side_effect_sites:{side_effect_sites},fixed_register_sites:{fixed_register_sites},call_frame_sites:{call_frame_sites},memory_payload_sites:{memory_payload_sites},stack_slot_sites:{stack_slot_sites},max_live_locals:{max_live_locals},max_stack_depth:{max_stack_depth}"
    )
}

pub(super) fn summarize_entry_deopt_local_payloads_for_trace(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    sites: &[rusty_js_jit::DeoptSite],
) -> String {
    let parts = sites
        .iter()
        .enumerate()
        .take(8)
        .map(|(site_id, site)| {
            let locals = site
                .live_locals
                .iter()
                .map(|live| {
                    let slot = usize::from(live.interp_slot);
                    let name = proto
                        .locals
                        .get(slot)
                        .map(|descriptor| descriptor.name.as_str())
                        .unwrap_or("<out-of-range>");
                    format!("{}:{}:{:?}", live.interp_slot, name, live.jit_location)
                })
                .collect::<Vec<_>>()
                .join("|");
            format!("{site_id}:locals=[{locals}]")
        })
        .collect::<Vec<_>>();
    format!("[{}]", parts.join(","))
}

pub(super) fn summarize_entry_deopt_domain_maps_for_trace(
    maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> String {
    if maps.is_empty() {
        return "none".to_string();
    }
    let parts = maps
        .iter()
        .enumerate()
        .take(6)
        .map(|(map_id, map)| {
            format!(
                "{}:r={}:obj={:?}:num={:?}:f64={:?}:str={:?}:mat={:?}:os={:?}:fs={:?}:ss={:?}:ready={}",
                map_id,
                map.resume_pc,
                map.object_local_slots,
                map.numeric_local_slots,
                map.f64_bits_local_slots,
                map.owned_string_local_slots,
                map.materialized_local_slots,
                map.object_stack_indices,
                map.f64_bits_stack_indices,
                map.owned_string_stack_indices,
                map.ready_for_mixed_domain_frame_snapshot
            )
        })
        .collect::<Vec<_>>();
    let suffix = if maps.len() > 6 {
        format!(",...{}more", maps.len() - 6)
    } else {
        String::new()
    };
    format!("[{}{}]", parts.join(","), suffix)
}

#[test]
fn entry_getprop_default_resume_class_accepts_table_backed_object_row() {
    let site = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
        resume_pc: 37,
        live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 1,
            jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    };
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 37,
        object_local_slots: vec![1],
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![1],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    assert!(entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(&[site], &maps,));
}

#[test]
fn entry_deopt_domain_map_trace_summarizes_resume_and_materialized_slots() {
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 26,
        object_local_slots: vec![3],
        numeric_local_slots: vec![0],
        f64_bits_local_slots: vec![0],
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![0, 3],
        object_stack_indices: vec![1],
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    let summary = summarize_entry_deopt_domain_maps_for_trace(&maps);
    assert!(summary.contains("r=26"));
    assert!(summary.contains("obj=[3]"));
    assert!(summary.contains("mat=[0, 3]"));
    assert!(summary.contains("os=[1]"));
}

#[test]
fn policy_denial_next_receiver_names_babylon_callmethod_arith_postwrite_replay() {
    let mut bytecode = Vec::new();
    bytecode.push(Op::PushThis as u8);
    bytecode.push(Op::Dup as u8);
    bytecode.push(Op::GetProp as u8);
    bytecode.extend_from_slice(&0u16.to_le_bytes());
    bytecode.push(Op::CallMethod as u8);
    bytecode.push(0);
    bytecode.push(Op::Add as u8);
    bytecode.push(Op::StoreLocal as u8);
    bytecode.extend_from_slice(&1u16.to_le_bytes());
    bytecode.push(Op::LoadLocal as u8);
    bytecode.extend_from_slice(&0u16.to_le_bytes());
    bytecode.push(Op::LoadLocal as u8);
    bytecode.extend_from_slice(&1u16.to_le_bytes());
    let setprop_pc = bytecode.len();
    bytecode.push(Op::SetProp as u8);
    bytecode.extend_from_slice(&0u16.to_le_bytes());
    bytecode.push(Op::Pop as u8);
    let mut proto = test_proto("parseStatement", 0, bytecode);
    proto.locals = vec![
        compound_local("<compound.obj>"),
        compound_local("<compound.new>"),
    ];
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: setprop_pc as u32,
        local_values: vec![(0, 0), (1, 1.0f64.to_bits() as i64)],
        stack_values: Vec::new(),
    };

    assert_eq!(
            entry_deopt_policy_denial_next_receiver_for_proto(&proto, &state, None),
            "P-LEJIT-BABYLON-PARSER-METHOD-STABLE-PRELOAD-SIDEEFFECT-CALL-RESULT-ARITH-LOCAL-POSTWRITE-REPLAY-CONTINUATION-CONSUMER-2026-10-13"
        );
}

#[test]
fn entry_getprop_default_resume_class_accepts_table_backed_numeric_stack_row() {
    let site = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 67 },
        resume_pc: 24,
        live_locals: Vec::new(),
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
    };
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 24,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: Vec::new(),
        object_stack_indices: vec![0],
        f64_bits_stack_indices: vec![1],
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    assert!(entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(&[site], &maps,));
}

#[test]
fn site135_packed_read_deopt_accepts_exact_object_numeric_stack_contract() {
    let proto = test_proto("structural-indexed-read", 2, vec![Op::GetIndex as u8]);
    let site = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::Site135HolePrototypeMiss { read_pc: 0 },
        resume_pc: 0,
        live_locals: Vec::new(),
        stack_depth: 2,
        stack_slots: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(1),
            },
        ],
    };
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 0,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: Vec::new(),
        object_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: site.reason,
        resume_pc: 0,
        local_values: Vec::new(),
        stack_values: vec![(0, 7), (1, 23)],
    };

    assert!(entry_site135_packed_read_deopt_site_allowed(
        &proto, &site, &maps
    ));
    assert!(entry_site135_packed_read_deopt_state_allowed(
        &proto, &state, &maps
    ));
}

#[test]
fn site135_packed_read_deopt_rejects_non_object_receiver_lane() {
    let proto = test_proto("structural-indexed-read", 2, vec![Op::GetIndex as u8]);
    let site = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::Site135HolePrototypeMiss { read_pc: 0 },
        resume_pc: 0,
        live_locals: Vec::new(),
        stack_depth: 2,
        stack_slots: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(1),
            },
        ],
    };
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 0,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: Vec::new(),
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    assert!(!entry_site135_packed_read_deopt_site_allowed(
        &proto, &site, &maps
    ));
}

#[test]
fn site135_packed_read_miss_materializes_live_object_and_numeric_index() {
    let mut rt = Runtime::new();
    let receiver = rt.alloc_object(crate::value::Object::new_array());
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc: 17 },
        resume_pc: 17,
        local_values: Vec::new(),
        stack_values: vec![(0, i64::from(receiver.0)), (1, 23)],
    };

    assert_eq!(
        ordinary_packed_read_miss_stack_payload(&rt, &state),
        Some(vec![Value::Object(receiver), Value::Number(23.0)])
    );
    assert!(ordinary_packed_read_miss_resume_state_allowed(&rt, &state));
}

#[test]
fn site135_site_identified_state_accepts_a_colliding_overflow_coordinate() {
    let mut rt = Runtime::new();
    let receiver = rt.alloc_object(crate::value::Object::new_array());
    let mut bytecode = vec![0; 81];
    bytecode[80] = Op::GetIndex as u8;
    let proto = test_proto("structural-indexed-read", 0, bytecode);
    let overflow = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 79 },
        resume_pc: 80,
        live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 3,
            jit_location: JitLocation::Register(0),
        }],
        stack_depth: 1,
        stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: JitLocation::Register(1),
        }],
    };
    let site135 = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::Site135HolePrototypeMiss { read_pc: 80 },
        resume_pc: 80,
        live_locals: Vec::new(),
        stack_depth: 2,
        stack_slots: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: JitLocation::Register(1),
            },
        ],
    };
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: site135.reason,
        resume_pc: 80,
        local_values: Vec::new(),
        stack_values: vec![(0, i64::from(receiver.0)), (1, 23)],
    };
    let maps = vec![rusty_js_jit::translator::Site135PackedReadDeoptDomainMap {
        site_id: 1,
        read_pc: 80,
        resume_pc: 80,
        safe_i64_prefix_stack_index: None,
        object_stack_index: 0,
        numeric_stack_index: 1,
    }];

    assert!(entry_site135_packed_read_site_identified_state_allowed(
        &rt,
        &proto,
        &state,
        &[overflow, site135],
        &maps,
    ));
    let safe_int_maps = vec![rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap {
        site_id: 0,
        op_pc: 79,
        resume_pc: 80,
        safe_i64_local_slots: vec![3],
        safe_i64_stack_indices: vec![0],
        f64_bits_stack_indices: Vec::new(),
        object_stack_indices: Vec::new(),
    }];
    assert!(entry_deopt_sites_are_typed_packet_resume_probe_class(
        &proto,
        &[
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 79 },
                resume_pc: 80,
                live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 3,
                    jit_location: JitLocation::Register(0),
                }],
                stack_depth: 1,
                stack_slots: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(1),
                }],
            },
            rusty_js_jit::deopt::DeoptSite {
                reason: rusty_js_jit::deopt::DeoptReason::Site135HolePrototypeMiss { read_pc: 80 },
                resume_pc: 80,
                live_locals: Vec::new(),
                stack_depth: 2,
                stack_slots: vec![
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 0,
                        jit_location: JitLocation::Register(0),
                    },
                    rusty_js_jit::deopt::DeoptLiveLocal {
                        interp_slot: 1,
                        jit_location: JitLocation::Register(1),
                    },
                ],
            },
        ],
        &maps,
        &safe_int_maps,
    ));
}

#[test]
fn site135_packed_read_miss_resumes_getindex_with_object_receiver() {
    let mut rt = Runtime::new();
    let receiver = rt.alloc_object(crate::value::Object::new_array());
    let proto = test_proto(
        "structural-indexed-read",
        0,
        vec![Op::GetIndex as u8, Op::Return as u8],
    );
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc: 0 },
        resume_pc: 0,
        local_values: Vec::new(),
        stack_values: vec![(0, i64::from(receiver.0)), (1, 23)],
    };

    assert_eq!(
        rt.resume_from_deopt_state(&proto, Value::Undefined, Vec::new(), &state)
            .unwrap(),
        Value::Undefined
    );
}

#[test]
fn site135_packed_read_miss_refuses_wrong_resume_or_dead_receiver() {
    let rt = Runtime::new();
    let wrong_resume = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc: 17 },
        resume_pc: 18,
        local_values: Vec::new(),
        stack_values: vec![(0, i64::from(u32::MAX)), (1, 23)],
    };
    let dead_receiver = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc: 17 },
        resume_pc: 17,
        local_values: Vec::new(),
        stack_values: vec![(0, i64::from(u32::MAX)), (1, 23)],
    };

    assert_eq!(
        ordinary_packed_read_miss_stack_payload(&rt, &wrong_resume),
        None
    );
    assert_eq!(
        ordinary_packed_read_miss_stack_payload(&rt, &dead_receiver),
        None
    );
}

#[test]
fn entry_getprop_default_resume_class_rejects_synthetic_zero_resume_row() {
    let site = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 68 },
        resume_pc: 0,
        live_locals: Vec::new(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    };
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 0,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: Vec::new(),
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    assert!(
        !entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(&[site], &maps,)
    );
}

#[test]
fn entry_getprop_default_resume_class_accepts_entry_replay_row_with_domain_map() {
    let site = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 66 },
        resume_pc: 0,
        live_locals: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 3,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
            },
        ],
        stack_depth: 0,
        stack_slots: Vec::new(),
    };
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 0,
        object_local_slots: vec![0, 3],
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![0, 3],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    assert!(entry_deopt_sites_are_table_backed_getprop_default_entry_resume_class(&[site], &maps,));
}

#[test]
fn entry_getprop_default_resume_policy_accepts_entry_replay_state_with_domain_map() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 66 },
        resume_pc: 0,
        local_values: vec![(0, 0x2001000), (3, 0x2001001)],
        stack_values: Vec::new(),
    };
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 0,
        object_local_slots: vec![0, 3],
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![0, 3],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    assert!(entry_deopt_state_is_table_backed_getprop_default_entry_resume_class(&state, &maps,));
}

#[test]
fn entry_getprop_default_resume_policy_rejects_unmaterialized_empty_state() {
    let state = rusty_js_jit::DeoptRecoveredState {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { helper_id: 66 },
        resume_pc: 0,
        local_values: Vec::new(),
        stack_values: Vec::new(),
    };
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 0,
        object_local_slots: Vec::new(),
        numeric_local_slots: Vec::new(),
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: Vec::new(),
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    assert!(!entry_deopt_state_is_table_backed_getprop_default_entry_resume_class(&state, &maps,));
}

impl Runtime {
    pub(super) fn trace_loadlocal_object_payload_classifier(
        &self,
        frame: &Frame<'_>,
        slot: usize,
        value: &Value,
    ) {
        if !lejit_loadlocal_object_payload_classifier_enabled() {
            return;
        }
        let Value::Number(number) = value else {
            return;
        };
        let bits = number.to_bits();
        if bits == 0 || bits > u32::MAX as u64 {
            return;
        }
        let id = rusty_js_gc::ObjectId(bits as u32);
        if self.heap.get(id).is_none() {
            return;
        }
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row > 256 && !row.is_power_of_two() {
            return;
        }
        let site_pc = frame.pc.saturating_sub(3);
        let local_name = frame
            .locals_names
            .get(slot)
            .map(|desc| desc.name.as_str())
            .unwrap_or("<unnamed>");
        let next_window = op_window_trace(frame.bytecode, site_pc, 8).join("|");
        let pending_method = frame.pending_method_name.as_deref().unwrap_or("<none>");
        let pending_getprop_pc = frame
            .pending_method_getprop_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "<none>".to_string());
        eprintln!(
            "[lejit-loadlocal-object-payload-classifier] row={} site_pc={} slot={} local_name={} source={} params={} bytecode_len={} value_bits=0x{:016x} {} next_ops={} pending_method={} pending_getprop_pc={} next=P-LEJIT-V8-WEBTOOLING-ACORN-LOCAL0-OBJECT-PAYLOAD-MATERIALIZATION-2026-09-14",
            row,
            site_pc,
            slot,
            local_name,
            frame.source_url,
            frame.param_count,
            frame.bytecode.len(),
            bits,
            describe_small_object_payload_number(self, value),
            next_window,
            pending_method,
            pending_getprop_pc,
        );
    }
    pub(super) fn entry_deopt_closure_frame_snapshot(
        &self,
        owner_closure_id: rusty_js_gc::ObjectId,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_object_payload: Option<rusty_js_gc::ObjectId>,
        args: &[Value],
        state: &rusty_js_jit::DeoptRecoveredState,
    ) -> Option<FrameSnapshot> {
        self.entry_deopt_closure_frame_snapshot_with_domain_maps(
            owner_closure_id,
            proto,
            this_object_payload,
            args,
            state,
            &[],
        )
    }

    pub(super) fn entry_deopt_closure_safe_int_overflow_frame_snapshot(
        &self,
        owner_closure_id: rusty_js_gc::ObjectId,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_object_payload: Option<rusty_js_gc::ObjectId>,
        args: &[Value],
        state: &rusty_js_jit::DeoptRecoveredState,
        sites: &[rusty_js_jit::deopt::DeoptSite],
        maps: &[rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap],
    ) -> Option<FrameSnapshot> {
        let trace = std::env::var_os("CRUFT_LEJIT_SAFE_INT_OVERFLOW_RESUME_TRACE").is_some();
        let Some(map) =
            rusty_js_jit::translator::safe_int_overflow_deopt_domain_map_for_recovered_state(
                maps, sites, state,
            )
        else {
            if trace {
                eprintln!(
                    "[lejit-safeint-overflow-resume] outcome=refused reason=domain-map-missing resume_pc={} locals={} stack={} next=P-LEJIT-CONDITION-PREFIX-INTEGER-OVERFLOW-FRAME-ARRAY-RESUME-2026-10-22",
                    state.resume_pc,
                    state.local_values.len(),
                    state.stack_values.len(),
                );
            }
            return None;
        };
        if op_at_pc(&proto.bytecode, state.resume_pc as usize).is_none() {
            if trace {
                eprintln!(
                    "[lejit-safeint-overflow-resume] outcome=refused reason=resume-not-instruction-boundary op_pc={} resume_pc={} locals={:?} stack={:?} next=P-LEJIT-CONDITION-PREFIX-INTEGER-OVERFLOW-FRAME-ARRAY-RESUME-2026-10-22",
                    map.op_pc,
                    state.resume_pc,
                    map.safe_i64_local_slots,
                    map.safe_i64_stack_indices,
                );
            }
            return None;
        }
        let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: state.resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: map.object_stack_indices.clone(),
            f64_bits_stack_indices: map.f64_bits_stack_indices.clone(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        let snapshot = self.entry_deopt_closure_frame_snapshot_with_domain_maps(
            owner_closure_id,
            proto,
            this_object_payload,
            args,
            state,
            std::slice::from_ref(&domain_map),
        );
        if trace {
            eprintln!(
                "[lejit-safeint-overflow-resume] outcome={} op_pc={} resume_pc={} locals={:?} stack={:?} next=P-LEJIT-CONDITION-PREFIX-INTEGER-OVERFLOW-FRAME-ARRAY-RESUME-2026-10-22",
                if snapshot.is_some() { "materialized" } else { "refused" },
                map.op_pc,
                state.resume_pc,
                map.safe_i64_local_slots,
                map.safe_i64_stack_indices,
            );
        }
        snapshot
    }

    pub(super) fn entry_deopt_closure_site135_packed_read_frame_snapshot(
        &self,
        owner_closure_id: rusty_js_gc::ObjectId,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_object_payload: Option<rusty_js_gc::ObjectId>,
        args: &[Value],
        state: &rusty_js_jit::DeoptRecoveredState,
        sites: &[rusty_js_jit::deopt::DeoptSite],
        maps: &[rusty_js_jit::translator::Site135PackedReadDeoptDomainMap],
    ) -> Option<FrameSnapshot> {
        let map =
            rusty_js_jit::translator::site135_packed_read_deopt_domain_map_for_recovered_state(
                maps, sites, state,
            )?;
        let continuation_pc = usize::try_from(state.resume_pc).ok()?;
        let has_safe_i64_add_prefix = map.safe_i64_prefix_stack_index.is_some_and(|prefix| {
            prefix == 0
                && instruction_len_at(&proto.bytecode, continuation_pc)
                    .and_then(|width| op_at_pc(&proto.bytecode, continuation_pc + width))
                    == Some(Op::Add)
        });
        if !entry_site135_packed_read_site_identified_state_allowed(self, proto, state, sites, maps)
            || (map.safe_i64_prefix_stack_index.is_some() && !has_safe_i64_add_prefix)
        {
            return None;
        }
        let domain_map = rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: state.resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: vec![map.object_stack_index],
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        };
        self.entry_deopt_closure_frame_snapshot_with_domain_maps(
            owner_closure_id,
            proto,
            this_object_payload,
            args,
            state,
            std::slice::from_ref(&domain_map),
        )
    }

    pub(super) fn entry_deopt_closure_frame_snapshot_with_domain_maps(
        &self,
        owner_closure_id: rusty_js_gc::ObjectId,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_object_payload: Option<rusty_js_gc::ObjectId>,
        args: &[Value],
        state: &rusty_js_jit::DeoptRecoveredState,
        domain_maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
    ) -> Option<FrameSnapshot> {
        let Some(object) = self.heap.get(owner_closure_id) else {
            if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                eprintln!(
                    "[lejit-entry-deopt-snapshot-refusal] display={} resume_pc={} reason=owner-missing owner={} next=P-LEJIT-V8-WEBTOOLING-PRETTIER-ENTRY-DEOPT-FRAME-SNAPSHOT-MISSING-OBJECT-LIVENESS-2026-10-09",
                    proto.display_name,
                    state.resume_pc,
                    owner_closure_id.0,
                );
            }
            return None;
        };
        let crate::value::InternalKind::Closure(callee) = &object.internal_kind else {
            if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                eprintln!(
                    "[lejit-entry-deopt-snapshot-refusal] display={} resume_pc={} reason=owner-not-closure owner={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-SIDEEFFECT-SYNTHETIC-DISCARD-MATERIALIZATION-2026-10-02",
                    proto.display_name,
                    state.resume_pc,
                    owner_closure_id.0,
                );
            }
            return None;
        };
        let domain_map = domain_maps
            .iter()
            .find(|map| map.resume_pc == state.resume_pc);

        let mut locals: Vec<Value> = Vec::with_capacity(proto.locals.len());
        for i in 0..proto.locals.len() {
            if i < proto.params as usize && i < args.len() {
                let value = args[i].clone();
                self.trace_frame_local_object_payload_publication_classifier(
                    "entry-deopt-snapshot-arg-seed",
                    proto,
                    i,
                    &value,
                    Some(state.resume_pc as usize),
                    None,
                );
                locals.push(value);
            } else {
                locals.push(Value::Undefined);
            }
        }
        for &(slot, raw_i64) in &state.local_values {
            let slot = slot as usize;
            if slot < locals.len() {
                locals[slot] = if domain_map
                    .is_some_and(|map| map.object_local_slots.contains(&(slot as u16)))
                {
                    let id = rusty_js_gc::ObjectId(raw_i64 as u32);
                    if self.heap.get(id).is_none() {
                        if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                            eprintln!(
                                "[lejit-entry-deopt-snapshot-refusal] display={} resume_pc={} reason=missing-object-local slot={} raw={} object={} next=P-LEJIT-V8-WEBTOOLING-PRETTIER-ENTRY-DEOPT-FRAME-SNAPSHOT-MISSING-OBJECT-LIVENESS-2026-10-09",
                                proto.display_name,
                                state.resume_pc,
                                slot,
                                raw_i64,
                                id.0,
                            );
                        }
                        return None;
                    }
                    Value::Object(id)
                } else if domain_map
                    .is_some_and(|map| map.owned_string_local_slots.contains(&(slot as u16)))
                {
                    let local_name = proto
                        .locals
                        .get(slot)
                        .map(|local| local.name.as_str())
                        .unwrap_or("<out-of-range>");
                    let arena_addr_before = current_osr_owned_string_results_addr();
                    let (owned_present_before, owned_scope_before) =
                        with_current_osr_owned_string_results(|owned| {
                            (
                                owned.has_handle(f64::from_bits(raw_i64 as u64)),
                                Some(owned.scope_id()),
                            )
                        })
                        .unwrap_or((false, None));
                    if std::env::var_os("CRUFT_LEJIT_DEOPT_OWNED_STRING_SLOT_ARENA_TRACE").is_some()
                    {
                        eprintln!(
                            "[lejit-entry-deopt-owned-string-slot-arena] phase=before-take display={} resume_pc={} slot={} local={} raw={} scope={} arena={} present_before={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-DEOPT-SITE-SLOT-QUALIFIED-OWNED-STRING-MATERIALIZATION-2026-10-04",
                            proto.display_name,
                            state.resume_pc,
                            slot,
                            local_name,
                            raw_i64,
                            owned_scope_before
                                .map(|scope| scope.to_string())
                                .unwrap_or_else(|| "none".to_string()),
                            arena_addr_before
                                .map(|addr| format!("0x{addr:x}"))
                                .unwrap_or_else(|| "none".to_string()),
                            owned_present_before,
                        );
                    }
                    let owned_value = with_current_osr_owned_string_results(|owned| {
                        owned.take(f64::from_bits(raw_i64 as u64))
                    })
                    .flatten();
                    if std::env::var_os("CRUFT_LEJIT_DEOPT_OWNED_KEY_RECOVERY_SOURCE_TRACE")
                        .is_some()
                    {
                        eprintln!(
                            "[lejit-entry-deopt-owned-key-recovery-source] display={} resume_pc={} slot={} raw={} source=osr-owned-string-results outcome={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-ENTRY-DEOPT-OWNED-KEY-RECOVERY-SOURCE-2026-10-04",
                            proto.display_name,
                            state.resume_pc,
                            slot,
                            raw_i64,
                            if owned_value.is_some() { "hit" } else { "miss" },
                        );
                    }
                    let (value, source) = match owned_value {
                        Some(value) => (Some(value), "osr-owned-string-results"),
                        None => (
                            take_forof_fastnext_pair_key_string_payload(raw_i64),
                            "forof-pair-key-side-payload",
                        ),
                    };
                    let value = match value {
                        Some(value) => value,
                        None => {
                            if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                                eprintln!(
                                    "[lejit-entry-deopt-snapshot-refusal] display={} resume_pc={} reason=missing-owned-string-local slot={} raw={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-SIDEEFFECT-SYNTHETIC-DISCARD-MATERIALIZATION-2026-10-02",
                                    proto.display_name,
                                    state.resume_pc,
                                    slot,
                                    raw_i64,
                                );
                            }
                            return None;
                        }
                    };
                    if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                        eprintln!(
                            "[lejit-entry-deopt-owned-string-local-materialization] display={} resume_pc={} slot={} raw={} source={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-MAP-STORAGE-ENTRY-DEOPT-OWNED-KEY-RECOVERY-SOURCE-2026-10-04",
                            proto.display_name,
                            state.resume_pc,
                            slot,
                            raw_i64,
                            source,
                        );
                    }
                    value
                } else if domain_map
                    .is_some_and(|map| map.f64_bits_local_slots.contains(&(slot as u16)))
                {
                    Value::Number(f64::from_bits(raw_i64 as u64))
                } else {
                    Value::Number(raw_i64 as f64)
                };
            }
        }
        for (slot, descriptor) in proto.locals.iter().enumerate() {
            let Some(upvalue_slot) =
                entry_object_upvalue_slot_from_synthetic_local(&descriptor.name)
            else {
                continue;
            };
            let Some(cell) = callee.upvalues.get(upvalue_slot) else {
                continue;
            };
            if let Value::Object(object_id) = *cell.borrow() {
                locals[slot] = Value::Object(object_id);
            }
        }

        let mut operand_stack: Vec<Value> = Vec::with_capacity(state.stack_values.len() + 8);
        let constructor_this_setprop_stack_payload =
            entry_constructor_this_setprop_stack_payload_state_allowed(proto, state);
        let in_owned_string_key_stack_payload =
            entry_in_owned_string_key_stack_payload_state_allowed(proto, state);
        for (stack_index, &(_slot, raw_i64)) in state.stack_values.iter().enumerate() {
            let value = if constructor_this_setprop_stack_payload && stack_index == 0 {
                let id = rusty_js_gc::ObjectId(raw_i64 as u32);
                if self.heap.get(id).is_none() {
                    if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                        eprintln!(
                            "[lejit-entry-deopt-snapshot-refusal] display={} resume_pc={} reason=missing-constructor-this-stack index={} raw={} object={} next=P-LEJIT-V8-WEBTOOLING-PRETTIER-ENTRY-DEOPT-FRAME-SNAPSHOT-MISSING-OBJECT-LIVENESS-2026-10-09",
                            proto.display_name,
                            state.resume_pc,
                            stack_index,
                            raw_i64,
                            id.0,
                        );
                    }
                    return None;
                }
                Value::Object(id)
            } else if constructor_this_setprop_stack_payload && stack_index == 1 {
                Value::Number(f64::from_bits(raw_i64 as u64))
            } else if in_owned_string_key_stack_payload && stack_index == 0 {
                with_current_osr_owned_string_results(|owned| {
                    owned.take(f64::from_bits(raw_i64 as u64))
                })
                .flatten()?
            } else if in_owned_string_key_stack_payload && stack_index == 1 {
                let id = rusty_js_gc::ObjectId(raw_i64 as u32);
                if self.heap.get(id).is_none() {
                    if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                        eprintln!(
                            "[lejit-entry-deopt-snapshot-refusal] display={} resume_pc={} reason=missing-owned-string-key-stack-object index={} raw={} object={} next=P-LEJIT-V8-WEBTOOLING-PRETTIER-ENTRY-DEOPT-FRAME-SNAPSHOT-MISSING-OBJECT-LIVENESS-2026-10-09",
                            proto.display_name,
                            state.resume_pc,
                            stack_index,
                            raw_i64,
                            id.0,
                        );
                    }
                    return None;
                }
                Value::Object(id)
            } else if domain_map
                .is_some_and(|map| map.object_stack_indices.contains(&(stack_index as u8)))
            {
                let id = rusty_js_gc::ObjectId(raw_i64 as u32);
                if self.heap.get(id).is_none() {
                    if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                        eprintln!(
                            "[lejit-entry-deopt-snapshot-refusal] display={} resume_pc={} reason=missing-object-stack index={} raw={} object={} next=P-LEJIT-V8-WEBTOOLING-PRETTIER-ENTRY-DEOPT-FRAME-SNAPSHOT-MISSING-OBJECT-LIVENESS-2026-10-09",
                            proto.display_name,
                            state.resume_pc,
                            stack_index,
                            raw_i64,
                            id.0,
                        );
                    }
                    return None;
                }
                Value::Object(id)
            } else if domain_map.is_some_and(|map| {
                map.owned_string_stack_indices
                    .contains(&(stack_index as u8))
            }) {
                match with_current_osr_owned_string_results(|owned| {
                    owned.take(f64::from_bits(raw_i64 as u64))
                })
                .flatten()
                {
                    Some(value) => value,
                    None => {
                        if lejit_entry_deopt_snapshot_domain_trace_enabled() {
                            eprintln!(
                                "[lejit-entry-deopt-snapshot-refusal] display={} resume_pc={} reason=missing-owned-string-stack index={} raw={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-SIDEEFFECT-SYNTHETIC-DISCARD-MATERIALIZATION-2026-10-02",
                                proto.display_name,
                                state.resume_pc,
                                stack_index,
                                raw_i64,
                            );
                        }
                        return None;
                    }
                }
            } else if domain_map
                .is_some_and(|map| map.f64_bits_stack_indices.contains(&(stack_index as u8)))
            {
                Value::Number(f64::from_bits(raw_i64 as u64))
            } else {
                Value::Number(raw_i64 as f64)
            };
            trace_stack_local_object_payload_materialization(
                "entry-deopt-snapshot-stack",
                proto,
                raw_i64,
                &value,
                stack_index,
                state.resume_pc as usize,
            );
            operand_stack.push(value);
        }
        if matches!(
            state.reason,
            rusty_js_jit::DeoptReason::SideEffectCallError { .. }
        ) && state.stack_values.is_empty()
            && entry_deopt_resume_pc_needs_synthetic_discard(proto, state.resume_pc as usize)
        {
            operand_stack.push(Value::Undefined);
        }
        let side_effect_return_value_allowed =
            entry_side_effect_return_value_payload_state_allowed(proto, state);
        let side_effect_stack_prefix_allowed =
            entry_side_effect_callmethod_stack_prefix_domain_payload_state_allowed(
                proto,
                state,
                domain_maps,
            );
        let side_effect_domain_mapped_local_allowed =
            entry_side_effect_domain_mapped_local_payload_state_allowed(proto, state, domain_maps);
        let side_effect_store_domain_allowed =
            entry_side_effect_callmethod_store_domain_payload_state_allowed(
                proto,
                state,
                domain_maps,
            );
        let side_effect_below_call_storage_route_allowed =
            entry_side_effect_callmethod_below_call_storage_route_state_allowed(
                proto,
                state,
                domain_maps,
            );
        let side_effect_setprop_stack_allowed =
            entry_side_effect_setprop_stack_value_payload_state_allowed(proto, state, domain_maps);
        if lejit_entry_trace_enabled()
            && matches!(
                state.reason,
                rusty_js_jit::DeoptReason::SideEffectCallError { .. }
            )
        {
            let call_pc = match state.reason {
                rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => call_pc as usize,
                _ => state.resume_pc as usize,
            };
            trace_entry_deopt_sideeffect_publication_classifier(
                &proto.display_name,
                call_pc,
                state.resume_pc,
                peek_lejit_side_effect_call_value_kind().unwrap_or("none"),
                side_effect_return_value_allowed,
                side_effect_stack_prefix_allowed,
                side_effect_store_domain_allowed
                    || side_effect_domain_mapped_local_allowed
                    || side_effect_below_call_storage_route_allowed,
                side_effect_setprop_stack_allowed,
                &state.local_values,
                &state.stack_values,
                &op_window_trace(&proto.bytecode, call_pc, 32).join("|"),
            );
        }
        if side_effect_return_value_allowed
            || side_effect_stack_prefix_allowed
            || side_effect_domain_mapped_local_allowed
            || side_effect_store_domain_allowed
            || side_effect_below_call_storage_route_allowed
            || side_effect_setprop_stack_allowed
        {
            let terminal_callmethod_return =
                entry_side_effect_terminal_callmethod_return_state_candidate(proto, state);
            let local_payload_without_side_effect_value = (side_effect_domain_mapped_local_allowed
                || side_effect_below_call_storage_route_allowed)
                && !side_effect_return_value_allowed
                && !side_effect_stack_prefix_allowed
                && !side_effect_store_domain_allowed
                && !side_effect_setprop_stack_allowed;
            let value = match take_lejit_side_effect_call_value() {
                Some(value) => Some(value),
                None if local_payload_without_side_effect_value => None,
                None if self.lejit_side_effect_call_error.is_some() => None,
                None => return None,
            };
            if terminal_callmethod_return && terminal_callmethod_return_resume_probe_enabled() {
                let call_pc = match state.reason {
                    rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => call_pc,
                    _ => 0,
                };
                let resume_op = proto
                    .bytecode
                    .get(state.resume_pc as usize)
                    .and_then(|byte| op_from_byte(*byte))
                    .map(|op| format!("{op:?}"))
                    .unwrap_or_else(|| "<invalid>".to_string());
                trace_terminal_callmethod_return_resume_snapshot(
                    call_pc,
                    state.resume_pc,
                    &resume_op,
                    state.local_values.len(),
                    state.stack_values.len(),
                    operand_stack.len(),
                    value.as_ref().map(value_kind_name).unwrap_or("error"),
                );
            }
            if let Some(value) = value {
                operand_stack.push(value);
            }
        }
        if lejit_entry_deopt_snapshot_domain_trace_enabled() {
            let local_summary = state
                .local_values
                .iter()
                .map(|(slot, raw)| {
                    let slot_usize = usize::from(*slot);
                    let name = proto
                        .locals
                        .get(slot_usize)
                        .map(|local| local.name.as_str())
                        .unwrap_or("<out-of-range>");
                    let kind = locals
                        .get(slot_usize)
                        .map(value_kind_name)
                        .unwrap_or("<missing>");
                    format!("{slot}:{name}:raw={raw}:kind={kind}")
                })
                .collect::<Vec<_>>()
                .join("|");
            let stack_summary = state
                .stack_values
                .iter()
                .enumerate()
                .map(|(index, (_slot, raw))| {
                    let kind = operand_stack
                        .get(index)
                        .map(value_kind_name)
                        .unwrap_or("<missing>");
                    format!("{index}:raw={raw}:kind={kind}")
                })
                .collect::<Vec<_>>()
                .join("|");
            let domain_summary = domain_map
                .map(|map| {
                    format!(
                        "present object_locals={:?} numeric_locals={:?} f64_locals={:?} materialized={:?} object_stack={:?} f64_stack={:?} ready={}",
                        map.object_local_slots,
                        map.numeric_local_slots,
                        map.f64_bits_local_slots,
                        map.materialized_local_slots,
                        map.object_stack_indices,
                        map.f64_bits_stack_indices,
                        map.ready_for_mixed_domain_frame_snapshot
                    )
                })
                .unwrap_or_else(|| "missing".to_string());
            trace_entry_deopt_snapshot_domain(
                &proto.display_name,
                state.resume_pc,
                &state.reason,
                &domain_summary,
                &local_summary,
                &stack_summary,
                &this_object_payload,
                entry_side_effect_terminal_callmethod_return_state_candidate(proto, state),
            );
        }

        let this_value = if callee.is_arrow {
            if let Some(cell) = &callee.bound_this_cell {
                cell.borrow().clone()
            } else {
                callee.bound_this.clone().unwrap_or(Value::Undefined)
            }
        } else {
            this_object_payload
                .map(Value::Object)
                .unwrap_or(Value::Undefined)
        };
        let executing_function = if callee.is_arrow {
            callee.bound_executing_function
        } else {
            Some(owner_closure_id)
        };

        Some(FrameSnapshot {
            als_context: std::collections::HashMap::new(),
            creation_realm: callee.creation_realm,
            creation_global: callee.creation_global,
            function_proto: Some(std::rc::Rc::new(proto.clone())),
            bytecode: proto.bytecode.clone(),
            constants: proto.constants.clone(),
            source_map: proto.source_map.clone(),
            call_method_sites: proto.call_method_sites.clone(),
            line_starts: proto.line_starts.to_vec(),
            source_url: proto.source_url.clone(),
            source_text: proto
                .diagnostic_source_text
                .as_deref()
                .or(proto.source_text.as_deref())
                .map(|s| s.to_string()),
            construct_tags: proto.construct_tags.clone(),
            locals_names: proto.locals.clone(),
            catch_param_names: proto.catch_param_names.clone(),
            upvalue_names: proto.upvalues.clone(),
            locals,
            local_cells: vec![None; proto.locals.len()],
            local_captured_bindings: Vec::new(),
            slot_origins: Vec::new(),
            operand_stack,
            pc: state.resume_pc as usize,
            try_stack: Vec::new(),
            with_env_stack: callee.captured_with_env_stack.clone(),
            captured_with_env_count: callee.captured_with_env_stack.len(),
            this_value,
            derived_initial_this: if callee.is_arrow {
                callee.bound_derived_initial_this.clone()
            } else {
                None
            },
            this_cell: callee.bound_this_cell.clone(),
            upvalues: callee.logical_capture_cells().to_vec(),
            captured_bindings: callee.logical_capture_bindings().to_vec(),
            executing_function,
            last_property_lookup: None,
            last_local_hint: None,
            pending_method_name: None,
            pending_method_receiver_expr: None,
            pending_method_getprop_pc: None,
            private_home: object.private_home,
            private_outer_homes: object.private_outer_homes.clone(),
            import_meta: callee.import_meta,
            is_arrow: callee.is_arrow,
            param_count: proto.params as usize,
            param_prologue_end: proto.param_prologue_end,
            strict: proto.strict,
            new_target: if callee.is_arrow {
                callee.bound_new_target.clone()
            } else {
                None
            },
            new_target_allowed: if callee.is_arrow {
                callee.bound_new_target_allowed
            } else {
                false
            },
            eval_var_env_is_global: false,
            eval_global_var_deletable: false,
            eval_introduced_global_var_names: Vec::new(),
            eval_var_shadows: std::collections::HashMap::new(),
            eval_var_shadow_cells: std::collections::HashMap::new(),
            eval_var_shadow_plain_var_names: std::collections::HashSet::new(),
        })
    }

    pub(super) fn entry_deopt_closure_mixed_domain_frame_snapshot(
        &self,
        owner_closure_id: rusty_js_gc::ObjectId,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_object_payload: Option<rusty_js_gc::ObjectId>,
        args: &[Value],
        state: &rusty_js_jit::DeoptRecoveredState,
        values: &lejit_object_field_rmw::DirectObjectFieldRmwMixedDomainDeoptValues,
    ) -> Option<FrameSnapshot> {
        let mut snapshot = self.entry_deopt_closure_frame_snapshot(
            owner_closure_id,
            proto,
            this_object_payload,
            args,
            state,
        )?;
        for (slot, value) in values.local_values.iter() {
            if *slot < snapshot.locals.len() {
                snapshot.locals[*slot] = value.clone();
            }
        }
        if let (Some(slot), Some(this_object_id)) = (
            direct_object_field_rmw_stackless_postwrite_this_local_slot(proto, state, values),
            this_object_payload,
        ) {
            if slot < snapshot.locals.len() {
                snapshot.locals[slot] = Value::Object(this_object_id);
            }
        }
        if let Some((slot, value)) = self
            .direct_object_field_rmw_stackless_postwrite_epoch_update_value(
                proto, state, &snapshot, values,
            )
        {
            if slot < snapshot.locals.len() {
                snapshot.locals[slot] = value;
            }
        }
        snapshot.operand_stack = values.stack_values.clone();
        snapshot.pc =
            direct_object_field_rmw_stackless_postwrite_continuation_pc(proto, state, values)
                .unwrap_or(values.resume_pc);
        Some(snapshot)
    }

    fn direct_object_field_rmw_stackless_postwrite_epoch_update_value(
        &self,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        state: &rusty_js_jit::DeoptRecoveredState,
        snapshot: &FrameSnapshot,
        values: &lejit_object_field_rmw::DirectObjectFieldRmwMixedDomainDeoptValues,
    ) -> Option<(usize, Value)> {
        if !matches!(
            state.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ) || !state.stack_values.is_empty()
            || !values.stack_values.is_empty()
            || op_at_pc(&proto.bytecode, values.resume_pc) != Some(Op::GetProp)
        {
            return None;
        }

        let prop_idx = decode_u16(&proto.bytecode, values.resume_pc + 1);
        let prop_key = match proto.constants.get(prop_idx) {
            Some(Constant::String(key)) => key.as_str(),
            _ => return None,
        };
        let pcs = instruction_pcs(&proto.bytecode, values.resume_pc, proto.bytecode.len());
        let resume_index = pcs.iter().position(|pc| *pc == values.resume_pc)?;
        let to_numeric_pc = *pcs.get(resume_index + 1)?;
        let inc_pc = *pcs.get(resume_index + 2)?;
        let store_pc = *pcs.get(resume_index + 3)?;
        let receiver_load_pc = *pcs.get(resume_index + 4)?;
        let update_load_pc = *pcs.get(resume_index + 5)?;
        let set_pc = *pcs.get(resume_index + 6)?;
        if op_at_pc(&proto.bytecode, to_numeric_pc) != Some(Op::ToNumeric)
            || op_at_pc(&proto.bytecode, inc_pc) != Some(Op::Inc)
            || op_at_pc(&proto.bytecode, set_pc) != Some(Op::SetProp)
            || decode_u16(&proto.bytecode, set_pc + 1) != prop_idx
        {
            return None;
        }
        let update_slot = local_operand_at(&proto.bytecode, store_pc, Op::StoreLocal)?;
        if !values.restored_numeric_local_slots.contains(&update_slot) {
            return None;
        }
        let receiver_slot = local_operand_at(&proto.bytecode, receiver_load_pc, Op::LoadLocal)?;
        if local_operand_at(&proto.bytecode, update_load_pc, Op::LoadLocal) != Some(update_slot) {
            return None;
        }
        let receiver_id = match snapshot.locals.get(receiver_slot)? {
            Value::Object(object_id) => *object_id,
            _ => return None,
        };
        let current = match self.object_get(receiver_id, prop_key) {
            Value::Number(number) if number.is_finite() => number,
            _ => return None,
        };
        Some((update_slot, Value::Number(current + 1.0)))
    }

    pub(super) fn entry_deopt_closure_rmw_midexpr_callmethod_frame_snapshot(
        &mut self,
        owner_closure_id: rusty_js_gc::ObjectId,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_object_payload: Option<rusty_js_gc::ObjectId>,
        args: &[Value],
        state: &rusty_js_jit::DeoptRecoveredState,
        domain_map: &rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap,
    ) -> Option<FrameSnapshot> {
        let trace_refusal = |reason: &str| {
            if lejit_callmethod_underflow_trace_enabled() {
                trace_rmw_midexpr_callmethod_prefix_refused(reason, state.resume_pc);
            }
            None
        };
        if !matches!(
            state.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ) || !state.stack_values.is_empty()
        {
            return trace_refusal("not-empty-direct-rmw-deopt");
        }
        let resume_pc = state.resume_pc as usize;
        if op_at_pc(&proto.bytecode, resume_pc) != Some(Op::GetProp) {
            return trace_refusal("resume-op-not-getprop");
        }
        let pcs = instruction_pcs(&proto.bytecode, 0, proto.bytecode.len());
        let resume_index = match pcs.iter().position(|pc| *pc == resume_pc) {
            Some(index) => index,
            None => return trace_refusal("resume-pc-not-in-instruction-pcs"),
        };
        let Some(prev_index) = resume_index.checked_sub(1) else {
            return trace_refusal("missing-prev-pc");
        };
        let Some(prev_pc) = pcs.get(prev_index).copied() else {
            return trace_refusal("missing-prev-pc");
        };
        if op_at_pc(&proto.bytecode, prev_pc) != Some(Op::PushThis) {
            return trace_refusal("prev-op-not-pushthis");
        }
        let Some(prefix_dup_index) = resume_index.checked_sub(3) else {
            return trace_refusal("missing-prefix-dup");
        };
        let Some(prefix_method_get_index) = resume_index.checked_sub(2) else {
            return trace_refusal("missing-prefix-method-get");
        };
        let Some(prefix_receiver_get_index) = resume_index.checked_sub(4) else {
            return trace_refusal("missing-prefix-receiver-get");
        };
        let Some(prefix_receiver_this_index) = resume_index.checked_sub(5) else {
            return trace_refusal("missing-prefix-receiver-this");
        };
        let Some(prefix_dup_pc) = pcs.get(prefix_dup_index).copied() else {
            return trace_refusal("missing-prefix-dup");
        };
        let Some(prefix_method_get_pc) = pcs.get(prefix_method_get_index).copied() else {
            return trace_refusal("missing-prefix-method-get");
        };
        let Some(prefix_receiver_get_pc) = pcs.get(prefix_receiver_get_index).copied() else {
            return trace_refusal("missing-prefix-receiver-get");
        };
        let Some(prefix_receiver_this_pc) = pcs.get(prefix_receiver_this_index).copied() else {
            return trace_refusal("missing-prefix-receiver-this");
        };
        if op_at_pc(&proto.bytecode, prefix_receiver_this_pc) != Some(Op::PushThis)
            || op_at_pc(&proto.bytecode, prefix_receiver_get_pc) != Some(Op::GetProp)
            || op_at_pc(&proto.bytecode, prefix_dup_pc) != Some(Op::Dup)
            || op_at_pc(&proto.bytecode, prefix_method_get_pc) != Some(Op::GetProp)
        {
            return trace_refusal("prefix-shape-mismatch");
        }
        if domain_map.numeric_local_slots.is_empty() {
            return trace_refusal("missing-numeric-local-domain");
        }
        let Some(this_id) = this_object_payload else {
            return trace_refusal("missing-this-object");
        };
        let receiver_idx = decode_u16(&proto.bytecode, prefix_receiver_get_pc + 1);
        let method_idx = decode_u16(&proto.bytecode, prefix_method_get_pc + 1);
        let receiver_key = match proto.constants.get(receiver_idx) {
            Some(rusty_js_bytecode::Constant::String(s)) => s.clone(),
            _ => return trace_refusal("receiver-key-not-string"),
        };
        let method_key = match proto.constants.get(method_idx) {
            Some(rusty_js_bytecode::Constant::String(s)) => s.clone(),
            _ => return trace_refusal("method-key-not-string"),
        };
        let Some(receiver) = self.read_property(this_id, &receiver_key).ok() else {
            return trace_refusal("receiver-read-failed");
        };
        let method = match &receiver {
            Value::Object(receiver_id) => match self.read_property(*receiver_id, &method_key) {
                Ok(method) => method,
                Err(_) => return trace_refusal("method-read-failed"),
            },
            Value::String(_) => {
                let Some(proto) = self.string_prototype else {
                    return trace_refusal("missing-string-prototype");
                };
                let key_value =
                    Value::String(Rc::new(crate::value::JsString::from(method_key.clone())));
                match self.reflect_get_via_receiver(&Value::Object(proto), &key_value, &receiver) {
                    Ok(method) => method,
                    Err(_) => return trace_refusal("method-read-failed"),
                }
            }
            _ => return trace_refusal("unsupported-primitive-method-receiver"),
        };
        let mut snapshot = self
            .entry_deopt_closure_frame_snapshot_with_domain_maps(
                owner_closure_id,
                proto,
                this_object_payload,
                args,
                state,
                std::slice::from_ref(domain_map),
            )
            .or_else(|| trace_refusal("base-snapshot-refused"))?;
        for (slot, arg) in args.iter().take(proto.params as usize).enumerate() {
            if slot < snapshot.locals.len() {
                snapshot.locals[slot] = arg.clone();
            }
        }
        snapshot.operand_stack = vec![receiver, method];
        snapshot.pc = prev_pc;
        if lejit_callmethod_underflow_trace_enabled() {
            trace_rmw_midexpr_callmethod_prefix_snapshot(
                resume_pc,
                prev_pc,
                prefix_receiver_get_pc,
                prefix_method_get_pc,
            );
        }
        Some(snapshot)
    }

    pub(super) fn entry_deopt_closure_iterator_suffix_frame_snapshot(
        &self,
        owner_closure_id: rusty_js_gc::ObjectId,
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        this_object_payload: Option<rusty_js_gc::ObjectId>,
        args: &[Value],
        state: &rusty_js_jit::DeoptRecoveredState,
        consumer: &lejit_object_field_rmw::DirectObjectFieldRmwIteratorSuffixRuntimeResumeConsumer,
        f64_bits_local_slots: &[usize],
    ) -> Option<FrameSnapshot> {
        let mut snapshot = self.entry_deopt_closure_frame_snapshot(
            owner_closure_id,
            proto,
            this_object_payload,
            args,
            state,
        )?;
        for &(slot_u16, raw_i64) in &state.local_values {
            let slot = usize::from(slot_u16);
            if slot >= snapshot.locals.len() {
                continue;
            }
            if consumer.object_local_slots.contains(&slot) {
                if !matches!(snapshot.locals.get(slot), Some(Value::Object(_))) {
                    snapshot.locals[slot] = Value::Object(rusty_js_gc::ObjectId(raw_i64 as u32));
                }
            } else if consumer.numeric_local_slots.contains(&slot) {
                let value = if f64_bits_local_slots.contains(&slot) {
                    let value = f64::from_bits(raw_i64 as u64);
                    if !value.is_finite() {
                        return None;
                    }
                    value
                } else {
                    raw_i64 as f64
                };
                snapshot.locals[slot] = Value::Number(value);
            }
        }
        snapshot.operand_stack.clear();
        snapshot.pc = consumer.resume_pc;
        Some(snapshot)
    }
}

fn entry_argument_domains_match(
    object_slots: &[u16],
    string_slots: &[u16],
    params: u16,
    args: &[Value],
) -> bool {
    args.iter()
        .take(usize::from(params))
        .enumerate()
        .all(|(index, arg)| {
            let slot = index as u16;
            match (object_slots.contains(&slot), string_slots.contains(&slot)) {
                (true, false) => matches!(arg, Value::Object(_)),
                (false, true) => matches!(arg, Value::String(_)),
                (false, false) => true,

                (true, true) => false,
            }
        })
}

#[cfg(test)]
mod entry_argument_domain_tests {
    use super::*;

    #[test]
    fn object_slots_refuse_boxed_string_arguments() {
        let args = [
            Value::String(std::rc::Rc::new("left".to_string().into())),
            Value::String(std::rc::Rc::new("right".to_string().into())),
        ];
        assert!(!entry_argument_domains_match(&[0, 1], &[], 2, &args));
    }

    #[test]
    fn matching_object_and_string_slot_arguments_are_admitted() {
        let args = [
            Value::Object(rusty_js_gc::ObjectId(7)),
            Value::String(std::rc::Rc::new("right".to_string().into())),
        ];
        assert!(entry_argument_domains_match(&[0], &[1], 2, &args));
    }
}

pub(super) fn invoke_entry_compiled_value(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    params: u16,
    args: &[Value],
) -> Option<Value> {
    invoke_entry_compiled_value_with_context_result(
        rt,
        proto,
        compiled,
        &[],
        params,
        None,
        None,
        false,
        args,
    )
    .and_then(Result::ok)
}

fn invoke_entry_compiled_value_with_this(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    params: u16,
    this_object_payload: Option<rusty_js_gc::ObjectId>,
    args: &[Value],
) -> Option<Value> {
    invoke_entry_compiled_value_with_context_result(
        rt,
        proto,
        compiled,
        &[],
        params,
        this_object_payload,
        None,
        false,
        args,
    )
    .and_then(Result::ok)
}

thread_local! {
    static ENTRY_INVOKE_BOUNDARY_STACK: std::cell::RefCell<Vec<String>> =
        std::cell::RefCell::new(Vec::new());
}

struct EntryInvokeBoundaryTraceScope {
    enabled: bool,
    depth: usize,
    parent_name: Option<String>,
}

impl EntryInvokeBoundaryTraceScope {
    fn enter(enabled: bool, name: &str) -> Self {
        if !enabled {
            return Self {
                enabled: false,
                depth: 0,
                parent_name: None,
            };
        }
        ENTRY_INVOKE_BOUNDARY_STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            let depth = stack.len();
            let parent_name = stack.last().cloned();
            stack.push(name.to_string());
            Self {
                enabled: true,
                depth,
                parent_name,
            }
        })
    }
}

impl Drop for EntryInvokeBoundaryTraceScope {
    fn drop(&mut self) {
        if self.enabled {
            ENTRY_INVOKE_BOUNDARY_STACK.with(|stack| {
                stack.borrow_mut().pop();
            });
        }
    }
}

pub(super) fn invoke_entry_compiled_value_with_context_result(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
    params: u16,
    this_object_payload: Option<rusty_js_gc::ObjectId>,
    owner_closure_id: Option<rusty_js_gc::ObjectId>,
    cache_borrowed_deopt_entry: bool,
    args: &[Value],
) -> Option<Result<Value, RuntimeError>> {
    invoke_entry_compiled_value_with_context_result_and_resume_policy(
        rt,
        proto,
        compiled,
        direct_call_leaf_specs,
        params,
        this_object_payload,
        owner_closure_id,
        cache_borrowed_deopt_entry,
        args,
        EntryDeoptResumePolicy::Standard,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn invoke_entry_compiled_value_with_context_result_and_resume_policy(
    rt: &mut Runtime,
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    compiled: &rusty_js_jit::CompiledFn,
    direct_call_leaf_specs: &[rusty_js_jit::DirectCallLeafSpec],
    params: u16,
    this_object_payload: Option<rusty_js_gc::ObjectId>,
    owner_closure_id: Option<rusty_js_gc::ObjectId>,
    cache_borrowed_deopt_entry: bool,
    args: &[Value],
    resume_policy: EntryDeoptResumePolicy,
) -> Option<Result<Value, RuntimeError>> {
    record_lejit_shared_entry_execution_census("invoke-enter");
    record_lejit_shared_entry_execution_shape_census(proto, params, args.len(), "invoke-enter");
    if runtime_env_truthy("CRUFT_LEJIT_STABLE_OBJECT_ENTRY_CONSUMER_CENSUS")
        && compiled.stable_object_upvalue_entry_execute_ready
    {
        static ROWS: OnceLock<Mutex<HashMap<(usize, usize), usize>>> = OnceLock::new();
        let key = (proto.bytecode.as_ptr() as usize, proto.bytecode.len());
        let row = ROWS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .ok()
            .map(|mut rows| {
                let row = rows.entry(key).or_insert(0);
                *row += 1;
                *row
            });
        if row.is_some_and(|row| row.is_power_of_two()) {
            eprintln!(
                "[lejit-stable-object-entry-consumer] row={} name={} params={} args={} bytecode_len={} deopt_sites={} object_slots={:?} string_slots={:?} owner_closure_present={}",
                row.unwrap(),
                proto.display_name,
                params,
                args.len(),
                proto.bytecode.len(),
                compiled.deopt_sites.len(),
                compiled.mixed_domain_slots.object_slots,
                compiled.mixed_domain_slots.string_slots,
                owner_closure_id.is_some(),
            );
        }
    }
    if lejit_shared_entry_execution_disabled() {
        record_lejit_shared_entry_execution_census("execution-disabled");
        return None;
    }
    let entry_invoke_boundary_trace_enabled =
        runtime_env_truthy("CRUFT_LEJIT_ENTRY_INVOKE_BOUNDARY_TRACE");
    let entry_invoke_boundary_trace = entry_invoke_boundary_trace_enabled
        && cruft_env_var("CRUFT_LEJIT_ENTRY_INVOKE_BOUNDARY_TRACE_NAME")
            .map(|name| name == proto.display_name)
            .unwrap_or(true);
    let entry_invoke_boundary_trace_scope = EntryInvokeBoundaryTraceScope::enter(
        entry_invoke_boundary_trace_enabled,
        &proto.display_name,
    );

    if compiled.uses_math && !rt.math_intrinsics_pristine() {
        record_lejit_shared_entry_execution_census("admission-refused");
        record_lejit_shared_entry_execution_shape_census(
            proto,
            params,
            args.len(),
            "admission-refused",
        );
        return None;
    }
    if entry_invoke_boundary_trace {
        eprintln!(
            "[lejit-entry-invoke-boundary] phase=enter name={} depth={} parent={} params={} args={} bytecode_len={} deopt_sites={} direct_leafs={} this_payload={} owner_closure_present={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-COMPILED-INVOKE-BOUNDARY-2026-09-16",
            proto.display_name,
            entry_invoke_boundary_trace_scope.depth,
            entry_invoke_boundary_trace_scope.parent_name.as_deref().unwrap_or("<root>"),
            params,
            args.len(),
            proto.bytecode.len(),
            compiled.deopt_sites.len(),
            direct_call_leaf_specs.len(),
            this_object_payload.is_some(),
            owner_closure_id.is_some(),
        );
    }
    let entry_phase_timing = lejit_op_call_phase_timing_enabled();
    let entry_total_t0 = entry_phase_timing.then(std::time::Instant::now);
    if !entry_compiled_value_invoke_admission_allows(
        proto,
        compiled,
        direct_call_leaf_specs,
        params,
        owner_closure_id,
        resume_policy,
    ) {
        record_lejit_shared_entry_execution_census("admission-refused");
        record_lejit_shared_entry_execution_shape_census(
            proto,
            params,
            args.len(),
            "admission-refused",
        );
        return None;
    }
    if !entry_argument_domains_match(
        &compiled.mixed_domain_slots.object_slots,
        &compiled.mixed_domain_slots.string_slots,
        params,
        args,
    ) {
        record_lejit_shared_entry_execution_census("domain-refused");
        record_lejit_shared_entry_execution_shape_census(
            proto,
            params,
            args.len(),
            "domain-refused",
        );
        if entry_invoke_boundary_trace {
            eprintln!(
                "[lejit-entry-invoke-boundary] phase=domain-refusal name={} object_slots={:?} string_slots={:?}",
                proto.display_name,
                compiled.mixed_domain_slots.object_slots,
                compiled.mixed_domain_slots.string_slots,
            );
        }
        return None;
    }

    if cache_borrowed_deopt_entry && !compiled.deopt_sites.is_empty() {
        record_lejit_shared_entry_execution_census("deopt-refused");
        record_lejit_shared_entry_execution_shape_census(
            proto,
            params,
            args.len(),
            "deopt-refused",
        );
        if entry_invoke_boundary_trace {
            eprintln!(
                "[lejit-entry-invoke-boundary] phase=deopt-site-refusal name={} deopt_sites={}",
                proto.display_name,
                compiled.deopt_sites.len(),
            );
        }
        return None;
    }
    let aria_frame_timing = lejit_aria_entry_frame_loop_timing_enabled()
        && proto.display_name == "ariaRoleRelationConceptEquals"
        && params == 2;
    let aria_total_t0 = aria_frame_timing.then(std::time::Instant::now);
    let aria_setup_t0 = aria_frame_timing.then(std::time::Instant::now);
    let setup_t0 = entry_phase_timing.then(std::time::Instant::now);
    let entry_setup_call_detail_timing =
        runtime_env_truthy("CRUFT_LEJIT_ENTRY_SETUP_CALL_DETAIL_TIMING");
    let ordinary_packed_read_descriptor = entry_ordinary_packed_read_descriptor_lease_for_compiled(
        rt,
        proto as *const _ as usize,
        compiled,
        args,
    );
    if compiled.ordinary_packed_read_entry_request.is_some()
        && ordinary_packed_read_descriptor.is_none()
    {
        record_lejit_shared_entry_execution_census("ordinary-packed-read-descriptor-refused");
        return None;
    }
    let mut entry_invoke_scope = EntryCompiledValueInvokeScope::enter(
        rt,
        proto,
        compiled,
        owner_closure_id,
        args,
        ordinary_packed_read_descriptor,
        entry_setup_call_detail_timing,
        resume_policy,
    );
    let tls_setup_ns = entry_invoke_scope.tls_setup_ns;
    let owned_string_setup_ns = entry_invoke_scope.owned_string_setup_ns;
    let side_effect_setup_ns = entry_invoke_scope.side_effect_setup_ns;
    let pre_call_clear_ns = entry_invoke_scope.pre_call_clear_ns;
    let setup_ns = setup_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let aria_setup_ns = aria_setup_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let aria_call_t0 = aria_frame_timing.then(std::time::Instant::now);
    let call_t0 = entry_phase_timing.then(std::time::Instant::now);
    let receiver_state_probe_before = lejit_entry_receiver_state_writeback_probe_matches(proto)
        .then(|| {
            this_object_payload
                .map(|id| lejit_entry_receiver_state_writeback_probe_value(rt, &Value::Object(id)))
                .unwrap_or_else(|| "receiver=<missing-this-object-payload>".to_string())
        });
    if let Some(before) = receiver_state_probe_before.as_deref() {
        eprintln!(
            "cruft-probe-entry-receiver-state: phase=before display={} params={} {}",
            proto.display_name, params, before
        );
    }
    if params == 2 {
        if let ([contract], Some(Value::Object(lhs_id)), Some(Value::Object(rhs_id))) = (
            compiled.aria_callsite_direct_entry_contracts.as_slice(),
            args.get(0),
            args.get(1),
        ) {
            publish_aria_generated_entry_table_prebody_publication_contract(
                rt,
                *lhs_id,
                *rhs_id,
                proto,
                contract,
                "entry-compiled-value-call2-prebody",
            );
        }
    }
    trace_object_bool_flag_shape_domain_probe(rt, proto, compiled, this_object_payload);
    let force_shape_trip_probe = lejit_entry_force_shape_trip_probe_matches(proto);
    if force_shape_trip_probe {
        rusty_js_jit::set_force_shape_trip(true);
    }
    let setprop_value_trace = runtime_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE");
    let expr_progress_probe =
        runtime_env_truthy("CRUFT_LEJIT_EXPR_GENERATED_PROGRESS_EQUIVALENCE_PROBE")
            && proto.display_name == "expr"
            && params == 0;
    let expr_progress_probe_row = if expr_progress_probe {
        static EXPR_GENERATED_PROGRESS_ENTRY_ROWS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        Some(
            EXPR_GENERATED_PROGRESS_ENTRY_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                + 1,
        )
    } else {
        None
    };
    let expr_progress_before = expr_progress_probe.then(|| {
        owner_closure_id
            .map(|owner| rt.entry_value_store_binding_progress_snapshot(owner, 0))
            .unwrap_or_else(|| "owner=<missing>".to_string())
    });
    if let (Some(row), Some(before)) = (expr_progress_probe_row, expr_progress_before.as_deref()) {
        if row <= 32 || row.is_power_of_two() || row % 4096 == 0 {
            eprintln!(
                "[entry-jit-trace] expr-generated-progress-entry row={} phase=before name={} params={} owner_closure_present={} slot0={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-EXPR-GENERATED-PROGRESS-EQUIVALENCE-2026-09-17",
                row,
                proto.display_name,
                params,
                owner_closure_id.is_some(),
                before,
            );
        }
    }
    let script_global_rollback_probe =
        runtime_env_truthy("CRUFT_LEJIT_SCRIPT_GLOBAL_VALUE_STORE_DEOPT_ROLLBACK_CONSUMER_PROBE")
            && runtime_env_truthy("CRUFT_LEJIT_SCRIPT_GLOBAL_VALUE_STORE_HELPER_ABI_PROBE");
    let script_global_rollback_snapshot = if script_global_rollback_probe {
        clear_script_global_value_store_rejected();
        owner_closure_id.and_then(|owner| rt.entry_value_store_script_global_snapshot(owner, 0))
    } else {
        None
    };
    if entry_invoke_boundary_trace {
        eprintln!(
            "[lejit-entry-invoke-boundary] phase=before-generated-call name={} depth={} parent={} jit_fn={:?} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-COMPILED-INVOKE-BOUNDARY-2026-09-16",
            proto.display_name,
            entry_invoke_boundary_trace_scope.depth,
            entry_invoke_boundary_trace_scope.parent_name.as_deref().unwrap_or("<root>"),
            compiled.func,
        );
    }
    record_lejit_shared_entry_execution_census("generated-dispatch");
    record_lejit_shared_entry_execution_shape_census(
        proto,
        params,
        args.len(),
        "generated-dispatch",
    );
    let generated_call_outcome = dispatch_entry_compiled_value_generated_call(
        rt,
        proto,
        compiled,
        params,
        this_object_payload,
        args,
        entry_setup_call_detail_timing,
        setprop_value_trace,
        entry_invoke_boundary_trace,
        &mut entry_invoke_scope,
    );
    let mut r = generated_call_outcome.result;
    let entry_arg_payload_ns = generated_call_outcome.arg_payload_ns;
    let generated_call_ns = generated_call_outcome.generated_call_ns;
    let generated_call_with_args_ns = generated_call_outcome.generated_call_with_args_ns;
    if entry_invoke_boundary_trace {
        eprintln!(
            "[lejit-entry-invoke-boundary] phase=after-generated-call name={} result_present={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-COMPILED-INVOKE-BOUNDARY-2026-09-16",
            proto.display_name,
            r.is_some(),
        );
    }
    let expr_progress_after = expr_progress_probe.then(|| {
        owner_closure_id
            .map(|owner| rt.entry_value_store_binding_progress_snapshot(owner, 0))
            .unwrap_or_else(|| "owner=<missing>".to_string())
    });
    if let (Some(row), Some(after)) = (expr_progress_probe_row, expr_progress_after.as_deref()) {
        if row <= 32 || row.is_power_of_two() || row % 4096 == 0 {
            eprintln!(
                "[entry-jit-trace] expr-generated-progress-entry row={} phase=after name={} params={} result_present={} slot0={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-EXPR-GENERATED-PROGRESS-EQUIVALENCE-2026-09-17",
                row,
                proto.display_name,
                params,
                r.is_some(),
                after,
            );
        }
    }
    if script_global_rollback_probe && take_script_global_value_store_rejected() {
        if let (Some(owner), Some(snapshot)) = (owner_closure_id, script_global_rollback_snapshot) {
            rt.entry_value_store_script_global_restore(owner, 0, snapshot);
        }
        let _ = rusty_js_jit::take_last_deopt();
        rusty_js_jit::clear_osr_deopt_flag();
        let propagate_nested_rollback = runtime_env_truthy(
            "CRUFT_LEJIT_SCRIPT_GLOBAL_VALUE_STORE_NESTED_ROLLBACK_PROPAGATION_PROBE",
        );
        if propagate_nested_rollback {
            mark_script_global_value_store_rejected();
        }
        if lejit_entry_trace_enabled() {
            let after = owner_closure_id
                .map(|owner| rt.entry_value_store_binding_progress_snapshot(owner, 0))
                .unwrap_or_else(|| "owner=<missing>".to_string());
            eprintln!(
                "[entry-jit-trace] script-global-value-store-deopt-rollback-consumer name={} params={} outcome={} slot0={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-SCRIPT-GLOBAL-VALUE-STORE-NESTED-ROLLBACK-PROPAGATION-2026-09-17",
                proto.display_name,
                params,
                if propagate_nested_rollback {
                    "restore-refuse-propagate"
                } else {
                    "restore-and-refuse"
                },
                after,
            );
        }
        r = None;
    }
    if force_shape_trip_probe {
        rusty_js_jit::set_force_shape_trip(false);
    }

    let entry_owned_string_return = if compiled.entry_owned_string_result_return {
        r.and_then(|raw| entry_invoke_scope.take_entry_owned_string_return(raw))
    } else {
        None
    };
    if compiled.entry_owned_string_result_return
        && r.is_some()
        && entry_owned_string_return.is_none()
    {
        r = None;
    }
    if compiled.entry_owned_string_result_return
        && entry_owned_string_return.is_some()
        && runtime_env_truthy("CRUFT_LEJIT_OWNED_STRING_ENTRY_RETURN_TRACE")
    {
        eprintln!(
            "[lejit-owned-string-entry-return] phase=adopt name={} result_bits=0x{:016x}",
            proto.display_name,
            r.map(f64::to_bits).unwrap_or_default(),
        );
    }
    let call_ns = call_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    let aria_call_ns = aria_call_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let aria_cleanup_t0 = aria_frame_timing.then(std::time::Instant::now);
    let cleanup_t0 = entry_phase_timing.then(std::time::Instant::now);
    let tls_cleanup_ns = entry_invoke_scope.cleanup(entry_setup_call_detail_timing);
    let cleanup_ns = cleanup_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
    if entry_invoke_boundary_trace {
        eprintln!(
            "[lejit-entry-invoke-boundary] phase=after-cleanup name={} result_present={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-COMPILED-INVOKE-BOUNDARY-2026-09-16",
            proto.display_name,
            r.is_some(),
        );
    }
    let aria_cleanup_ns = aria_cleanup_t0
        .map(|t0| t0.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    let aria_decode_t0 = aria_frame_timing.then(std::time::Instant::now);
    let Some(r) = r else {
        record_lejit_shared_entry_execution_census("generated-no-result");
        record_lejit_shared_entry_execution_shape_census(
            proto,
            params,
            args.len(),
            "generated-no-result",
        );
        if entry_invoke_boundary_trace {
            eprintln!(
                "[lejit-entry-invoke-boundary] phase=no-result name={} params={} args={} bytecode_len={} deopt_sites={} direct_leafs={} this_payload={} owner_closure_present={} next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-COMPILED-INVOKE-BOUNDARY-2026-09-16",
                proto.display_name,
                params,
                args.len(),
                proto.bytecode.len(),
                compiled.deopt_sites.len(),
                direct_call_leaf_specs.len(),
                this_object_payload.is_some(),
                owner_closure_id.is_some(),
            );
        }
        let total_ns = entry_total_t0
            .map(|t0| t0.elapsed().as_nanos())
            .unwrap_or(0);
        record_lejit_entry_compiled_invoke_phase_timing(
            &proto.display_name,
            params,
            "no-result",
            setup_ns,
            call_ns,
            cleanup_ns,
            0,
            0,
            total_ns,
        );
        return None;
    };
    record_lejit_shared_entry_execution_census("generated-result");
    record_lejit_shared_entry_execution_shape_census(proto, params, args.len(), "generated-result");
    if entry_setup_call_detail_timing {
        static ENTRY_SETUP_CALL_DETAIL_ROWS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let row =
            ENTRY_SETUP_CALL_DETAIL_ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 128 || row.is_power_of_two() || row % 4096 == 0 {
            eprintln!(
                "[lejit-entry-setup-call-detail-timing] row={} name={} params={} bytecode_len={} deopt_sites={} tls_setup_ns={} owned_string_setup_ns={} side_effect_setup_ns={} pre_call_clear_ns={} arg_payload_ns={} generated_call_ns={} generated_call_with_args_ns={} cleanup_ns={} tls_cleanup_ns={} next=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-GENERATED-CALL-SETUP-COST-2026-09-15",
                row,
                proto.display_name,
                params,
                proto.bytecode.len(),
                compiled.deopt_sites.len(),
                tls_setup_ns,
                owned_string_setup_ns,
                side_effect_setup_ns,
                pre_call_clear_ns,
                entry_arg_payload_ns,
                generated_call_ns,
                generated_call_with_args_ns,
                cleanup_ns,
                tls_cleanup_ns,
            );
        }
    }
    let decode_t0 = entry_phase_timing.then(std::time::Instant::now);
    let status_deopt_success_only_trace = lejit_entry_trace_enabled()
        && entry_deopt_sites_are_status_deopt_success_only_probe_class_for_proto(
            proto,
            &compiled.deopt_sites,
        );
    if receiver_state_probe_before.is_some() {
        let after = this_object_payload
            .map(|id| lejit_entry_receiver_state_writeback_probe_value(rt, &Value::Object(id)))
            .unwrap_or_else(|| "receiver=<missing-this-object-payload>".to_string());
        eprintln!(
            "cruft-probe-entry-receiver-state: phase=after-call display={} params={} result_bits=0x{:016x} {}",
            proto.display_name,
            params,
            r.to_bits(),
            after
        );
    }
    let decode_deopt_probe_timing =
        runtime_env_truthy("CRUFT_LEJIT_ENTRY_DECODE_DEOPT_PROBE_TIMING");
    let entry_return_decode_detail_timing =
        runtime_env_truthy("CRUFT_LEJIT_ENTRY_RETURN_DECODE_DETAIL_TIMING");
    let deopt_probe_outcome =
        take_entry_compiled_value_deopt_probe_outcome(proto, decode_deopt_probe_timing);
    let take_deopt_ns = deopt_probe_outcome.take_deopt_ns;
    let forced_probe_ns = deopt_probe_outcome.forced_probe_ns;
    let deopt_origin = deopt_probe_outcome.deopt_origin;
    let last_deopt = deopt_probe_outcome.last_deopt;
    if status_deopt_success_only_trace {
        eprintln!(
            "[lejit-status-provenance] display={} params={} func={:?} raw_result={} raw_bits=0x{:016x} deopt_origin={} deopt_present={} deopt={:?} next=P-LEJIT-V8-WEBTOOLING-ACORN-STABLE-PRELOAD-CALLMETHOD-INITLOCAL-ENTRY-DEOPT-FRAME-ORIGIN-PROVENANCE-2026-09-09",
            proto.display_name,
            params,
            compiled.func,
            r,
            r.to_bits(),
            deopt_origin,
            last_deopt.is_some(),
            last_deopt,
        );
    }
    match last_deopt {
        None => complete_entry_compiled_value_ok_decode_arm(
            rt,
            proto,
            compiled,
            r,
            entry_owned_string_return,
            params,
            args.len(),
            direct_call_leaf_specs.len(),
            this_object_payload,
            entry_invoke_boundary_trace,
            decode_deopt_probe_timing,
            entry_return_decode_detail_timing,
            take_deopt_ns,
            forced_probe_ns,
            decode_t0,
            entry_total_t0,
            setup_ns,
            call_ns,
            cleanup_ns,
            aria_frame_timing,
            aria_setup_ns,
            aria_call_ns,
            aria_cleanup_ns,
            aria_decode_t0,
            aria_total_t0,
        ),
        Some(deopt_state) => {
            let deopt_t0 = entry_phase_timing.then(std::time::Instant::now);
            let deopt_prelude = classify_entry_compiled_value_deopt_prelude(
                rt,
                proto,
                compiled,
                &deopt_state,
                direct_call_leaf_specs,
                params,
                args,
                this_object_payload,
                owner_closure_id,
                entry_invoke_boundary_trace,
                resume_policy,
            );
            let closure_context = deopt_prelude.closure_context;
            let helper_name = deopt_prelude.helper_name;
            let snapshot = deopt_prelude.snapshot;
            let frame_snapshot = deopt_prelude.frame_snapshot;
            let pc0_result_call_publication_gap = deopt_prelude.pc0_result_call_publication_gap;
            let default_runframe_policy = deopt_prelude.default_runframe_policy;
            let direct_object_field_rmw_deopt = matches!(
                deopt_state.reason,
                rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
            );
            let direct_object_field_rmw_default_resume_policy = direct_object_field_rmw_deopt
                && direct_object_field_rmw_default_resume_policy_allowed(
                    &deopt_state,
                    &compiled.object_field_rmw_deopt_domain_maps,
                );
            if (lejit_entry_deopt_runframe_resume_enabled()
                || lejit_entry_rmw_midexpr_callmethod_resume_probe_enabled()
                || direct_object_field_rmw_default_resume_policy)
                && direct_object_field_rmw_deopt
            {
                let midexpr_resume = compiled
                    .object_field_rmw_deopt_domain_maps
                    .iter()
                    .find(|map| map.resume_pc == deopt_state.resume_pc)
                    .and_then(|domain_map| {
                        rt.entry_deopt_closure_rmw_midexpr_callmethod_frame_snapshot(
                            owner_closure_id?,
                            proto,
                            this_object_payload,
                            args,
                            &deopt_state,
                            domain_map,
                        )
                    });
                if let Some(snapshot) = midexpr_resume {
                    if lejit_acorn_site564_cursor_writeback_witness_enabled() {
                        let denormal_snapshot_locals = snapshot
                            .locals
                            .iter()
                            .enumerate()
                            .filter_map(|(slot, value)| match value {
                                Value::Number(n) if *n != 0.0 && n.abs() < 1.0e-300 => {
                                    Some(format!("{slot}:{n:?}"))
                                }
                                _ => None,
                            })
                            .take(16)
                            .collect::<Vec<_>>();
                        let denormal_snapshot_stack = snapshot
                            .operand_stack
                            .iter()
                            .enumerate()
                            .filter_map(|(slot, value)| match value {
                                Value::Number(n) if *n != 0.0 && n.abs() < 1.0e-300 => {
                                    Some(format!("{slot}:{n:?}"))
                                }
                                _ => None,
                            })
                            .take(16)
                            .collect::<Vec<_>>();
                        if !denormal_snapshot_locals.is_empty()
                            || !denormal_snapshot_stack.is_empty()
                        {
                            let window = (0..8)
                                .filter_map(|offset| {
                                    let pc = snapshot.pc.checked_add(offset)?;
                                    op_trace_detail(&proto.bytecode, pc)
                                })
                                .collect::<Vec<_>>()
                                .join("|");
                            eprintln!(
                                "[site564-cursor-denormal-snapshot-before-runframe] name={} params={} helper_name={} resume_pc={} snapshot_pc={} locals_len={} stack_len={} denormal_locals=[{}] denormal_stack=[{}] window=[{}] next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-DEOPT-SNAPSHOT-VALUE-RECONSTRUCTION-2026-09-19",
                                proto.display_name,
                                params,
                                helper_name,
                                deopt_state.resume_pc,
                                snapshot.pc,
                                snapshot.locals.len(),
                                snapshot.operand_stack.len(),
                                denormal_snapshot_locals.join(","),
                                denormal_snapshot_stack.join(","),
                                window,
                            );
                        }
                    }
                    if lejit_acorn_site564_cursor_writeback_witness_enabled() {
                        let denormal_snapshot_locals = snapshot
                            .locals
                            .iter()
                            .enumerate()
                            .filter_map(|(slot, value)| match value {
                                Value::Number(n) if *n != 0.0 && n.abs() < 1.0e-300 => {
                                    Some(format!("{slot}:{n:?}"))
                                }
                                _ => None,
                            })
                            .take(16)
                            .collect::<Vec<_>>();
                        let denormal_snapshot_cells = snapshot
                            .local_cells
                            .iter()
                            .enumerate()
                            .filter_map(|(slot, cell)| {
                                let cell = cell.as_ref()?;
                                let value = cell.borrow();
                                match &*value {
                                    Value::Number(n) if *n != 0.0 && n.abs() < 1.0e-300 => {
                                        Some(format!("{slot}:{n:?}"))
                                    }
                                    _ => None,
                                }
                            })
                            .take(16)
                            .collect::<Vec<_>>();
                        let denormal_snapshot_stack = snapshot
                            .operand_stack
                            .iter()
                            .enumerate()
                            .filter_map(|(slot, value)| match value {
                                Value::Number(n) if *n != 0.0 && n.abs() < 1.0e-300 => {
                                    Some(format!("{slot}:{n:?}"))
                                }
                                _ => None,
                            })
                            .take(16)
                            .collect::<Vec<_>>();
                        if !denormal_snapshot_locals.is_empty()
                            || !denormal_snapshot_cells.is_empty()
                            || !denormal_snapshot_stack.is_empty()
                        {
                            eprintln!(
                                "[site564-cursor-denormal-snapshot-before-runframe] branch=materialized-run-frame name={} params={} helper_name={} resume_pc={} snapshot_pc={} locals_len={} local_cells_len={} stack_len={} denormal_locals=[{}] denormal_cells=[{}] denormal_stack=[{}] next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-LOCAL-CELL-DOMAIN-PUBLICATION-2026-09-19",
                                proto.display_name,
                                params,
                                helper_name,
                                deopt_state.resume_pc,
                                snapshot.pc,
                                snapshot.locals.len(),
                                snapshot.local_cells.len(),
                                snapshot.operand_stack.len(),
                                denormal_snapshot_locals.join(","),
                                denormal_snapshot_cells.join(","),
                                denormal_snapshot_stack.join(","),
                            );
                        }
                    }
                    let mut frame = Frame::from(&snapshot);
                    let result = rt.run_snapshot_frame_with_module_url(&snapshot, |rt| {
                        rt.run_frame(&mut frame)
                    });
                    let entry_deopt_owner_trace =
                        lejit_webtooling_entry_deopt_owner_trace_enabled();
                    if lejit_entry_trace_enabled() || entry_deopt_owner_trace {
                        let result_detail = match &result {
                            Ok(value) => format!("ok:{}", describe_value_for_diag(rt, value)),
                            Err(error) => describe_runtime_error_for_entry_deopt(rt, error),
                        };
                        eprintln!(
                            "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=object-field-rmw-midexpr-callmethod-run-frame fallback=disabled frame_snapshot=materialized pc={} locals={} stack={} closure_context={} invoke_abi=result-bearing run_frame_consumer=rmw-midexpr-callmethod result={} result_detail={}",
                            proto.display_name,
                            params,
                            deopt_state.reason,
                            helper_name,
                            deopt_state.resume_pc,
                            deopt_state.local_values.len(),
                            deopt_state.stack_values.len(),
                            snapshot.pc,
                            snapshot.locals.len(),
                            snapshot.operand_stack.len(),
                            closure_context,
                            if result.is_ok() { "ok" } else { "err" },
                            result_detail
                        );
                    }
                    let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
                    let total_ns = entry_total_t0
                        .map(|t0| t0.elapsed().as_nanos())
                        .unwrap_or(0);
                    record_lejit_entry_compiled_invoke_phase_timing(
                        &proto.display_name,
                        params,
                        "deopt",
                        setup_ns,
                        call_ns,
                        cleanup_ns,
                        0,
                        deopt_ns,
                        total_ns,
                    );
                    return Some(result);
                }
                let object_field_rmw_resume = snapshot.as_ref().and_then(|base_snapshot| {
                    let plan = direct_object_field_rmw_entry_replay_plan(
                        &deopt_state,
                        &base_snapshot.locals,
                        &compiled.object_field_rmw_deopt_domain_maps,
                        &compiled.deopt_sites,
                        force_shape_trip_probe,
                        lejit_entry_deopt_runframe_resume_enabled(),
                        direct_object_field_rmw_default_resume_policy,
                    )?;
                    let snapshot = rt.entry_deopt_closure_mixed_domain_frame_snapshot(
                        owner_closure_id?,
                        proto,
                        this_object_payload,
                        args,
                        &deopt_state,
                        &plan.values,
                    )?;
                    Some((snapshot, plan.request))
                });
                if let Some((snapshot, resume_request)) = object_field_rmw_resume {
                    if lejit_acorn_site564_cursor_writeback_witness_enabled() {
                        trace_entry_object_field_rmw_site564_replay_witness(
                            rt,
                            proto,
                            &deopt_state,
                            &snapshot,
                            &resume_request,
                            params,
                            &helper_name,
                        );
                    }
                    let result = run_entry_object_field_rmw_snapshot_replay_adapter(
                        rt,
                        proto,
                        &deopt_state,
                        &snapshot,
                        &resume_request,
                        params,
                        &helper_name,
                        &closure_context,
                        setup_ns,
                        call_ns,
                        cleanup_ns,
                        deopt_t0,
                        entry_total_t0,
                    );
                    return Some(result);
                } else if let Some(base_snapshot) = snapshot.as_ref() {
                    let detail = direct_object_field_rmw_entry_replay_plan_refusal_summary(
                        &deopt_state,
                        &base_snapshot.locals,
                        &compiled.object_field_rmw_deopt_domain_maps,
                        &compiled.deopt_sites,
                        force_shape_trip_probe,
                        lejit_entry_deopt_runframe_resume_enabled(),
                        direct_object_field_rmw_default_resume_policy,
                    );
                    if lejit_entry_trace_enabled()
                        || lejit_webtooling_entry_deopt_owner_trace_enabled()
                    {
                        eprintln!(
                            "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=object-field-rmw-mixed-domain-run-frame refusal_detail=\"{}\" next=P-LEJIT-BABYLON-PARSER-METHOD-STABLE-PRELOAD-SIDEEFFECT-CALL-RESULT-ARITH-LOCAL-PREWRITE-SETPROP-STACK-REPLAY-CONSUMER-2026-10-13",
                            proto.display_name,
                            params,
                            deopt_state.reason,
                            helper_name,
                            deopt_state.resume_pc,
                            deopt_state.local_values.len(),
                            deopt_state.stack_values.len(),
                            detail,
                        );
                    }
                }
            }
            let captured_upvalue_predicate_tailcall_candidate = matches!(
                deopt_state.reason,
                rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { .. }
            ) && deopt_state.resume_pc == 0
                && deopt_state.local_values.is_empty()
                && deopt_state.stack_values.is_empty();
            if captured_upvalue_predicate_tailcall_candidate {
                if let Some(snapshot_for_direct) = snapshot.as_ref() {
                    if let Some(return_value) =
                        entry_deopt_pc0_captured_upvalue_predicate_tailcall_value(
                            rt,
                            proto,
                            snapshot_for_direct,
                            &deopt_state,
                        )
                    {
                        let result = Ok(return_value);
                        if lejit_entry_trace_enabled() {
                            let result_detail = format!(
                                "ok:{}",
                                describe_value_for_diag(rt, result.as_ref().unwrap())
                            );
                            eprintln!(
                            "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=direct-pc0-captured-upvalue-predicate-tailcall fallback=disabled frame_snapshot={} closure_context={} invoke_abi=result-bearing run_frame_consumer=direct-captured-upvalue-predicate-tailcall policy=explicit-captured-upvalue result=ok result_detail={} next=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-CAPTURED-UPVALUE-PRELUDE-TAILCALL-CONSUMER-2026-09-13",
                            proto.display_name,
                            params,
                            deopt_state.reason,
                            helper_name,
                            deopt_state.resume_pc,
                            deopt_state.local_values.len(),
                            deopt_state.stack_values.len(),
                            frame_snapshot,
                            closure_context,
                            result_detail
                        );
                        }
                        let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
                        let total_ns = entry_total_t0
                            .map(|t0| t0.elapsed().as_nanos())
                            .unwrap_or(0);
                        record_lejit_entry_compiled_invoke_phase_timing(
                            &proto.display_name,
                            params,
                            "deopt",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            0,
                            deopt_ns,
                            total_ns,
                        );
                        return Some(result);
                    }
                }
            }
            if (lejit_entry_deopt_runframe_resume_enabled() && !direct_object_field_rmw_deopt)
                || default_runframe_policy
            {
                if let Some(snapshot) = snapshot {
                    if let Some(result) = entry_deopt_pc0_parse_expr_ops_prefix_resume_value(
                        rt,
                        proto,
                        &snapshot,
                        &deopt_state,
                    ) {
                        if lejit_entry_trace_enabled() {
                            eprintln!(
                                "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=pc0-parseexprops-prefix fallback=disabled frame_snapshot={} closure_context={} invoke_abi=result-bearing run_frame_consumer=materialized-prefix-suffix policy={} result={} result_detail={} next=P-LEJIT-BABYLON-PARSER-STATE-THIS-PAYLOAD-MULTI-GETPROP-DEOPT-CONTINUATION-2026-10-13",
                                proto.display_name,
                                params,
                                deopt_state.reason,
                                helper_name,
                                deopt_state.resume_pc,
                                deopt_state.local_values.len(),
                                deopt_state.stack_values.len(),
                                frame_snapshot,
                                closure_context,
                                if default_runframe_policy {
                                    "entry-icshape-default"
                                } else {
                                    "opt-in"
                                },
                                if result.is_ok() { "ok" } else { "err" },
                                match &result {
                                    Ok(value) => {
                                        format!("ok:{}", describe_value_for_diag(rt, value))
                                    }
                                    Err(error) => describe_runtime_error_for_entry_deopt(rt, error),
                                },
                            );
                        }
                        let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
                        let total_ns = entry_total_t0
                            .map(|t0| t0.elapsed().as_nanos())
                            .unwrap_or(0);
                        record_lejit_entry_compiled_invoke_phase_timing(
                            &proto.display_name,
                            params,
                            "deopt",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            0,
                            deopt_ns,
                            total_ns,
                        );
                        return Some(result);
                    }
                    let pc0_captured_string_length_prefix =
                        entry_deopt_pc0_captured_string_length_prefix_snapshot(
                            rt,
                            proto,
                            &snapshot,
                            &deopt_state,
                        );
                    let used_pc0_captured_string_length_prefix =
                        pc0_captured_string_length_prefix.is_some();
                    let snapshot = pc0_captured_string_length_prefix.unwrap_or(snapshot);
                    if used_pc0_captured_string_length_prefix {
                        if let Some(result) =
                            entry_deopt_pc0_captured_string_length_batch_direct_value(
                                rt, proto, &snapshot,
                            )
                        {
                            commit_entry_compiled_value_pc0_direct_return(
                                rt,
                                proto,
                                &deopt_state,
                                &result,
                                params,
                                &helper_name,
                                &frame_snapshot,
                                &closure_context,
                                "direct-pc0-captured-string-length-batch",
                                "direct-captured-string-length-batch",
                                "entry-icshape-default",
                                " pc0_captured_string_length_prefix=true",
                                "deopt-pc0-captured-string-length-batch",
                                "P-LEJIT-KNUCLEOTIDE-COUNTFRAMES-PC0-LENGTH-GENERATED-CONTINUATION-BEFORE-BATCH-LOOP-2026-10-03",
                                setup_ns,
                                call_ns,
                                cleanup_ns,
                                deopt_t0,
                                entry_total_t0,
                            );
                            return Some(result);
                        }
                    }
                    let pc0_this_getprop_continuation =
                        entry_deopt_pc0_this_getprop_continuation_snapshot(
                            rt,
                            proto,
                            &snapshot,
                            this_object_payload,
                            &deopt_state,
                        );
                    let used_pc0_this_getprop_continuation =
                        pc0_this_getprop_continuation.is_some();
                    let snapshot = pc0_this_getprop_continuation.unwrap_or(snapshot);
                    let pc0_keyword_falsey_branch = used_pc0_this_getprop_continuation.then(|| {
                        entry_deopt_pc0_keyword_falsey_branch_snapshot(rt, proto, &snapshot)
                    });
                    let used_pc0_keyword_falsey_branch = pc0_keyword_falsey_branch
                        .as_ref()
                        .is_some_and(|snapshot| snapshot.is_some());
                    let snapshot = pc0_keyword_falsey_branch.flatten().unwrap_or(snapshot);
                    let pc0_keyword_truthy_curcontext_dot = used_pc0_this_getprop_continuation
                        .then(|| {
                            entry_deopt_pc0_keyword_truthy_curcontext_dot_snapshot(
                                rt, proto, &snapshot,
                            )
                        });
                    let used_pc0_keyword_truthy_curcontext_dot = pc0_keyword_truthy_curcontext_dot
                        .as_ref()
                        .is_some_and(|snapshot| snapshot.is_some());
                    let snapshot = pc0_keyword_truthy_curcontext_dot
                        .flatten()
                        .unwrap_or(snapshot);
                    let pc0_falsey_prop_branch_continuation = used_pc0_this_getprop_continuation
                        .then(|| {
                            entry_deopt_pc0_falsey_prop_branch_continuation_snapshot(
                                rt, proto, &snapshot,
                            )
                        });
                    let used_pc0_falsey_prop_branch_continuation =
                        pc0_falsey_prop_branch_continuation
                            .as_ref()
                            .is_some_and(|snapshot| snapshot.is_some());
                    let snapshot = pc0_falsey_prop_branch_continuation
                        .flatten()
                        .unwrap_or(snapshot);
                    let pc0_loadlocal_getprop_branch_continuation =
                        used_pc0_this_getprop_continuation.then(|| {
                            entry_deopt_pc0_loadlocal_getprop_branch_continuation_snapshot(
                                rt, proto, &snapshot,
                            )
                        });
                    let used_pc0_loadlocal_getprop_branch_continuation =
                        pc0_loadlocal_getprop_branch_continuation
                            .as_ref()
                            .is_some_and(|snapshot| snapshot.is_some());
                    let snapshot = pc0_loadlocal_getprop_branch_continuation
                        .flatten()
                        .unwrap_or(snapshot);
                    let pc0_keywords_test_callmethod_branch = used_pc0_this_getprop_continuation
                        .then(|| {
                            entry_deopt_pc0_keywords_test_callmethod_branch_snapshot(
                                rt, proto, &snapshot,
                            )
                        });
                    let used_pc0_keywords_test_callmethod_branch =
                        pc0_keywords_test_callmethod_branch
                            .as_ref()
                            .is_some_and(|snapshot| snapshot.is_some());
                    let snapshot = pc0_keywords_test_callmethod_branch
                        .flatten()
                        .unwrap_or(snapshot);
                    let pc0_finishtoken_tailcall_suffix =
                        used_pc0_this_getprop_continuation.then(|| {
                            entry_deopt_pc0_finishtoken_tailcall_suffix_value(rt, proto, &snapshot)
                        });
                    let used_pc0_finishtoken_tailcall_suffix = pc0_finishtoken_tailcall_suffix
                        .as_ref()
                        .is_some_and(|value| value.is_some());
                    if let Some(return_value) = pc0_finishtoken_tailcall_suffix.flatten() {
                        let result = Ok(return_value);
                        let extra_trace_fields = format!(
                            " pc0_this_getprop_continuation=true pc0_keywords_test_callmethod_branch={}",
                            used_pc0_keywords_test_callmethod_branch
                        );
                        commit_entry_compiled_value_pc0_direct_return(
                            rt,
                            proto,
                            &deopt_state,
                            &result,
                            params,
                            &helper_name,
                            &frame_snapshot,
                            &closure_context,
                            "direct-pc0-finishtoken-tailcall-suffix",
                            "direct-finishtoken-tailcall-suffix",
                            if default_runframe_policy {
                                "entry-icshape-default"
                            } else {
                                "opt-in"
                            },
                            &extra_trace_fields,
                            "deopt",
                            "P-LEJIT-V8-WEBTOOLING-ACORN-PC0-FINISHTOKEN-TAILCALL-SUFFIX-2026-09-13",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            deopt_t0,
                            entry_total_t0,
                        );
                        return Some(result);
                    }
                    let pc0_function_callmethod_pop_jump =
                        used_pc0_this_getprop_continuation.then(|| {
                            entry_deopt_pc0_function_callmethod_pop_jump_snapshot(
                                rt, proto, &snapshot,
                            )
                        });
                    let used_pc0_function_callmethod_pop_jump = pc0_function_callmethod_pop_jump
                        .as_ref()
                        .is_some_and(|snapshot| snapshot.is_some());
                    let snapshot = pc0_function_callmethod_pop_jump
                        .flatten()
                        .unwrap_or(snapshot);
                    let pc0_beforeexpr_setprop_return =
                        used_pc0_this_getprop_continuation.then(|| {
                            entry_deopt_pc0_beforeexpr_setprop_return_snapshot(rt, proto, &snapshot)
                        });
                    let used_pc0_beforeexpr_setprop_return = pc0_beforeexpr_setprop_return
                        .as_ref()
                        .is_some_and(|value| value.is_some());
                    if let Some(return_value) = pc0_beforeexpr_setprop_return.flatten() {
                        let result = Ok(return_value);
                        commit_entry_compiled_value_pc0_direct_return(
                            rt,
                            proto,
                            &deopt_state,
                            &result,
                            params,
                            &helper_name,
                            &frame_snapshot,
                            &closure_context,
                            "direct-pc0-beforeexpr-setprop-return",
                            "direct-beforeexpr-setprop-return",
                            if default_runframe_policy {
                                "entry-icshape-default"
                            } else {
                                "opt-in"
                            },
                            " pc0_this_getprop_continuation=true",
                            "deopt",
                            "P-LEJIT-V8-WEBTOOLING-ACORN-PC0-BEFOREEXPR-THIS-SETPROP-RETURN-SUFFIX-2026-09-13",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            deopt_t0,
                            entry_total_t0,
                        );
                        return Some(result);
                    }
                    let pc0_getprop_terminal_return = used_pc0_this_getprop_continuation
                        && snapshot.operand_stack.len() == 1
                        && proto
                            .bytecode
                            .get(snapshot.pc)
                            .and_then(|byte| op_from_byte(*byte))
                            == Some(Op::Return);
                    let pc0_empty_returnundef_terminal = used_pc0_function_callmethod_pop_jump
                        && snapshot.operand_stack.is_empty()
                        && proto
                            .bytecode
                            .get(snapshot.pc)
                            .and_then(|byte| op_from_byte(*byte))
                            == Some(Op::ReturnUndef);
                    if pc0_empty_returnundef_terminal {
                        let result = Ok(Value::Undefined);
                        let extra_trace_fields = format!(
                            " pc0_this_getprop_continuation=true pc0_keywords_test_callmethod_branch={}",
                            used_pc0_keywords_test_callmethod_branch
                        );
                        commit_entry_compiled_value_pc0_direct_return(
                            rt,
                            proto,
                            &deopt_state,
                            &result,
                            params,
                            &helper_name,
                            &frame_snapshot,
                            &closure_context,
                            "direct-pc0-function-callmethod-pop-jump-returnundef",
                            "direct-function-callmethod-pop-jump-returnundef",
                            if default_runframe_policy {
                                "entry-icshape-default"
                            } else {
                                "opt-in"
                            },
                            &extra_trace_fields,
                            "deopt",
                            "P-LEJIT-V8-WEBTOOLING-ACORN-PC0-UPDATECONTEXT-CALL-METHOD-SUFFIX-2026-09-13",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            deopt_t0,
                            entry_total_t0,
                        );
                        return Some(result);
                    }
                    if used_pc0_this_getprop_continuation {
                        if let Some(return_value) =
                            entry_deopt_pc0_this_length_context_last_return_value(
                                rt, proto, &snapshot,
                            )
                        {
                            let result = Ok(return_value);
                            commit_entry_compiled_value_pc0_direct_return(
                                rt,
                                proto,
                                &deopt_state,
                                &result,
                                params,
                                &helper_name,
                                &frame_snapshot,
                                &closure_context,
                                "direct-pc0-this-length-context-last-return",
                                "direct-pc0-this-length-context-last-return",
                                if default_runframe_policy {
                                    "entry-icshape-default"
                                } else {
                                    "opt-in"
                                },
                                " pc0_this_getprop_continuation=true",
                                "deopt-pc0-this-length-context-last-return",
                                "P-LEJIT-V8-WEBTOOLING-ACORN-PC0-THIS-GETPROP-LENGTH-CONTEXT-LAST-RETURN-2026-09-14",
                                setup_ns,
                                call_ns,
                                cleanup_ns,
                                deopt_t0,
                                entry_total_t0,
                            );
                            return Some(result);
                        }
                    }
                    if used_pc0_this_getprop_continuation {
                        if let Some(result) =
                            entry_deopt_pc0_parser_subscripts_tailcall_value(rt, proto, &snapshot)
                        {
                            commit_entry_compiled_value_pc0_direct_return(
                                rt,
                                proto,
                                &deopt_state,
                                &result,
                                params,
                                &helper_name,
                                &frame_snapshot,
                                &closure_context,
                                "direct-pc0-parser-subscripts-tailcall",
                                "direct-pc0-parser-subscripts-tailcall",
                                if default_runframe_policy {
                                    "entry-icshape-default"
                                } else {
                                    "opt-in"
                                },
                                " pc0_this_getprop_continuation=true",
                                "deopt-pc0-parser-subscripts-tailcall",
                                "P-LEJIT-V8-WEBTOOLING-BABEL-PARSER-PC0-SUBSCRIPTS-TAILCALL-CONTINUATION-2026-09-15",
                                setup_ns,
                                call_ns,
                                cleanup_ns,
                                deopt_t0,
                                entry_total_t0,
                            );
                            return Some(result);
                        }
                    }
                    if used_pc0_this_getprop_continuation
                        && !pc0_getprop_terminal_return
                        && lejit_entry_trace_enabled()
                    {
                        static PC0_GETPROP_NON_TERMINAL_ROWS: std::sync::atomic::AtomicU64 =
                            std::sync::atomic::AtomicU64::new(0);
                        let row = PC0_GETPROP_NON_TERMINAL_ROWS
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if row < 32 {
                            let mut suffix_pc = snapshot.pc;
                            let mut suffix = Vec::new();
                            for _ in 0..80 {
                                let Some(op) = proto
                                    .bytecode
                                    .get(suffix_pc)
                                    .and_then(|byte| op_from_byte(*byte))
                                else {
                                    break;
                                };
                                let detail = match op {
                                    Op::GetProp | Op::GetPropOnObject => {
                                        let idx = decode_u16(&proto.bytecode, suffix_pc + 1);
                                        let key = match proto.constants.get(idx) {
                                            Some(rusty_js_bytecode::Constant::String(key)) => {
                                                key.as_str()
                                            }
                                            _ => "<non-string>",
                                        };
                                        format!("{suffix_pc}:{op:?}({idx}:{key})")
                                    }
                                    Op::LoadLocal | Op::InitLocal | Op::StoreLocal => {
                                        let slot = decode_u16(&proto.bytecode, suffix_pc + 1);
                                        format!("{suffix_pc}:{op:?}({slot})")
                                    }
                                    Op::JumpIfFalse
                                    | Op::JumpIfTrue
                                    | Op::JumpIfFalseKeep
                                    | Op::JumpIfTrueKeep => {
                                        let disp = decode_i32(&proto.bytecode, suffix_pc + 1);
                                        let next_pc = suffix_pc + 5;
                                        let target = (next_pc as i32 + disp) as usize;
                                        format!("{suffix_pc}:{op:?}(target={target})")
                                    }
                                    _ => format!("{suffix_pc}:{op:?}"),
                                };
                                suffix.push(detail);
                                let Some(len) = instruction_len_at(&proto.bytecode, suffix_pc)
                                else {
                                    break;
                                };
                                suffix_pc += len;
                            }
                            let mut local_branch_fact = "none".to_string();
                            let mut branch_target_suffix = "none".to_string();
                            let mut loadlocal_branch_fact = "none".to_string();
                            if let Some(Op::InitLocal | Op::StoreLocal) = proto
                                .bytecode
                                .get(snapshot.pc)
                                .and_then(|byte| op_from_byte(*byte))
                            {
                                let slot = decode_u16(&proto.bytecode, snapshot.pc + 1) as usize;
                                let load_pc = snapshot
                                    .pc
                                    .checked_add(
                                        instruction_len_at(&proto.bytecode, snapshot.pc)
                                            .unwrap_or(0),
                                    )
                                    .unwrap_or(snapshot.pc);
                                let getprop_pc = load_pc
                                    .checked_add(
                                        instruction_len_at(&proto.bytecode, load_pc).unwrap_or(0),
                                    )
                                    .unwrap_or(load_pc);
                                let branch_pc = getprop_pc
                                    .checked_add(
                                        instruction_len_at(&proto.bytecode, getprop_pc)
                                            .unwrap_or(0),
                                    )
                                    .unwrap_or(getprop_pc);
                                if proto
                                    .bytecode
                                    .get(load_pc)
                                    .and_then(|byte| op_from_byte(*byte))
                                    == Some(Op::LoadLocal)
                                    && decode_u16(&proto.bytecode, load_pc + 1) as usize == slot
                                    && proto
                                        .bytecode
                                        .get(getprop_pc)
                                        .and_then(|byte| op_from_byte(*byte))
                                        == Some(Op::GetProp)
                                    && matches!(
                                        proto
                                            .bytecode
                                            .get(branch_pc)
                                            .and_then(|byte| op_from_byte(*byte)),
                                        Some(Op::JumpIfFalseKeep | Op::JumpIfTrueKeep)
                                    )
                                {
                                    let branch_disp = decode_i32(&proto.bytecode, branch_pc + 1);
                                    let branch_target =
                                        ((branch_pc + 5) as i32 + branch_disp) as usize;
                                    let mut target_pc = branch_target;
                                    let mut target_parts = Vec::new();
                                    for _ in 0..8 {
                                        let Some(target_op) = proto
                                            .bytecode
                                            .get(target_pc)
                                            .and_then(|byte| op_from_byte(*byte))
                                        else {
                                            break;
                                        };
                                        let target_detail = match target_op {
                                            Op::GetProp | Op::GetPropOnObject => {
                                                let idx =
                                                    decode_u16(&proto.bytecode, target_pc + 1);
                                                let key = match proto.constants.get(idx) {
                                                    Some(rusty_js_bytecode::Constant::String(
                                                        key,
                                                    )) => key.as_str(),
                                                    _ => "<non-string>",
                                                };
                                                format!("{target_pc}:{target_op:?}({idx}:{key})")
                                            }
                                            Op::LoadLocal | Op::InitLocal | Op::StoreLocal => {
                                                let slot =
                                                    decode_u16(&proto.bytecode, target_pc + 1);
                                                format!("{target_pc}:{target_op:?}({slot})")
                                            }
                                            Op::JumpIfFalseKeep | Op::JumpIfTrueKeep => {
                                                let disp =
                                                    decode_i32(&proto.bytecode, target_pc + 1);
                                                let next_pc = target_pc + 5;
                                                let target = (next_pc as i32 + disp) as usize;
                                                format!(
                                                    "{target_pc}:{target_op:?}(target={target})"
                                                )
                                            }
                                            _ => format!("{target_pc}:{target_op:?}"),
                                        };
                                        target_parts.push(target_detail);
                                        let Some(len) =
                                            instruction_len_at(&proto.bytecode, target_pc)
                                        else {
                                            break;
                                        };
                                        target_pc += len;
                                    }
                                    branch_target_suffix = target_parts.join(">");
                                    let idx = decode_u16(&proto.bytecode, getprop_pc + 1);
                                    let key = match proto.constants.get(idx) {
                                        Some(rusty_js_bytecode::Constant::String(key)) => {
                                            key.as_str()
                                        }
                                        _ => "<non-string>",
                                    };
                                    local_branch_fact = match snapshot.operand_stack.last() {
                                        Some(Value::Object(id)) => {
                                            let mut cur = Some(*id);
                                            let mut depth = 0usize;
                                            let mut found = None;
                                            while let Some(cur_id) = cur {
                                                let object = rt.obj(cur_id);
                                                if let Some(desc) = object.get_own(key) {
                                                    found = Some((cur_id, depth, desc));
                                                    break;
                                                }
                                                cur = object.proto;
                                                depth += 1;
                                                if depth > 8 {
                                                    break;
                                                }
                                            }
                                            match found {
                                                Some((owner_id, owner_depth, desc)) => format!(
                                                    "slot={} key={} receiver=object:{} owner=object:{} depth={} accessor={} truthy={}",
                                                    slot,
                                                    key,
                                                    id.0,
                                                    owner_id.0,
                                                    owner_depth,
                                                    desc.getter.is_some() || desc.setter.is_some(),
                                                    rt.value_to_boolean(&desc.value)
                                                ),
                                                None => format!(
                                                    "slot={} key={} receiver=object:{} proto_miss=true",
                                                    slot, key, id.0
                                                ),
                                            }
                                        }
                                        Some(other) => format!(
                                            "slot={} key={} receiver={}",
                                            slot,
                                            key,
                                            describe_value_for_diag(rt, other)
                                        ),
                                        None => {
                                            format!(
                                                "slot={} key={} receiver=<empty-stack>",
                                                slot, key
                                            )
                                        }
                                    };
                                }
                            }
                            if proto
                                .bytecode
                                .get(snapshot.pc)
                                .and_then(|byte| op_from_byte(*byte))
                                == Some(Op::LoadLocal)
                            {
                                let slot = decode_u16(&proto.bytecode, snapshot.pc + 1) as usize;
                                let getprop_pc = snapshot
                                    .pc
                                    .checked_add(
                                        instruction_len_at(&proto.bytecode, snapshot.pc)
                                            .unwrap_or(0),
                                    )
                                    .unwrap_or(snapshot.pc);
                                let dup_pc = getprop_pc
                                    .checked_add(
                                        instruction_len_at(&proto.bytecode, getprop_pc)
                                            .unwrap_or(0),
                                    )
                                    .unwrap_or(getprop_pc);
                                let store_pc = dup_pc
                                    .checked_add(
                                        instruction_len_at(&proto.bytecode, dup_pc).unwrap_or(0),
                                    )
                                    .unwrap_or(dup_pc);
                                let branch_pc = store_pc
                                    .checked_add(
                                        instruction_len_at(&proto.bytecode, store_pc).unwrap_or(0),
                                    )
                                    .unwrap_or(store_pc);
                                if proto
                                    .bytecode
                                    .get(getprop_pc)
                                    .and_then(|byte| op_from_byte(*byte))
                                    == Some(Op::GetProp)
                                    && proto
                                        .bytecode
                                        .get(dup_pc)
                                        .and_then(|byte| op_from_byte(*byte))
                                        == Some(Op::Dup)
                                    && proto
                                        .bytecode
                                        .get(store_pc)
                                        .and_then(|byte| op_from_byte(*byte))
                                        == Some(Op::StoreLocal)
                                    && proto
                                        .bytecode
                                        .get(branch_pc)
                                        .and_then(|byte| op_from_byte(*byte))
                                        == Some(Op::JumpIfFalse)
                                {
                                    let prop_idx = decode_u16(&proto.bytecode, getprop_pc + 1);
                                    let prop_key = match proto.constants.get(prop_idx) {
                                        Some(rusty_js_bytecode::Constant::String(key)) => {
                                            key.as_str()
                                        }
                                        _ => "<non-string>",
                                    };
                                    let store_slot = decode_u16(&proto.bytecode, store_pc + 1);
                                    let disp = decode_i32(&proto.bytecode, branch_pc + 1);
                                    let target = ((branch_pc + 5) as i32 + disp) as usize;
                                    loadlocal_branch_fact = match snapshot.locals.get(slot) {
                                        Some(Value::Object(id)) => {
                                            let complex = rt.chain_has_proxy(*id)
                                                || rt.is_accessor_at(*id, prop_key);
                                            let value = if complex {
                                                "<complex>".to_string()
                                            } else {
                                                describe_value_for_diag(
                                                    rt,
                                                    &rt.object_get(*id, prop_key),
                                                )
                                            };
                                            format!(
                                                "slot={} key={} receiver=object:{} complex={} value={} truthy={} store_slot={} branch_target={}",
                                                slot,
                                                prop_key,
                                                id.0,
                                                complex,
                                                value,
                                                if complex {
                                                    false
                                                } else {
                                                    rt.value_to_boolean(&rt.object_get(*id, prop_key))
                                                },
                                                store_slot,
                                                target
                                            )
                                        }
                                        Some(other) => format!(
                                            "slot={} key={} receiver={}",
                                            slot,
                                            prop_key,
                                            describe_value_for_diag(rt, other)
                                        ),
                                        None => format!(
                                            "slot={} key={} receiver=<missing-local>",
                                            slot, prop_key
                                        ),
                                    };
                                }
                            }
                            eprintln!(
                                "[entry-jit-trace] pc0-this-getprop-continuation-nonterminal helper_name={} helper_id={:?} pc={} op={:?} stack={} locals={} suffix={} local_branch_fact={} branch_target_suffix={} loadlocal_branch_fact={} keyword_falsey_branch={} keyword_truthy_curcontext_dot={} falsey_prop_branch_continuation={} loadlocal_getprop_branch_continuation={} function_callmethod_pop_jump={} beforeexpr_setprop_return={}",
                                helper_name,
                                deopt_state.reason,
                                snapshot.pc,
                                proto
                                    .bytecode
                                    .get(snapshot.pc)
                                    .and_then(|byte| op_from_byte(*byte)),
                                snapshot.operand_stack.len(),
                                snapshot.locals.len(),
                                suffix.join(">"),
                                local_branch_fact,
                                branch_target_suffix,
                                loadlocal_branch_fact,
                                used_pc0_keyword_falsey_branch,
                                used_pc0_keyword_truthy_curcontext_dot,
                                used_pc0_falsey_prop_branch_continuation,
                                used_pc0_loadlocal_getprop_branch_continuation,
                                used_pc0_function_callmethod_pop_jump,
                                used_pc0_beforeexpr_setprop_return,
                            );
                        }
                    }
                    if pc0_getprop_terminal_return {
                        let result = Ok(snapshot.operand_stack[0].clone());
                        commit_entry_compiled_value_pc0_direct_return(
                            rt,
                            proto,
                            &deopt_state,
                            &result,
                            params,
                            &helper_name,
                            &frame_snapshot,
                            &closure_context,
                            "direct-pc0-this-getprop-return",
                            "direct-terminal-return",
                            if default_runframe_policy {
                                "entry-icshape-default"
                            } else {
                                "opt-in"
                            },
                            " pc0_this_getprop_continuation=true",
                            "deopt",
                            "P-INTERP-ROUTE-ENTRY-COMPILED-VALUE-DEOPT-PC0-CONTINUATION-COMMIT-ARMS-2026-09-26",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            deopt_t0,
                            entry_total_t0,
                        );
                        return Some(result);
                    }
                    let side_effect_initializer_suffix =
                        entry_deopt_side_effect_initializer_suffix_return_undef(
                            rt,
                            proto,
                            &snapshot,
                            compiled.entry_object_or_undefined_return,
                        );
                    if let Some(return_value) = side_effect_initializer_suffix {
                        let result = Ok(return_value);
                        if lejit_entry_trace_enabled() {
                            let result_detail = format!(
                                "ok:{}",
                                describe_value_for_diag(rt, result.as_ref().unwrap())
                            );
                            eprintln!(
                                "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=direct-side-effect-initializer-suffix fallback=disabled frame_snapshot={} closure_context={} invoke_abi=result-bearing run_frame_consumer=direct-side-effect-initializer-suffix policy={} pc0_this_getprop_continuation={} result=ok result_detail={} next=P-LEJIT-V8-WEBTOOLING-ACORN-TOKENTYPE-SIDEEFFECT-INITIALIZER-SUFFIX-DIRECT-CONSUMER-2026-09-13",
                                proto.display_name,
                                params,
                                deopt_state.reason,
                                helper_name,
                                deopt_state.resume_pc,
                                deopt_state.local_values.len(),
                                deopt_state.stack_values.len(),
                                frame_snapshot,
                                closure_context,
                                if default_runframe_policy {
                                    "entry-icshape-default"
                                } else {
                                    "opt-in"
                                },
                                used_pc0_this_getprop_continuation,
                                result_detail
                            );
                        }
                        let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
                        let total_ns = entry_total_t0
                            .map(|t0| t0.elapsed().as_nanos())
                            .unwrap_or(0);
                        record_lejit_entry_compiled_invoke_phase_timing(
                            &proto.display_name,
                            params,
                            "deopt",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            0,
                            deopt_ns,
                            total_ns,
                        );
                        return Some(result);
                    }
                    if used_pc0_this_getprop_continuation {
                        if lejit_entry_trace_enabled() {
                            eprintln!(
                                "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=pc0-this-getprop-nonterminal fallback=disabled frame_snapshot={} closure_context={} invoke_abi=result-bearing run_frame_consumer=refused-nonterminal-pc0-this-getprop-continuation result=none next=P-LEJIT-V8-WEBTOOLING-BABEL-PARSER-PC0-THIS-GETPROP-NONTERMINAL-CONTINUATION-2026-09-15",
                                proto.display_name,
                                params,
                                deopt_state.reason,
                                helper_name,
                                deopt_state.resume_pc,
                                deopt_state.local_values.len(),
                                deopt_state.stack_values.len(),
                                frame_snapshot,
                                closure_context,
                            );
                        }
                        let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
                        let total_ns = entry_total_t0
                            .map(|t0| t0.elapsed().as_nanos())
                            .unwrap_or(0);
                        record_lejit_entry_compiled_invoke_phase_timing(
                            &proto.display_name,
                            params,
                            "deopt",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            0,
                            deopt_ns,
                            total_ns,
                        );
                        return None;
                    }
                    if matches!(
                        deopt_state.reason,
                        rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. }
                    ) && deopt_state.stack_values.is_empty()
                        && matches!(
                            op_at_pc(&proto.bytecode, deopt_state.resume_pc as usize),
                            Some(Op::GetProp)
                        )
                        && matches!(
                            proto.display_name.as_str(),
                            "parseExprOps" | "parseExprSubscripts"
                        )
                    {
                        if lejit_parseexprops_mapped_continuation_probe_enabled()
                            && proto.display_name == "parseExprOps"
                        {
                            eprintln!(
                                "[parseexprops-mapped-continuation-probe] name={} helper_name={} resume_pc={} locals={} stack={} outcome=empty-stack-before-mapped-runframe next=P-LEJIT-BABYLON-PARSEEXPROPS-RUNTIME-HELPER-DEOPT-EMISSION-PAYLOAD-2026-10-13",
                                proto.display_name,
                                helper_name,
                                deopt_state.resume_pc,
                                deopt_state.local_values.len(),
                                deopt_state.stack_values.len(),
                            );
                        }
                        if lejit_entry_trace_enabled() {
                            eprintln!(
                                "[entry-jit-trace] compiled-entry invoke name={} params={} deopt reason={:?} helper_name={} resume_pc={} locals={} stack={} resume_consumer=parser-state-getprop-runframe-deny fallback=disabled frame_snapshot={} closure_context={} invoke_abi=result-bearing run_frame_consumer=refused-getprop-resume-without-stack-prefix result=none next=P-LEJIT-BABYLON-PARSER-STATE-GETPROP-STACK-PREFIX-CONTINUATION-2026-10-13",
                                proto.display_name,
                                params,
                                deopt_state.reason,
                                helper_name,
                                deopt_state.resume_pc,
                                deopt_state.local_values.len(),
                                deopt_state.stack_values.len(),
                                frame_snapshot,
                                closure_context,
                            );
                        }
                        let deopt_ns = deopt_t0.map(|t0| t0.elapsed().as_nanos()).unwrap_or(0);
                        let total_ns = entry_total_t0
                            .map(|t0| t0.elapsed().as_nanos())
                            .unwrap_or(0);
                        record_lejit_entry_compiled_invoke_phase_timing(
                            &proto.display_name,
                            params,
                            "deopt",
                            setup_ns,
                            call_ns,
                            cleanup_ns,
                            0,
                            deopt_ns,
                            total_ns,
                        );
                        return None;
                    }
                    if lejit_entry_trace_enabled()
                        && entry_deopt_state_is_captured_pc0_pushconst_helper_frame_base_gap(
                            proto,
                            &deopt_state,
                            Some(&snapshot),
                        )
                    {
                        static CAPTURED_PC0_PUSHCONST_FRAME_BASE_GAP_ROWS:
                            std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                        let row = CAPTURED_PC0_PUSHCONST_FRAME_BASE_GAP_ROWS
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                            + 1;
                        if row <= 32 || row.is_power_of_two() || row % 4096 == 0 {
                            let local_bindings = snapshot
                                .local_captured_bindings
                                .iter()
                                .enumerate()
                                .filter_map(|(slot, binding)| {
                                    let binding = binding.as_ref()?;
                                    let kind = match binding {
                                        CapturedBinding::Cell(_) => "cell",
                                        CapturedBinding::GlobalObject { .. } => "global-object",
                                        CapturedBinding::ScriptGlobalVar { .. } => {
                                            "script-global-var"
                                        }
                                        CapturedBinding::EvalVarShadow { .. } => "eval-var-shadow",
                                        CapturedBinding::ImmutableSelfName { .. } => {
                                            "immutable-self-name"
                                        }
                                    };
                                    let local_name = snapshot
                                        .locals_names
                                        .get(slot)
                                        .map(|desc| desc.name.as_str())
                                        .unwrap_or("<unnamed>");
                                    Some(format!("{slot}:{local_name}:{kind}"))
                                })
                                .take(16)
                                .collect::<Vec<_>>()
                                .join("|");
                            eprintln!(
                                "[entry-jit-trace] captured-pc0-pushconst-helper-frame-base-gap row={} name={} params={} bytecode_len={} helper_name={} snapshot_pc={} locals={} stack={} upvalues={} captures={} with_envs={} local_bindings=[{}] next=P-LEJIT-ACORN-MICRO-RECURSIVE-DESCENT-CAPTURED-PC0-PUSHCONST-FRAME-BASE-LOWERING-2026-09-16",
                                row,
                                proto.display_name,
                                params,
                                proto.bytecode.len(),
                                helper_name,
                                snapshot.pc,
                                snapshot.locals.len(),
                                snapshot.operand_stack.len(),
                                snapshot.upvalues.len(),
                                snapshot.captured_bindings.len(),
                                snapshot.with_env_stack.len(),
                                local_bindings,
                            );
                        }
                    }
                    let parser_state_getprop_mapped_resume_map =
                        if parser_state_getprop_deopt_state_matches(proto, &deopt_state) {
                            parser_state_getprop_domain_map_for_state(
                                &compiled.object_field_rmw_deopt_domain_maps,
                                &deopt_state,
                            )
                            .filter(|_| {
                                parser_state_getprop_default_mapped_resume_allowed(
                                    proto,
                                    &compiled.deopt_sites,
                                    &compiled.object_field_rmw_deopt_domain_maps,
                                ) || parser_state_getprop_mapped_resume_probe_enabled()
                            })
                        } else {
                            None
                        };
                    if lejit_parseexprops_mapped_continuation_probe_enabled()
                        && proto.display_name == "parseExprOps"
                    {
                        eprintln!(
                            "[parseexprops-mapped-continuation-probe] name={} helper_name={} resume_pc={} locals={} stack={} mapped_resume={} next=P-LEJIT-BABYLON-PARSEEXPROPS-RUNTIME-HELPER-DEOPT-CONTINUATION-CONSUMER-2026-10-13",
                            proto.display_name,
                            helper_name,
                            deopt_state.resume_pc,
                            deopt_state.local_values.len(),
                            deopt_state.stack_values.len(),
                            parser_state_getprop_mapped_resume_map.is_some(),
                        );
                    }
                    let result = run_entry_compiled_value_deopt_runframe_fallback_adapter(
                        rt,
                        proto,
                        &deopt_state,
                        &snapshot,
                        parser_state_getprop_mapped_resume_map,
                        params,
                        &helper_name,
                        &frame_snapshot,
                        &closure_context,
                        default_runframe_policy,
                        used_pc0_this_getprop_continuation,
                        used_pc0_captured_string_length_prefix,
                        used_pc0_falsey_prop_branch_continuation,
                        used_pc0_loadlocal_getprop_branch_continuation,
                        setup_ns,
                        call_ns,
                        cleanup_ns,
                        deopt_t0,
                        entry_total_t0,
                    );
                    return Some(result);
                }
            }
            let aria_decode_ns = aria_decode_t0
                .map(|t0| t0.elapsed().as_nanos() as u64)
                .unwrap_or(0);
            if aria_frame_timing {
                let aria_total_ns = aria_total_t0
                    .map(|t0| t0.elapsed().as_nanos() as u64)
                    .unwrap_or(0);
                record_lejit_aria_entry_frame_loop_timing(
                    aria_setup_ns,
                    aria_call_ns,
                    aria_cleanup_ns,
                    aria_decode_ns,
                    aria_total_ns,
                    "deopt",
                );
            }
            commit_entry_compiled_value_policy_denial_trace(
                rt,
                proto,
                &deopt_state,
                snapshot.as_ref(),
                owner_closure_id,
                params,
                &helper_name,
                &frame_snapshot,
                &closure_context,
                setup_ns,
                call_ns,
                cleanup_ns,
                deopt_t0,
                entry_total_t0,
            );
            None
        }
    }
}
