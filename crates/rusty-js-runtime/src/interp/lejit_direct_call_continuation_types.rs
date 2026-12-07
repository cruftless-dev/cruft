
use super::{Frame, FrameSnapshot, Runtime};
use crate::value::Value;

#[derive(Clone, Copy, Default)]
pub(in crate::interp) struct CalleeParamObjectAccessMasks {
    pub(in crate::interp) use_mask: u64,
    pub(in crate::interp) mutation_mask: u64,
}

#[derive(Clone, Default)]
pub(in crate::interp) struct CalleeErrorSurface {
    pub(in crate::interp) dynamic_member_ops: usize,
    pub(in crate::interp) call_ops: usize,
    pub(in crate::interp) throw_ops: usize,
    pub(in crate::interp) try_ops: usize,
    pub(in crate::interp) conversion_ops: usize,
    pub(in crate::interp) allocation_ops: usize,
    pub(in crate::interp) reasons: Vec<&'static str>,
}

impl CalleeErrorSurface {
    pub(in crate::interp) fn nonthrowing_candidate(&self) -> bool {
        self.dynamic_member_ops == 0
            && self.call_ops == 0
            && self.throw_ops == 0
            && self.try_ops == 0
            && self.conversion_ops == 0
            && self.allocation_ops == 0
    }

    pub(in crate::interp) fn reasons_csv(&self) -> String {
        if self.reasons.is_empty() {
            "none".into()
        } else {
            self.reasons.join(",")
        }
    }
}

#[derive(Clone, Default)]
pub(in crate::interp) struct CalleeBodyAdmissionSurface {
    pub(in crate::interp) instruction_count: usize,
    pub(in crate::interp) getprop_ops: usize,
    pub(in crate::interp) setprop_ops: usize,
    pub(in crate::interp) getindex_ops: usize,
    pub(in crate::interp) setindex_ops: usize,
    pub(in crate::interp) callmethod_ops: usize,
    pub(in crate::interp) call_ops: usize,
    pub(in crate::interp) jump_ops: usize,
    pub(in crate::interp) body_field_member_ops: usize,
    pub(in crate::interp) sqrt_member_ops: usize,
}

impl CalleeBodyAdmissionSurface {
    pub(in crate::interp) fn first_missing(
        &self,
        error_surface: &CalleeErrorSurface,
    ) -> &'static str {
        if self.getprop_ops + self.setprop_ops + self.getindex_ops + self.setindex_ops > 0 {
            "direct-callee-body-admission-before-object-field-fact-consumption"
        } else if self.callmethod_ops + self.call_ops > 0 || !error_surface.nonthrowing_candidate()
        {
            "direct-callee-helper-boundary-contract"
        } else {
            "direct-callee-generated-body-translator-admission"
        }
    }
}

#[derive(Clone, Default)]
pub(in crate::interp) struct CalleePrefixContinuationSurface {
    pub(in crate::interp) prefix_instruction_count: usize,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) tail_instruction_count: usize,
    pub(in crate::interp) tail_live_in_slots: Vec<u16>,
    pub(in crate::interp) tail_store_slots: Vec<u16>,
    pub(in crate::interp) tail_try_ops: usize,
    pub(in crate::interp) tail_throw_ops: usize,
    pub(in crate::interp) tail_call_ops: usize,
    pub(in crate::interp) tail_iterator_ops: usize,
    pub(in crate::interp) tail_rich_ops: usize,
}

impl CalleePrefixContinuationSurface {
    pub(in crate::interp) fn materializable(&self) -> bool {
        self.continuation_pc.is_some()
            && self.tail_rich_ops > 0
            && self.tail_live_in_slots.len() <= 8
    }

    pub(in crate::interp) fn first_missing(&self) -> &'static str {
        if self.continuation_pc.is_none() {
            "direct-callee-prefix-continuation-pc"
        } else if self.tail_rich_ops == 0 {
            "direct-callee-prefix-tail-richness-proof"
        } else if self.tail_live_in_slots.len() > 8 {
            "direct-callee-prefix-frame-base-continuation-payload"
        } else {
            "direct-callee-prefix-continuation-contract"
        }
    }

    pub(in crate::interp) fn execute_contract(&self) -> CalleePrefixContinuationContract {
        CalleePrefixContinuationContract {
            prefix_entry_pc: 0,
            prefix_limit_pc: self.continuation_pc,
            continuation_pc: self.continuation_pc,
            prefix_backedge_pc: self.prefix_backedge_pc,
            callee_arg_live_ins: self.tail_live_in_slots.clone(),
            callee_tail_store_slots: self.tail_store_slots.clone(),
            requires_callee_frame_continuation: self.continuation_pc.is_some(),
            requires_heap_write_nonreplay: self.continuation_pc.is_some(),
            requires_rooted_object_arg0: self
                .continuation_pc
                .is_some_and(|_| self.tail_live_in_slots.contains(&0)),
            missing_abi: if self.continuation_pc.is_some() {
                "callee-frame-continuation-after-committed-prefix"
            } else {
                "callee-prefix-continuation-pc"
            },
        }
    }
}

#[derive(Clone, Default)]
pub(in crate::interp) struct CalleePrefixContinuationContract {
    pub(in crate::interp) prefix_entry_pc: usize,
    pub(in crate::interp) prefix_limit_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) callee_arg_live_ins: Vec<u16>,
    pub(in crate::interp) callee_tail_store_slots: Vec<u16>,
    pub(in crate::interp) requires_callee_frame_continuation: bool,
    pub(in crate::interp) requires_heap_write_nonreplay: bool,
    pub(in crate::interp) requires_rooted_object_arg0: bool,
    pub(in crate::interp) missing_abi: &'static str,
}

impl CalleePrefixContinuationContract {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "prefix_entry_pc={} prefix_limit_pc={} continuation_pc={} prefix_backedge_pc={} callee_arg_live_ins={:?} callee_tail_store_slots={:?} requires_callee_frame_continuation={} requires_heap_write_nonreplay={} requires_rooted_object_arg0={} missing_abi={}",
            self.prefix_entry_pc,
            self.prefix_limit_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.callee_arg_live_ins,
            self.callee_tail_store_slots,
            self.requires_callee_frame_continuation,
            self.requires_heap_write_nonreplay,
            self.requires_rooted_object_arg0,
            self.missing_abi
        )
    }
}

#[derive(Clone, Default)]
pub(in crate::interp) struct CalleeFrameContinuationAbi {
    pub(in crate::interp) callee_frame_pc: Option<usize>,
    pub(in crate::interp) callee_frame_local_count: usize,
    pub(in crate::interp) callee_frame_param_count: usize,
    pub(in crate::interp) callee_frame_arg_slots: Vec<u16>,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) callee_tail_live_ins: Vec<u16>,
    pub(in crate::interp) callee_tail_store_slots: Vec<u16>,
    pub(in crate::interp) operand_stack_depth: usize,
    pub(in crate::interp) try_stack_depth: usize,
    pub(in crate::interp) this_value_kind: &'static str,
    pub(in crate::interp) executing_function_required: bool,
    pub(in crate::interp) creation_realm: usize,
    pub(in crate::interp) creation_global_present: bool,
    pub(in crate::interp) function_proto_required: bool,
    pub(in crate::interp) snapshot_executing_function_storage: &'static str,
    pub(in crate::interp) current_deopt_resume_frame: &'static str,
    pub(in crate::interp) current_deopt_payload_kind: &'static str,
    pub(in crate::interp) missing_runtime_consumer: &'static str,
}

impl CalleeFrameContinuationAbi {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "callee_frame_pc={} callee_frame_local_count={} callee_frame_param_count={} callee_frame_arg_slots={:?} object_arg_slots={:?} numeric_arg_slots={:?} callee_tail_live_ins={:?} callee_tail_store_slots={:?} operand_stack_depth={} try_stack_depth={} this_value_kind={} executing_function_required={} creation_realm={} creation_global_present={} function_proto_required={} snapshot_executing_function_storage={} current_deopt_resume_frame={} current_deopt_payload_kind={} missing_runtime_consumer={}",
            self.callee_frame_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.callee_frame_local_count,
            self.callee_frame_param_count,
            self.callee_frame_arg_slots,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.callee_tail_live_ins,
            self.callee_tail_store_slots,
            self.operand_stack_depth,
            self.try_stack_depth,
            self.this_value_kind,
            self.executing_function_required,
            self.creation_realm,
            self.creation_global_present,
            self.function_proto_required,
            self.snapshot_executing_function_storage,
            self.current_deopt_resume_frame,
            self.current_deopt_payload_kind,
            self.missing_runtime_consumer
        )
    }
}

pub(in crate::interp) struct NbodyBodyFieldSignature {
    pub(in crate::interp) body_count: usize,
    pub(in crate::interp) numeric_field_count: usize,
    pub(in crate::interp) checksum: f64,
    pub(in crate::interp) field_checksums: Vec<(&'static str, f64)>,
}

#[derive(PartialEq)]
pub(in crate::interp) struct NbodyObjectGraphNumericSnapshot {
    pub(in crate::interp) array_dense: bool,
    pub(in crate::interp) body_ids: Vec<u32>,
    pub(in crate::interp) field_names: Vec<&'static str>,
    pub(in crate::interp) values: Vec<Vec<Option<f64>>>,
}

pub(in crate::interp) struct NbodyFixedGraph {
    pub(in crate::interp) body_ids: [u32; 5],
    pub(in crate::interp) body_fields: [[f64; 6]; 5],
    pub(in crate::interp) masses: [f64; 5],
}

impl NbodyObjectGraphNumericSnapshot {
    pub(in crate::interp) fn body_count(&self) -> usize {
        self.body_ids.len()
    }

    pub(in crate::interp) fn numeric_value_count(&self) -> usize {
        self.values
            .iter()
            .map(|body| body.iter().filter(|value| value.is_some()).count())
            .sum()
    }

    pub(in crate::interp) fn complete_for_fields(&self) -> bool {
        self.array_dense
            && !self.field_names.is_empty()
            && self.values.iter().all(|body| {
                body.len() == self.field_names.len() && body.iter().all(Option::is_some)
            })
    }
}

pub(in crate::interp) struct NbodyDefaultFastArmExecution {
    pub(in crate::interp) write_attempted_count: usize,
    pub(in crate::interp) write_applied_count: usize,
    pub(in crate::interp) post_write_snapshot_verified: bool,
    pub(in crate::interp) route_counter_after: usize,
    pub(in crate::interp) interpreter_skip_counter_after: usize,
    pub(in crate::interp) fallback_counter_after: usize,
}

#[derive(Clone)]
pub(in crate::interp) struct NbodyFastArmShapePlan {
    pub(in crate::interp) body_array_id: u32,
    pub(in crate::interp) body_ids: [u32; 5],
    pub(in crate::interp) shape_ptrs: [usize; 5],
    pub(in crate::interp) field_slots: [[usize; 6]; 5],
}

pub(in crate::interp) struct CalleeContinuationSnapshotMaterialization {
    pub(in crate::interp) snapshot: FrameSnapshot,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
}

impl CalleeContinuationSnapshotMaterialization {
    pub(in crate::interp) fn summary(&self) -> String {
        let mut root_ids = Vec::new();
        self.snapshot.trace_object_refs(&mut root_ids);
        format!(
            "snapshot_pc={} local_count={} param_count={} object_arg_slots={:?} numeric_arg_slots={:?} operand_stack_depth={} try_stack_depth={} this_value_kind={} executing_function_stored={} function_proto_present={} creation_realm={} creation_global_present={} import_meta_present={} upvalue_count={} captured_binding_count={} captured_with_env_count={} root_count={} payload_materialized=true resume_execute=false next=prove-callee-continuation-resume-semantics",
            self.snapshot.pc,
            self.snapshot.locals.len(),
            self.snapshot.param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.snapshot.operand_stack.len(),
            self.snapshot.try_stack.len(),
            match &self.snapshot.this_value {
                Value::Undefined => "undefined",
                Value::Object(_) => "object",
                Value::Null => "null",
                Value::Boolean(_) => "boolean",
                Value::Number(_) => "number",
                Value::String(_) => "string",
                Value::BigInt(_) => "bigint",
                Value::Symbol(_) => "symbol",
            },
            self.snapshot.executing_function.is_some(),
            self.snapshot.function_proto.is_some(),
            self.snapshot.creation_realm,
            self.snapshot.creation_global.is_some(),
            self.snapshot.import_meta.is_some(),
            self.snapshot.upvalues.len(),
            self.snapshot.captured_bindings.len(),
            self.snapshot.captured_with_env_count,
            root_ids.len(),
        )
    }
}

pub(in crate::interp) struct CalleeContinuationResumeReadiness {
    pub(in crate::interp) frame_pc: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) frame_operand_stack_depth: usize,
    pub(in crate::interp) frame_try_stack_depth: usize,
    pub(in crate::interp) executing_function_restored: bool,
    pub(in crate::interp) function_proto_restored: bool,
    pub(in crate::interp) creation_global_present: bool,
    pub(in crate::interp) global_restore_needed: bool,
    pub(in crate::interp) current_frame_global_restore_needed: bool,
    pub(in crate::interp) realm_restore_needed: bool,
    pub(in crate::interp) module_url_push_needed: bool,
    pub(in crate::interp) call_chain_push_needed: bool,
    pub(in crate::interp) eval_arguments_forbidden_save_needed: bool,
    pub(in crate::interp) eval_cleanup_needed: bool,
    pub(in crate::interp) error_frame_context_needed: bool,
    pub(in crate::interp) this_value_kind: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationResumeReadiness {
    pub(in crate::interp) fn from_materialization(
        rt: &Runtime,
        materialized: &CalleeContinuationSnapshotMaterialization,
    ) -> Self {
        let snapshot = &materialized.snapshot;
        let frame = Frame::from(snapshot);
        let global_restore_needed =
            snapshot.creation_global.is_some() && snapshot.creation_global != rt.global_object;
        let module_url_push_needed = snapshot.source_url.starts_with("file://")
            && rt.current_module_url.last() != Some(&snapshot.source_url);
        let eval_cleanup_needed = !frame.eval_introduced_global_var_names.is_empty();
        Self {
            frame_pc: frame.pc,
            frame_local_count: frame.locals.len(),
            frame_param_count: frame.param_count,
            frame_operand_stack_depth: frame.operand_stack.len(),
            frame_try_stack_depth: frame.try_stack.len(),
            executing_function_restored: frame.executing_function == snapshot.executing_function
                && frame.executing_function.is_some(),
            function_proto_restored: snapshot.function_proto.is_some(),
            creation_global_present: snapshot.creation_global.is_some(),
            global_restore_needed,
            current_frame_global_restore_needed: snapshot.creation_global.is_some(),
            realm_restore_needed: snapshot.creation_realm != rt.current_realm,
            module_url_push_needed,
            call_chain_push_needed: frame.executing_function.is_some(),
            eval_arguments_forbidden_save_needed: true,
            eval_cleanup_needed,
            error_frame_context_needed: frame.executing_function.is_some()
                && !frame.source_map.is_empty()
                && !frame.line_starts.is_empty(),
            this_value_kind: match &frame.this_value {
                Value::Undefined => "undefined",
                Value::Object(_) => "object",
                Value::Null => "null",
                Value::Boolean(_) => "boolean",
                Value::Number(_) => "number",
                Value::String(_) => "string",
                Value::BigInt(_) => "bigint",
                Value::Symbol(_) => "symbol",
            },
            next_missing: "callee-continuation-context-wrapper-before-run-frame",
        }
    }

    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "frame_reconstructed=true frame_pc={} frame_local_count={} frame_param_count={} frame_operand_stack_depth={} frame_try_stack_depth={} executing_function_restored={} function_proto_restored={} creation_global_present={} global_restore_needed={} current_frame_global_restore_needed={} realm_restore_needed={} module_url_push_needed={} call_chain_push_needed={} eval_arguments_forbidden_save_needed={} eval_cleanup_needed={} error_frame_context_needed={} this_value_kind={} resume_execute=false next={}",
            self.frame_pc,
            self.frame_local_count,
            self.frame_param_count,
            self.frame_operand_stack_depth,
            self.frame_try_stack_depth,
            self.executing_function_restored,
            self.function_proto_restored,
            self.creation_global_present,
            self.global_restore_needed,
            self.current_frame_global_restore_needed,
            self.realm_restore_needed,
            self.module_url_push_needed,
            self.call_chain_push_needed,
            self.eval_arguments_forbidden_save_needed,
            self.eval_cleanup_needed,
            self.error_frame_context_needed,
            self.this_value_kind,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationContextWrapperProbe {
    pub(in crate::interp) frame_pc: usize,
    pub(in crate::interp) call_chain_pushed: bool,
    pub(in crate::interp) module_url_pushed: bool,
    pub(in crate::interp) global_swapped: bool,
    pub(in crate::interp) current_frame_global_set: bool,
    pub(in crate::interp) realm_entered: bool,
    pub(in crate::interp) intrinsics_swapped: bool,
    pub(in crate::interp) eval_arguments_forbidden_set: bool,
    pub(in crate::interp) eval_cleanup_ran: bool,
    pub(in crate::interp) global_restored: bool,
    pub(in crate::interp) current_frame_global_restored: bool,
    pub(in crate::interp) current_realm_restored: bool,
    pub(in crate::interp) module_url_restored: bool,
    pub(in crate::interp) call_chain_restored: bool,
    pub(in crate::interp) eval_arguments_forbidden_restored: bool,
    pub(in crate::interp) context_restored: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationContextWrapperProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "context_wrapper_entered=true frame_pc={} call_chain_pushed={} module_url_pushed={} global_swapped={} current_frame_global_set={} realm_entered={} intrinsics_swapped={} eval_arguments_forbidden_set={} eval_cleanup_ran={} global_restored={} current_frame_global_restored={} current_realm_restored={} module_url_restored={} call_chain_restored={} eval_arguments_forbidden_restored={} context_restored={} run_frame_invoked={} resume_execute=false next={}",
            self.frame_pc,
            self.call_chain_pushed,
            self.module_url_pushed,
            self.global_swapped,
            self.current_frame_global_set,
            self.realm_entered,
            self.intrinsics_swapped,
            self.eval_arguments_forbidden_set,
            self.eval_cleanup_ran,
            self.global_restored,
            self.current_frame_global_restored,
            self.current_realm_restored,
            self.module_url_restored,
            self.call_chain_restored,
            self.eval_arguments_forbidden_restored,
            self.context_restored,
            self.run_frame_invoked,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationRunFrameExecutionPreflight {
    pub(in crate::interp) frame_pc: usize,
    pub(in crate::interp) context_restored: bool,
    pub(in crate::interp) tail_live_in_slots: Vec<u16>,
    pub(in crate::interp) tail_live_ins_available: bool,
    pub(in crate::interp) tail_store_slots: Vec<u16>,
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) committed_prefix_heap_write_replay_safe: bool,
    pub(in crate::interp) normal_call_comparison_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationRunFrameExecutionPreflight {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "run_frame_preflight=true frame_pc={} context_restored={} tail_live_in_slots={:?} tail_live_ins_available={} tail_store_slots={:?} prefix_backedge_pc={} continuation_pc={} committed_prefix_heap_write_replay_safe={} normal_call_comparison_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.frame_pc,
            self.context_restored,
            self.tail_live_in_slots,
            self.tail_live_ins_available,
            self.tail_store_slots,
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.committed_prefix_heap_write_replay_safe,
            self.normal_call_comparison_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationPrefixSideEffectOutputCarrier {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) tail_store_slots: Vec<u16>,
    pub(in crate::interp) object_arg_slot: u16,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) body_count_before: usize,
    pub(in crate::interp) body_count_after: usize,
    pub(in crate::interp) numeric_field_count_before: usize,
    pub(in crate::interp) numeric_field_count_after: usize,
    pub(in crate::interp) checksum_before: f64,
    pub(in crate::interp) checksum_after: f64,
    pub(in crate::interp) changed_field_names: Vec<&'static str>,
    pub(in crate::interp) normal_call_result_kind: &'static str,
    pub(in crate::interp) normal_call_error: bool,
    pub(in crate::interp) carrier_materialized: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationSideEffectIdempotenceComparison {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) changed_field_names: Vec<&'static str>,
    pub(in crate::interp) checksum_delta: f64,
    pub(in crate::interp) normal_call_committed: bool,
    pub(in crate::interp) generated_prefix_committed: bool,
    pub(in crate::interp) isolated_heap_snapshot_available: bool,
    pub(in crate::interp) rollback_available: bool,
    pub(in crate::interp) normal_call_comparison_available: bool,
    pub(in crate::interp) double_apply_risk: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationHeapTransactionSnapshotProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) changed_field_names: Vec<&'static str>,
    pub(in crate::interp) checksum_delta: f64,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) object_graph_snapshot_available: bool,
    pub(in crate::interp) numeric_field_write_set_available: bool,
    pub(in crate::interp) rollback_token_available: bool,
    pub(in crate::interp) replay_on_isolated_heap_available: bool,
    pub(in crate::interp) rerun_comparison_admitted: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationObjectGraphTransactionLogProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) array_dense: bool,
    pub(in crate::interp) body_count: usize,
    pub(in crate::interp) body_object_count: usize,
    pub(in crate::interp) numeric_field_write_names: Vec<&'static str>,
    pub(in crate::interp) numeric_field_write_count: usize,
    pub(in crate::interp) all_logged_fields_numeric: bool,
    pub(in crate::interp) pre_values_logged: bool,
    pub(in crate::interp) post_values_logged: bool,
    pub(in crate::interp) rollback_apply_available: bool,
    pub(in crate::interp) replay_on_isolated_heap_available: bool,
    pub(in crate::interp) rerun_comparison_admitted: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationTransactionRollbackApplyProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) body_count: usize,
    pub(in crate::interp) field_count: usize,
    pub(in crate::interp) pre_value_count: usize,
    pub(in crate::interp) post_value_count: usize,
    pub(in crate::interp) changed_value_count: usize,
    pub(in crate::interp) rollback_plan_materialized: bool,
    pub(in crate::interp) apply_mutation_available: bool,
    pub(in crate::interp) isolated_replay_available: bool,
    pub(in crate::interp) rerun_comparison_admitted: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedReplayHarnessProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) rollback_plan_materialized: bool,
    pub(in crate::interp) changed_value_count: usize,
    pub(in crate::interp) graph_clone_available: bool,
    pub(in crate::interp) object_identity_map_available: bool,
    pub(in crate::interp) mutation_apply_available: bool,
    pub(in crate::interp) continuation_frame_clone_available: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) normal_call_comparison_available: bool,
    pub(in crate::interp) replay_harness_materialized: bool,
    pub(in crate::interp) rerun_comparison_admitted: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationGraphCloneIdentityMapProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_body_count: usize,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) identity_map_entry_count: usize,
    pub(in crate::interp) changed_value_count: usize,
    pub(in crate::interp) identity_map_plan_materialized: bool,
    pub(in crate::interp) clone_allocation_available: bool,
    pub(in crate::interp) clone_field_copy_available: bool,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) continuation_frame_retarget_available: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) graph_clone_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationGraphCloneAllocationCopyProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) identity_map_entry_count: usize,
    pub(in crate::interp) changed_value_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) allocation_plan_materialized: bool,
    pub(in crate::interp) field_copy_plan_materialized: bool,
    pub(in crate::interp) clone_allocation_executed: bool,
    pub(in crate::interp) clone_field_copy_executed: bool,
    pub(in crate::interp) isolated_clone_arena_available: bool,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) continuation_frame_retarget_available: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationCloneFrameRetargetProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) continuation_frame_clone_required: bool,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) frame_retarget_plan_materialized: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_clone_arena_available: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) rerun_comparison_admitted: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedRunFrameComparisonProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) frame_retarget_plan_materialized: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_clone_arena_available: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) isolated_run_frame_comparison_available: bool,
    pub(in crate::interp) normal_call_comparison_available: bool,
    pub(in crate::interp) cloned_graph_writeback_blocked: bool,
    pub(in crate::interp) source_graph_mutation_blocked: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedRunFrameExecutionHarnessProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) frame_retarget_plan_materialized: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_clone_arena_available: bool,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) isolated_run_frame_comparison_available: bool,
    pub(in crate::interp) context_wrapper_available: bool,
    pub(in crate::interp) run_frame_entry_pc: Option<usize>,
    pub(in crate::interp) operand_stack_depth: usize,
    pub(in crate::interp) try_stack_depth: usize,
    pub(in crate::interp) run_frame_execution_harness_materialized: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedRunFrameExecutionHarnessProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_run_frame_execution_harness=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} cloned_object_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} frame_retarget_plan_materialized={} frame_retarget_executed={} isolated_clone_arena_available={} cloned_identity_map_available={} isolated_run_frame_available={} isolated_run_frame_comparison_available={} context_wrapper_available={} run_frame_entry_pc={} operand_stack_depth={} try_stack_depth={} run_frame_execution_harness_materialized={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.cloned_object_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.frame_retarget_plan_materialized,
            self.frame_retarget_executed,
            self.isolated_clone_arena_available,
            self.cloned_identity_map_available,
            self.isolated_run_frame_available,
            self.isolated_run_frame_comparison_available,
            self.context_wrapper_available,
            self.run_frame_entry_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.operand_stack_depth,
            self.try_stack_depth,
            self.run_frame_execution_harness_materialized,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedRunFrameComparisonProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_run_frame_comparison=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} cloned_object_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} frame_retarget_plan_materialized={} frame_retarget_executed={} isolated_clone_arena_available={} isolated_run_frame_available={} isolated_run_frame_comparison_available={} normal_call_comparison_available={} cloned_graph_writeback_blocked={} source_graph_mutation_blocked={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.cloned_object_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.frame_retarget_plan_materialized,
            self.frame_retarget_executed,
            self.isolated_clone_arena_available,
            self.isolated_run_frame_available,
            self.isolated_run_frame_comparison_available,
            self.normal_call_comparison_available,
            self.cloned_graph_writeback_blocked,
            self.source_graph_mutation_blocked,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationCloneFrameRetargetProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "clone_frame_retarget=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_numeric_field_copy_count={} cloned_identity_map_available={} continuation_frame_clone_required={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} frame_retarget_plan_materialized={} frame_retarget_executed={} isolated_clone_arena_available={} isolated_run_frame_available={} rerun_comparison_admitted={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_numeric_field_copy_count,
            self.cloned_identity_map_available,
            self.continuation_frame_clone_required,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.frame_retarget_plan_materialized,
            self.frame_retarget_executed,
            self.isolated_clone_arena_available,
            self.isolated_run_frame_available,
            self.rerun_comparison_admitted,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationGraphCloneAllocationCopyProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "graph_clone_allocation_copy=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} identity_map_entry_count={} changed_value_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} allocation_plan_materialized={} field_copy_plan_materialized={} clone_allocation_executed={} clone_field_copy_executed={} isolated_clone_arena_available={} cloned_identity_map_available={} continuation_frame_retarget_available={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.identity_map_entry_count,
            self.changed_value_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.allocation_plan_materialized,
            self.field_copy_plan_materialized,
            self.clone_allocation_executed,
            self.clone_field_copy_executed,
            self.isolated_clone_arena_available,
            self.cloned_identity_map_available,
            self.continuation_frame_retarget_available,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationGraphCloneIdentityMapProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "graph_clone_identity_map=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_body_count={} source_object_count={} identity_map_entry_count={} changed_value_count={} identity_map_plan_materialized={} clone_allocation_available={} clone_field_copy_available={} cloned_identity_map_available={} continuation_frame_retarget_available={} isolated_run_frame_available={} graph_clone_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_body_count,
            self.source_object_count,
            self.identity_map_entry_count,
            self.changed_value_count,
            self.identity_map_plan_materialized,
            self.clone_allocation_available,
            self.clone_field_copy_available,
            self.cloned_identity_map_available,
            self.continuation_frame_retarget_available,
            self.isolated_run_frame_available,
            self.graph_clone_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedReplayHarnessProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_replay_harness=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} rollback_plan_materialized={} changed_value_count={} graph_clone_available={} object_identity_map_available={} mutation_apply_available={} continuation_frame_clone_available={} isolated_run_frame_available={} normal_call_comparison_available={} replay_harness_materialized={} rerun_comparison_admitted={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.rollback_plan_materialized,
            self.changed_value_count,
            self.graph_clone_available,
            self.object_identity_map_available,
            self.mutation_apply_available,
            self.continuation_frame_clone_available,
            self.isolated_run_frame_available,
            self.normal_call_comparison_available,
            self.replay_harness_materialized,
            self.rerun_comparison_admitted,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationTransactionRollbackApplyProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "transaction_rollback_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} body_count={} field_count={} pre_value_count={} post_value_count={} changed_value_count={} rollback_plan_materialized={} apply_mutation_available={} isolated_replay_available={} rerun_comparison_admitted={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.body_count,
            self.field_count,
            self.pre_value_count,
            self.post_value_count,
            self.changed_value_count,
            self.rollback_plan_materialized,
            self.apply_mutation_available,
            self.isolated_replay_available,
            self.rerun_comparison_admitted,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationObjectGraphTransactionLogProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "object_graph_transaction_log=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} array_dense={} body_count={} body_object_count={} numeric_field_write_names={:?} numeric_field_write_count={} all_logged_fields_numeric={} pre_values_logged={} post_values_logged={} rollback_apply_available={} replay_on_isolated_heap_available={} rerun_comparison_admitted={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.array_dense,
            self.body_count,
            self.body_object_count,
            self.numeric_field_write_names,
            self.numeric_field_write_count,
            self.all_logged_fields_numeric,
            self.pre_values_logged,
            self.post_values_logged,
            self.rollback_apply_available,
            self.replay_on_isolated_heap_available,
            self.rerun_comparison_admitted,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationHeapTransactionSnapshotProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "heap_transaction_snapshot=true prefix_backedge_pc={} continuation_pc={} changed_field_names={:?} checksum_delta={:.9} object_arg_payload={} object_graph_snapshot_available={} numeric_field_write_set_available={} rollback_token_available={} replay_on_isolated_heap_available={} rerun_comparison_admitted={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.changed_field_names,
            self.checksum_delta,
            self.object_arg_payload,
            self.object_graph_snapshot_available,
            self.numeric_field_write_set_available,
            self.rollback_token_available,
            self.replay_on_isolated_heap_available,
            self.rerun_comparison_admitted,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationSideEffectIdempotenceComparison {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "side_effect_idempotence_comparison=true prefix_backedge_pc={} continuation_pc={} changed_field_names={:?} checksum_delta={:.9} normal_call_committed={} generated_prefix_committed={} isolated_heap_snapshot_available={} rollback_available={} normal_call_comparison_available={} double_apply_risk={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.changed_field_names,
            self.checksum_delta,
            self.normal_call_committed,
            self.generated_prefix_committed,
            self.isolated_heap_snapshot_available,
            self.rollback_available,
            self.normal_call_comparison_available,
            self.double_apply_risk,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationPrefixSideEffectOutputCarrier {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "prefix_side_effect_output_carrier=true prefix_backedge_pc={} continuation_pc={} tail_store_slots={:?} object_arg_slot={} object_arg_payload={} body_count_before={} body_count_after={} numeric_field_count_before={} numeric_field_count_after={} checksum_before={:.9} checksum_after={:.9} changed_field_names={:?} normal_call_result_kind={} normal_call_error={} carrier_materialized={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.tail_store_slots,
            self.object_arg_slot,
            self.object_arg_payload,
            self.body_count_before,
            self.body_count_after,
            self.numeric_field_count_before,
            self.numeric_field_count_after,
            self.checksum_before,
            self.checksum_after,
            self.changed_field_names,
            self.normal_call_result_kind,
            self.normal_call_error,
            self.carrier_materialized,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaSubstrateProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) frame_retarget_plan_materialized: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) run_frame_execution_harness_materialized: bool,
    pub(in crate::interp) isolated_clone_arena_plan_materialized: bool,
    pub(in crate::interp) isolated_clone_arena_allocated: bool,
    pub(in crate::interp) arena_root_scope_available: bool,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) source_graph_mutation_blocked: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaAllocationRootingProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) isolated_clone_arena_plan_materialized: bool,
    pub(in crate::interp) isolated_clone_arena_allocation_plan_materialized: bool,
    pub(in crate::interp) isolated_clone_arena_root_plan_materialized: bool,
    pub(in crate::interp) isolated_clone_arena_allocated: bool,
    pub(in crate::interp) arena_root_scope_available: bool,
    pub(in crate::interp) arena_object_table_available: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_plan_materialized: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) source_graph_mutation_blocked: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaObjectTableProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) isolated_clone_arena_allocation_plan_materialized: bool,
    pub(in crate::interp) isolated_clone_arena_root_plan_materialized: bool,
    pub(in crate::interp) isolated_clone_arena_allocated: bool,
    pub(in crate::interp) arena_root_scope_available: bool,
    pub(in crate::interp) arena_object_table_plan_materialized: bool,
    pub(in crate::interp) arena_object_table_available: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) cloned_identity_map_entry_count: usize,
    pub(in crate::interp) frame_retarget_plan_materialized: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationClonedIdentityMapFrameRetargetProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) arena_object_table_plan_materialized: bool,
    pub(in crate::interp) arena_object_table_available: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_plan_materialized: bool,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) cloned_identity_map_entry_count: usize,
    pub(in crate::interp) frame_retarget_plan_materialized: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationRealCloneArenaObjectTableAllocationProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_body_count: usize,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) source_body_ids_logged: bool,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) arena_object_table_plan_materialized: bool,
    pub(in crate::interp) arena_allocator_entry_available: bool,
    pub(in crate::interp) arena_owner_scope_available: bool,
    pub(in crate::interp) arena_root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerRootScopeProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) arena_allocator_entry_available: bool,
    pub(in crate::interp) owner_scope_plan_materialized: bool,
    pub(in crate::interp) root_scope_plan_materialized: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_scope_plan_materialized: bool,
    pub(in crate::interp) root_scope_plan_materialized: bool,
    pub(in crate::interp) owner_token_plan_materialized: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerAllocationRootingProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_plan_materialized: bool,
    pub(in crate::interp) owner_allocation_plan_materialized: bool,
    pub(in crate::interp) owner_rooting_plan_materialized: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenMaterializationProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_allocation_plan_materialized: bool,
    pub(in crate::interp) owner_rooting_plan_materialized: bool,
    pub(in crate::interp) owner_token_materialization_plan: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_materialization_plan: bool,
    pub(in crate::interp) owner_token_storage_plan: bool,
    pub(in crate::interp) owner_token_storage_slot_count: usize,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingProbe {
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_plan: bool,
    pub(in crate::interp) owner_token_storage_slot_count: usize,
    pub(in crate::interp) owner_token_storage_backing_plan: bool,
    pub(in crate::interp) owner_token_backing_allocator_available: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_plan: bool,
    pub(in crate::interp) owner_token_backing_allocator_available: bool,
    pub(in crate::interp) owner_token_storage_backing_allocation_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_allocation_executed: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationExecutionProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_allocation_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_execution_requirements_satisfied: bool,
    pub(in crate::interp) owner_token_storage_backing_allocation_executed: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingMaterializationProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_execution_requirements_satisfied: bool,
    pub(in crate::interp) owner_token_storage_backing_materialization_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_materialization_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationExecutionProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_executed: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationExecutionProbe
{
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_plan={} owner_token_storage_backing_object_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_executed={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_plan,
            self.owner_token_storage_backing_object_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_executed,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_executed: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackExecutionProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_requirements_satisfied: bool,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_executed: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackApplicationProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_requirements_satisfied: bool,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_application_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_applied: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_storeback_application_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityProbe
{
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationExecutionProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationExecutionProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationExecutionProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationExecutionProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationExecutionProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationExecutionProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

pub(in crate::interp) struct CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe
{
    pub(in crate::interp) prefix_backedge_pc: Option<usize>,
    pub(in crate::interp) continuation_pc: Option<usize>,
    pub(in crate::interp) object_arg_payload: u32,
    pub(in crate::interp) source_object_count: usize,
    pub(in crate::interp) cloned_object_count: usize,
    pub(in crate::interp) clone_object_allocation_count: usize,
    pub(in crate::interp) clone_numeric_field_copy_count: usize,
    pub(in crate::interp) frame_local_count: usize,
    pub(in crate::interp) frame_param_count: usize,
    pub(in crate::interp) object_arg_slots: Vec<u16>,
    pub(in crate::interp) numeric_arg_slots: Vec<u16>,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_plan: bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_availability_executed:
        bool,
    pub(in crate::interp) owner_token_storage_backing_object_materialization_state_available: bool,
    pub(in crate::interp) owner_token_storage_backing_objects_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_materialized: bool,
    pub(in crate::interp) owner_token_storage_backing_available: bool,
    pub(in crate::interp) owner_token_storage_available: bool,
    pub(in crate::interp) owner_token_available: bool,
    pub(in crate::interp) owner_token_rooted: bool,
    pub(in crate::interp) root_scope_available: bool,
    pub(in crate::interp) arena_object_table_allocated: bool,
    pub(in crate::interp) arena_object_table_entry_count: usize,
    pub(in crate::interp) cloned_identity_map_available: bool,
    pub(in crate::interp) frame_retarget_requirements_satisfied: bool,
    pub(in crate::interp) frame_retarget_executed: bool,
    pub(in crate::interp) isolated_run_frame_available: bool,
    pub(in crate::interp) run_frame_invoked: bool,
    pub(in crate::interp) execution_admitted: bool,
    pub(in crate::interp) first_missing: &'static str,
    pub(in crate::interp) next_missing: &'static str,
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied={} owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
            self.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_availability_plan={} owner_token_storage_backing_object_materialization_state_availability_executed={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_plan,
            self.owner_token_storage_backing_object_materialization_state_availability_executed,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization_state=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_storeback_application_plan={} owner_token_storage_backing_object_materialization_state_plan={} owner_token_storage_backing_object_materialization_state_available={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_storeback_application_plan,
            self.owner_token_storage_backing_object_materialization_state_plan,
            self.owner_token_storage_backing_object_materialization_state_available,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackApplicationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_storeback_application=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_storeback_requirements_satisfied={} owner_token_storage_backing_object_storeback_application_plan={} owner_token_storage_backing_object_storeback_applied={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_storeback_requirements_satisfied,
            self.owner_token_storage_backing_object_storeback_application_plan,
            self.owner_token_storage_backing_object_storeback_applied,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackExecutionProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_storeback_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_storeback_plan={} owner_token_storage_backing_object_storeback_requirements_satisfied={} owner_token_storage_backing_object_storeback_executed={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_storeback_plan,
            self.owner_token_storage_backing_object_storeback_requirements_satisfied,
            self.owner_token_storage_backing_object_storeback_executed,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_storeback=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_object_materialization_requirements_satisfied={} owner_token_storage_backing_object_storeback_plan={} owner_token_storage_backing_object_storeback_executed={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_object_materialization_requirements_satisfied,
            self.owner_token_storage_backing_object_storeback_plan,
            self.owner_token_storage_backing_object_storeback_executed,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_object_materialization=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_materialization_plan={} owner_token_storage_backing_object_materialization_plan={} owner_token_storage_backing_objects_materialized={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_materialization_plan,
            self.owner_token_storage_backing_object_materialization_plan,
            self.owner_token_storage_backing_objects_materialized,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingMaterializationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_materialization=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_execution_requirements_satisfied={} owner_token_storage_backing_materialization_plan={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_execution_requirements_satisfied,
            self.owner_token_storage_backing_materialization_plan,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationExecutionProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_allocation_execution=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_allocation_plan={} owner_token_storage_backing_execution_requirements_satisfied={} owner_token_storage_backing_allocation_executed={} owner_token_storage_backing_materialized={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_allocation_plan,
            self.owner_token_storage_backing_execution_requirements_satisfied,
            self.owner_token_storage_backing_allocation_executed,
            self.owner_token_storage_backing_materialized,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing_allocation=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_backing_plan={} owner_token_backing_allocator_available={} owner_token_storage_backing_allocation_plan={} owner_token_storage_backing_allocation_executed={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_backing_plan,
            self.owner_token_backing_allocator_available,
            self.owner_token_storage_backing_allocation_plan,
            self.owner_token_storage_backing_allocation_executed,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage_backing=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_storage_plan={} owner_token_storage_slot_count={} owner_token_storage_backing_plan={} owner_token_backing_allocator_available={} owner_token_storage_backing_available={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_storage_plan,
            self.owner_token_storage_slot_count,
            self.owner_token_storage_backing_plan,
            self.owner_token_backing_allocator_available,
            self.owner_token_storage_backing_available,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenStorageProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_storage=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_materialization_plan={} owner_token_storage_plan={} owner_token_storage_slot_count={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_materialization_plan,
            self.owner_token_storage_plan,
            self.owner_token_storage_slot_count,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenMaterializationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token_materialization=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_allocation_plan_materialized={} owner_rooting_plan_materialized={} owner_token_materialization_plan={} owner_token_storage_available={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_allocation_plan_materialized,
            self.owner_rooting_plan_materialized,
            self.owner_token_materialization_plan,
            self.owner_token_storage_available,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerAllocationRootingProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_allocation_rooting=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_token_plan_materialized={} owner_allocation_plan_materialized={} owner_rooting_plan_materialized={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_token_plan_materialized,
            self.owner_allocation_plan_materialized,
            self.owner_rooting_plan_materialized,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerTokenProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_token=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} owner_scope_plan_materialized={} root_scope_plan_materialized={} owner_token_plan_materialized={} owner_token_available={} owner_token_rooted={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.owner_scope_plan_materialized,
            self.root_scope_plan_materialized,
            self.owner_token_plan_materialized,
            self.owner_token_available,
            self.owner_token_rooted,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaOwnerRootScopeProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_owner_root_scope=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_object_count={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} arena_allocator_entry_available={} owner_scope_plan_materialized={} root_scope_plan_materialized={} owner_token_available={} root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_object_count,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.arena_allocator_entry_available,
            self.owner_scope_plan_materialized,
            self.root_scope_plan_materialized,
            self.owner_token_available,
            self.root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationRealCloneArenaObjectTableAllocationProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "real_clone_arena_object_table_allocation=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} source_body_count={} source_object_count={} source_body_ids_logged={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} arena_object_table_plan_materialized={} arena_allocator_entry_available={} arena_owner_scope_available={} arena_root_scope_available={} arena_object_table_allocated={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.source_body_count,
            self.source_object_count,
            self.source_body_ids_logged,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.arena_object_table_plan_materialized,
            self.arena_allocator_entry_available,
            self.arena_owner_scope_available,
            self.arena_root_scope_available,
            self.arena_object_table_allocated,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationClonedIdentityMapFrameRetargetProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "cloned_identity_map_frame_retarget=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} arena_object_table_plan_materialized={} arena_object_table_available={} arena_object_table_entry_count={} cloned_identity_map_plan_materialized={} cloned_identity_map_available={} cloned_identity_map_entry_count={} frame_retarget_plan_materialized={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.arena_object_table_plan_materialized,
            self.arena_object_table_available,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_plan_materialized,
            self.cloned_identity_map_available,
            self.cloned_identity_map_entry_count,
            self.frame_retarget_plan_materialized,
            self.frame_retarget_requirements_satisfied,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaObjectTableProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_object_table=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} isolated_clone_arena_allocation_plan_materialized={} isolated_clone_arena_root_plan_materialized={} isolated_clone_arena_allocated={} arena_root_scope_available={} arena_object_table_plan_materialized={} arena_object_table_available={} arena_object_table_entry_count={} cloned_identity_map_available={} cloned_identity_map_entry_count={} frame_retarget_plan_materialized={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.isolated_clone_arena_allocation_plan_materialized,
            self.isolated_clone_arena_root_plan_materialized,
            self.isolated_clone_arena_allocated,
            self.arena_root_scope_available,
            self.arena_object_table_plan_materialized,
            self.arena_object_table_available,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.cloned_identity_map_entry_count,
            self.frame_retarget_plan_materialized,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaAllocationRootingProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_allocation_rooting=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} isolated_clone_arena_plan_materialized={} isolated_clone_arena_allocation_plan_materialized={} isolated_clone_arena_root_plan_materialized={} isolated_clone_arena_allocated={} arena_root_scope_available={} arena_object_table_available={} arena_object_table_entry_count={} cloned_identity_map_available={} frame_retarget_plan_materialized={} frame_retarget_executed={} isolated_run_frame_available={} source_graph_mutation_blocked={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.isolated_clone_arena_plan_materialized,
            self.isolated_clone_arena_allocation_plan_materialized,
            self.isolated_clone_arena_root_plan_materialized,
            self.isolated_clone_arena_allocated,
            self.arena_root_scope_available,
            self.arena_object_table_available,
            self.arena_object_table_entry_count,
            self.cloned_identity_map_available,
            self.frame_retarget_plan_materialized,
            self.frame_retarget_executed,
            self.isolated_run_frame_available,
            self.source_graph_mutation_blocked,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}

impl CalleeContinuationIsolatedCloneArenaSubstrateProbe {
    pub(in crate::interp) fn summary(&self) -> String {
        format!(
            "isolated_clone_arena_substrate=true prefix_backedge_pc={} continuation_pc={} object_arg_payload={} cloned_object_count={} clone_object_allocation_count={} clone_numeric_field_copy_count={} frame_local_count={} frame_param_count={} object_arg_slots={:?} numeric_arg_slots={:?} frame_retarget_plan_materialized={} frame_retarget_executed={} run_frame_execution_harness_materialized={} isolated_clone_arena_plan_materialized={} isolated_clone_arena_allocated={} arena_root_scope_available={} cloned_identity_map_available={} isolated_run_frame_available={} source_graph_mutation_blocked={} run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
            self.prefix_backedge_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.continuation_pc
                .map(|pc| pc.to_string())
                .unwrap_or_else(|| "none".to_string()),
            self.object_arg_payload,
            self.cloned_object_count,
            self.clone_object_allocation_count,
            self.clone_numeric_field_copy_count,
            self.frame_local_count,
            self.frame_param_count,
            self.object_arg_slots,
            self.numeric_arg_slots,
            self.frame_retarget_plan_materialized,
            self.frame_retarget_executed,
            self.run_frame_execution_harness_materialized,
            self.isolated_clone_arena_plan_materialized,
            self.isolated_clone_arena_allocated,
            self.arena_root_scope_available,
            self.cloned_identity_map_available,
            self.isolated_run_frame_available,
            self.source_graph_mutation_blocked,
            self.run_frame_invoked,
            self.execution_admitted,
            self.first_missing,
            self.next_missing
        )
    }
}
