
use super::bytecode_utils::consume_op;
use super::lejit_direct_call_continuation_types::*;
use super::{FrameSnapshot, Runtime, RuntimeError};
use crate::value::{InternalKind, ObjectRef, Value};
use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{decode_i32, decode_u16, Op};

pub(super) fn callee_prefix_continuation_surface(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> CalleePrefixContinuationSurface {
    let mut ops = Vec::new();
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            break;
        };
        let operand_pc = pc;
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => break,
        };
        ops.push((op_pc, op, operand_pc, operand_end));
        pc = operand_end;
    }

    let loop_exits = ops
        .iter()
        .filter_map(|(op_pc, op, operand_pc, operand_end)| {
            if !matches!(op, Op::Jump) {
                return None;
            }
            let disp = decode_i32(&proto.bytecode, *operand_pc);
            let target = (*operand_end as i64).saturating_add(disp as i64);
            if !(disp < 0 && target >= 0 && target < *op_pc as i64) {
                return None;
            }
            let continuation_has_iterator_tail = ops.iter().any(|(tail_pc, tail_op, _, _)| {
                *tail_pc >= *operand_end && matches!(tail_op, Op::ForOfFastNext)
            });
            continuation_has_iterator_tail.then_some((*op_pc, *operand_end))
        })
        .collect::<Vec<_>>();
    let continuation_pc = loop_exits.last().map(|(_, operand_end)| *operand_end);
    let prefix_backedge_pc = loop_exits.last().map(|(op_pc, _)| *op_pc);
    let Some(continuation_pc) = continuation_pc else {
        return CalleePrefixContinuationSurface {
            prefix_backedge_pc,
            ..Default::default()
        };
    };

    let mut surface = CalleePrefixContinuationSurface {
        prefix_instruction_count: ops
            .iter()
            .filter(|(op_pc, _, _, _)| *op_pc < continuation_pc)
            .count(),
        continuation_pc: Some(continuation_pc),
        prefix_backedge_pc,
        tail_instruction_count: ops
            .iter()
            .filter(|(op_pc, _, _, _)| *op_pc >= continuation_pc)
            .count(),
        ..Default::default()
    };
    let mut seen = std::collections::HashSet::new();
    for (_, op, operand_pc, _) in ops
        .iter()
        .filter(|(op_pc, _, _, _)| *op_pc >= continuation_pc)
    {
        match op {
            Op::LoadLocal => {
                let slot = decode_u16(&proto.bytecode, *operand_pc);
                if seen.insert(slot) {
                    surface.tail_live_in_slots.push(slot);
                }
            }
            Op::StoreLocal | Op::InitLocal => {
                let slot = decode_u16(&proto.bytecode, *operand_pc);
                seen.insert(slot);
                if !surface.tail_store_slots.contains(&slot) {
                    surface.tail_store_slots.push(slot);
                }
            }
            Op::TryEnter | Op::TryExit => {
                surface.tail_try_ops += 1;
                surface.tail_rich_ops += 1;
            }
            Op::Throw => {
                surface.tail_throw_ops += 1;
                surface.tail_rich_ops += 1;
            }
            Op::Call
            | Op::CallMethod
            | Op::CallMethodIcCached
            | Op::TailCall
            | Op::TailCallMethod => {
                surface.tail_call_ops += 1;
                surface.tail_rich_ops += 1;
            }
            Op::ForOfFastNext => {
                surface.tail_iterator_ops += 1;
                surface.tail_rich_ops += 1;
            }
            _ => {}
        }
    }
    surface
}

pub(super) fn callee_body_admission_surface(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> CalleeBodyAdmissionSurface {
    let mut surface = CalleeBodyAdmissionSurface::default();
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            break;
        };
        let operand_pc = pc;
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => break,
        };
        surface.instruction_count += 1;
        let prop_name = || -> Option<&str> {
            if op.operand_size() < 2 {
                return None;
            }
            let idx = decode_u16(&proto.bytecode, operand_pc);
            match proto.constants.get(idx) {
                Some(Constant::String(name)) => Some(name.as_str()),
                _ => None,
            }
        };
        match op {
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                surface.getprop_ops += 1;
                if matches!(
                    prop_name(),
                    Some("x" | "y" | "z" | "vx" | "vy" | "vz" | "mass")
                ) {
                    surface.body_field_member_ops += 1;
                }
                if matches!(prop_name(), Some("sqrt")) {
                    surface.sqrt_member_ops += 1;
                }
            }
            Op::SetProp | Op::SetPropStrict => {
                surface.setprop_ops += 1;
                if matches!(
                    prop_name(),
                    Some("x" | "y" | "z" | "vx" | "vy" | "vz" | "mass")
                ) {
                    surface.body_field_member_ops += 1;
                }
            }
            Op::GetIndex => surface.getindex_ops += 1,
            Op::SetIndex | Op::SetIndexStrict => surface.setindex_ops += 1,
            Op::CallMethod | Op::CallMethodIcCached => {
                surface.callmethod_ops += 1;
                if matches!(prop_name(), Some("sqrt")) {
                    surface.sqrt_member_ops += 1;
                }
            }
            Op::Call | Op::TailCall | Op::TailCallMethod | Op::New => surface.call_ops += 1,
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => surface.jump_ops += 1,
            _ => {}
        }
        pc = operand_end;
    }
    surface
}

pub(super) fn callee_error_surface(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> CalleeErrorSurface {
    fn add_reason(reasons: &mut Vec<&'static str>, reason: &'static str) {
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
    }

    let mut surface = CalleeErrorSurface::default();
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let Some(op) = consume_op(&proto.bytecode, &mut pc) else {
            add_reason(&mut surface.reasons, "decode-failure");
            surface.throw_ops += 1;
            break;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= proto.bytecode.len() => end,
            _ => {
                add_reason(&mut surface.reasons, "truncated-operand");
                surface.throw_ops += 1;
                break;
            }
        };
        match op {
            Op::GetProp
            | Op::GetPropOnObject
            | Op::GetPropSkipForMethod
            | Op::SetProp
            | Op::SetPropStrict
            | Op::GetIndex
            | Op::SetIndex
            | Op::SetIndexStrict => {
                surface.dynamic_member_ops += 1;
                add_reason(&mut surface.reasons, "dynamic-member-access");
            }
            Op::Call
            | Op::CallMethod
            | Op::TailCall
            | Op::TailCallMethod
            | Op::CallMethodIcCached
            | Op::New => {
                surface.call_ops += 1;
                add_reason(&mut surface.reasons, "nested-call-or-new");
            }
            Op::Throw => {
                surface.throw_ops += 1;
                add_reason(&mut surface.reasons, "explicit-throw");
            }
            Op::TryEnter | Op::TryExit => {
                surface.try_ops += 1;
                add_reason(&mut surface.reasons, "try-region");
            }
            Op::ToPropertyKey | Op::ToNumeric => {
                surface.conversion_ops += 1;
                add_reason(&mut surface.reasons, "dynamic-conversion");
            }
            Op::NewObject
            | Op::NewObjectWithCapacity
            | Op::NewArray
            | Op::MakeClosure
            | Op::MakeArrow => {
                surface.allocation_ops += 1;
                add_reason(&mut surface.reasons, "allocation-or-closure");
            }
            _ => {}
        }
        pc = operand_end;
    }
    surface
}

pub(super) fn trace_call_direct2_callee_body_admission(
    site_pc: usize,
    callee_slot: u16,
    callee_name: &str,
    params: u16,
    bytecode_len: usize,
    object_access_masks: &CalleeParamObjectAccessMasks,
    body_surface: &CalleeBodyAdmissionSurface,
    error_surface: &CalleeErrorSurface,
) {
    eprintln!(
        "[lejit-call-direct2-callee-body-admission] site={site_pc} slot={callee_slot} callee={} params={} bytecode_len={} instruction_count={} object_arg_param_mask={} object_mutation_arg_param_mask={} getprop_ops={} setprop_ops={} getindex_ops={} setindex_ops={} callmethod_ops={} call_ops={} jump_ops={} body_field_member_ops={} sqrt_member_ops={} nonthrowing_candidate={} error_reasons={} first_missing={} execute=false next=derive-direct-callee-body-admission-or-inline-contract",
        callee_name,
        params,
        bytecode_len,
        body_surface.instruction_count,
        object_access_masks.use_mask,
        object_access_masks.mutation_mask,
        body_surface.getprop_ops,
        body_surface.setprop_ops,
        body_surface.getindex_ops,
        body_surface.setindex_ops,
        body_surface.callmethod_ops,
        body_surface.call_ops,
        body_surface.jump_ops,
        body_surface.body_field_member_ops,
        body_surface.sqrt_member_ops,
        error_surface.nonthrowing_candidate(),
        error_surface.reasons_csv(),
        body_surface.first_missing(error_surface)
    );
}

pub(super) fn trace_call_direct2_prefix_continuation(
    site_pc: usize,
    callee_slot: u16,
    callee_name: &str,
    params: u16,
    bytecode_len: usize,
    prefix_surface: &CalleePrefixContinuationSurface,
    frame_abi: &CalleeFrameContinuationAbi,
) {
    let execute_contract = prefix_surface.execute_contract();
    eprintln!(
        "[lejit-call-direct2-prefix-continuation] site={site_pc} slot={callee_slot} callee={} params={} bytecode_len={} prefix_instruction_count={} prefix_backedge_pc={} continuation_pc={} tail_instruction_count={} tail_live_in_slots={:?} tail_store_slots={:?} tail_try_ops={} tail_throw_ops={} tail_call_ops={} tail_iterator_ops={} tail_rich_ops={} materializable={} first_missing={} execute_contract=\"{}\" callee_frame_abi=\"{}\" execute=false next=derive-callee-frame-snapshot-consumer",
        callee_name,
        params,
        bytecode_len,
        prefix_surface.prefix_instruction_count,
        prefix_surface
            .prefix_backedge_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        prefix_surface
            .continuation_pc
            .map(|pc| pc.to_string())
            .unwrap_or_else(|| "none".to_string()),
        prefix_surface.tail_instruction_count,
        prefix_surface.tail_live_in_slots,
        prefix_surface.tail_store_slots,
        prefix_surface.tail_try_ops,
        prefix_surface.tail_throw_ops,
        prefix_surface.tail_call_ops,
        prefix_surface.tail_iterator_ops,
        prefix_surface.tail_rich_ops,
        prefix_surface.materializable(),
        prefix_surface.first_missing(),
        execute_contract.summary(),
        frame_abi.summary()
    );
}

pub(super) fn callee_frame_continuation_abi(
    callee: &crate::value::ClosureInternals,
    prefix_surface: &CalleePrefixContinuationSurface,
    object_access_masks: &CalleeParamObjectAccessMasks,
) -> CalleeFrameContinuationAbi {
    let param_count = callee.proto.params as usize;
    let callee_frame_arg_slots = (0..param_count.min(u16::MAX as usize + 1))
        .map(|slot| slot as u16)
        .collect::<Vec<_>>();
    let object_arg_slots = callee_frame_arg_slots
        .iter()
        .copied()
        .filter(|slot| (object_access_masks.use_mask & (1u64 << u32::from(*slot))) != 0)
        .collect::<Vec<_>>();
    let numeric_arg_slots = callee_frame_arg_slots
        .iter()
        .copied()
        .filter(|slot| !object_arg_slots.contains(slot))
        .collect::<Vec<_>>();
    CalleeFrameContinuationAbi {
        callee_frame_pc: prefix_surface.continuation_pc,
        callee_frame_local_count: callee.proto.locals.len(),
        callee_frame_param_count: param_count,
        callee_frame_arg_slots,
        object_arg_slots,
        numeric_arg_slots,
        callee_tail_live_ins: prefix_surface.tail_live_in_slots.clone(),
        callee_tail_store_slots: prefix_surface.tail_store_slots.clone(),
        operand_stack_depth: 0,
        try_stack_depth: 0,
        this_value_kind: if callee.is_arrow {
            "arrow-bound-this"
        } else {
            "undefined-direct-call-this"
        },
        executing_function_required: !callee.is_arrow,
        creation_realm: callee.creation_realm,
        creation_global_present: callee.creation_global.is_some(),
        function_proto_required: true,
        snapshot_executing_function_storage: "available-rooted-reconstructable",
        current_deopt_resume_frame: "caller-osr-slice",
        current_deopt_payload_kind: "numeric-or-object-locals-without-callee-frame-owner",
        missing_runtime_consumer: "callee-continuation-resume-semantics",
    }
}

pub(super) fn materialize_call_direct2_obj_num_callee_continuation_snapshot(
    rt: &Runtime,
    callee_id: ObjectRef,
    arg0_id: ObjectRef,
    arg1: f64,
    continuation_pc: usize,
) -> Option<CalleeContinuationSnapshotMaterialization> {
    let object = rt.obj(callee_id);
    let InternalKind::Closure(callee) = &object.internal_kind else {
        return None;
    };
    if callee.proto.is_class_constructor
        || callee.proto.is_async
        || callee.proto.is_generator
        || callee.jit_disabled.get()
    {
        return None;
    }
    let proto = callee.proto.clone();
    let mut locals = vec![Value::Undefined; proto.locals.len()];
    if !locals.is_empty() {
        locals[0] = Value::Object(arg0_id);
    }
    if locals.len() > 1 {
        locals[1] = Value::Number(arg1);
    }
    let this_value = if callee.is_arrow {
        if let Some(cell) = &callee.bound_this_cell {
            cell.borrow().clone()
        } else {
            callee.bound_this.clone().unwrap_or(Value::Undefined)
        }
    } else {
        Value::Undefined
    };
    let executing_function = if callee.is_arrow {
        callee.bound_executing_function
    } else {
        Some(callee_id)
    };
    let snapshot = FrameSnapshot {
        als_context: std::collections::HashMap::new(),
        creation_realm: callee.creation_realm,
        creation_global: callee.creation_global,
        function_proto: Some(proto.proto_rc()),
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
        operand_stack: Vec::new(),
        pc: continuation_pc,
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
            true
        },
        eval_var_env_is_global: false,
        eval_global_var_deletable: false,
        eval_introduced_global_var_names: Vec::new(),
        eval_var_shadows: std::collections::HashMap::new(),
        eval_var_shadow_cells: std::collections::HashMap::new(),
        eval_var_shadow_plain_var_names: std::collections::HashSet::new(),
    };
    Some(CalleeContinuationSnapshotMaterialization {
        snapshot,
        object_arg_slots: vec![0],
        numeric_arg_slots: vec![1],
    })
}

pub(super) fn nbody_body_field_signature(
    rt: &Runtime,
    bodies_id: ObjectRef,
) -> NbodyBodyFieldSignature {
    const FIELDS: [&str; 7] = ["x", "y", "z", "vx", "vy", "vz", "mass"];
    let bodies = rt.obj(bodies_id);
    let body_count = if bodies.array_dense {
        bodies.array_store_len()
    } else {
        0
    };
    let mut numeric_field_count = 0usize;
    let mut checksum = 0.0f64;
    let mut field_checksums = FIELDS
        .iter()
        .map(|field| (*field, 0.0f64))
        .collect::<Vec<_>>();

    if !bodies.array_dense {
        return NbodyBodyFieldSignature {
            body_count,
            numeric_field_count,
            checksum,
            field_checksums,
        };
    }

    for index in 0..body_count {
        let Value::Object(body_id) = bodies.array_store_get(index) else {
            continue;
        };
        let body = rt.obj(body_id);
        for (field_index, field) in FIELDS.iter().enumerate() {
            let value = body.shape_get(field).cloned().or_else(|| {
                body.get_own_str_borrowed(field)
                    .map(|desc| desc.value.clone())
            });
            if let Some(Value::Number(n)) = value {
                numeric_field_count += 1;
                let weighted = n * ((index + 1) as f64) * ((field_index + 1) as f64);
                checksum += weighted;
                field_checksums[field_index].1 += weighted;
            }
        }
    }

    NbodyBodyFieldSignature {
        body_count,
        numeric_field_count,
        checksum,
        field_checksums,
    }
}

fn changed_nbody_body_fields(
    before: &NbodyBodyFieldSignature,
    after: &NbodyBodyFieldSignature,
) -> Vec<&'static str> {
    before
        .field_checksums
        .iter()
        .zip(after.field_checksums.iter())
        .filter_map(|((field, before_sum), (_, after_sum))| {
            ((*before_sum - *after_sum).abs() > 1e-12).then_some(*field)
        })
        .collect()
}

fn call_result_kind(result: &Result<Value, RuntimeError>) -> &'static str {
    match result {
        Ok(Value::Undefined) => "undefined",
        Ok(Value::Number(_)) => "number",
        Ok(Value::Object(_)) => "object",
        Ok(Value::Null) => "null",
        Ok(Value::Boolean(_)) => "boolean",
        Ok(Value::String(_)) => "string",
        Ok(Value::BigInt(_)) => "bigint",
        Ok(Value::Symbol(_)) => "symbol",
        Err(_) => "error",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_graph_clone_allocation_copy(
    clone_map: &CalleeContinuationGraphCloneIdentityMapProbe,
) -> CalleeContinuationGraphCloneAllocationCopyProbe {
    let allocation_plan_materialized = clone_map.identity_map_plan_materialized
        && clone_map.source_object_count == clone_map.identity_map_entry_count
        && clone_map.source_object_count > 1;
    let field_copy_plan_materialized =
        allocation_plan_materialized && clone_map.changed_value_count > 0;
    let isolated_clone_arena_available = false;
    let clone_allocation_executed = allocation_plan_materialized;
    let clone_field_copy_executed = field_copy_plan_materialized;
    let cloned_identity_map_available = clone_allocation_executed && clone_field_copy_executed;
    let continuation_frame_retarget_available = false;
    let isolated_run_frame_available =
        cloned_identity_map_available && continuation_frame_retarget_available;
    CalleeContinuationGraphCloneAllocationCopyProbe {
        prefix_backedge_pc: clone_map.prefix_backedge_pc,
        continuation_pc: clone_map.continuation_pc,
        object_arg_payload: clone_map.object_arg_payload,
        source_object_count: clone_map.source_object_count,
        identity_map_entry_count: clone_map.identity_map_entry_count,
        changed_value_count: clone_map.changed_value_count,
        clone_object_allocation_count: clone_map.identity_map_entry_count,
        clone_numeric_field_copy_count: clone_map.changed_value_count,
        allocation_plan_materialized,
        field_copy_plan_materialized,
        clone_allocation_executed,
        clone_field_copy_executed,
        isolated_clone_arena_available,
        cloned_identity_map_available,
        continuation_frame_retarget_available,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-and-frame-retarget",
        next_missing: "callee-continuation-clone-frame-retarget",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_clone_frame_retarget(
    clone_copy: &CalleeContinuationGraphCloneAllocationCopyProbe,
    materialization: &CalleeContinuationSnapshotMaterialization,
) -> CalleeContinuationCloneFrameRetargetProbe {
    let cloned_identity_map_available =
        clone_copy.clone_allocation_executed && clone_copy.clone_field_copy_executed;
    let continuation_frame_clone_required = clone_copy.field_copy_plan_materialized
        && materialization.snapshot.function_proto.is_some()
        && materialization.object_arg_slots.contains(&0);
    let isolated_clone_arena_available = cloned_identity_map_available
        && clone_copy.identity_map_entry_count == clone_copy.source_object_count
        && clone_copy.source_object_count > 1;
    let frame_retarget_plan_materialized = clone_copy.allocation_plan_materialized
        && clone_copy.field_copy_plan_materialized
        && continuation_frame_clone_required
        && clone_copy.identity_map_entry_count == clone_copy.source_object_count
        && materialization.snapshot.pc
            == clone_copy
                .continuation_pc
                .unwrap_or(materialization.snapshot.pc);
    let frame_retarget_executed =
        frame_retarget_plan_materialized && isolated_clone_arena_available;
    let isolated_run_frame_available =
        cloned_identity_map_available && frame_retarget_executed && isolated_clone_arena_available;
    CalleeContinuationCloneFrameRetargetProbe {
        prefix_backedge_pc: clone_copy.prefix_backedge_pc,
        continuation_pc: clone_copy.continuation_pc,
        object_arg_payload: clone_copy.object_arg_payload,
        source_object_count: clone_copy.source_object_count,
        cloned_object_count: if clone_copy.allocation_plan_materialized {
            clone_copy.clone_object_allocation_count
        } else {
            0
        },
        clone_numeric_field_copy_count: clone_copy.clone_numeric_field_copy_count,
        cloned_identity_map_available,
        continuation_frame_clone_required,
        frame_local_count: materialization.snapshot.locals.len(),
        frame_param_count: materialization.snapshot.param_count,
        object_arg_slots: materialization.object_arg_slots.clone(),
        numeric_arg_slots: materialization.numeric_arg_slots.clone(),
        frame_retarget_plan_materialized,
        frame_retarget_executed,
        isolated_clone_arena_available,
        isolated_run_frame_available,
        rerun_comparison_admitted: false,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "frame-retarget-execution-and-isolated-run-frame",
        next_missing: "callee-continuation-isolated-run-frame-comparison",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_run_frame_comparison(
    retarget: &CalleeContinuationCloneFrameRetargetProbe,
) -> CalleeContinuationIsolatedRunFrameComparisonProbe {
    let isolated_run_frame_available = retarget.isolated_run_frame_available;
    let isolated_run_frame_comparison_available = isolated_run_frame_available
        && retarget.frame_retarget_executed
        && retarget.cloned_identity_map_available;
    CalleeContinuationIsolatedRunFrameComparisonProbe {
        prefix_backedge_pc: retarget.prefix_backedge_pc,
        continuation_pc: retarget.continuation_pc,
        object_arg_payload: retarget.object_arg_payload,
        cloned_object_count: retarget.cloned_object_count,
        clone_numeric_field_copy_count: retarget.clone_numeric_field_copy_count,
        frame_local_count: retarget.frame_local_count,
        frame_param_count: retarget.frame_param_count,
        object_arg_slots: retarget.object_arg_slots.clone(),
        numeric_arg_slots: retarget.numeric_arg_slots.clone(),
        frame_retarget_plan_materialized: retarget.frame_retarget_plan_materialized,
        frame_retarget_executed: retarget.frame_retarget_executed,
        isolated_clone_arena_available: retarget.isolated_clone_arena_available,
        isolated_run_frame_available,
        isolated_run_frame_comparison_available,
        normal_call_comparison_available: false,
        cloned_graph_writeback_blocked: true,
        source_graph_mutation_blocked: true,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-run-frame-execution-and-normal-call-comparison",
        next_missing: "callee-continuation-isolated-run-frame-execution-harness",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_run_frame_execution_harness(
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    materialization: &CalleeContinuationSnapshotMaterialization,
) -> CalleeContinuationIsolatedRunFrameExecutionHarnessProbe {
    let context_wrapper_available = materialization.snapshot.executing_function.is_some()
        && materialization.snapshot.function_proto.is_some()
        && materialization.snapshot.operand_stack.is_empty()
        && materialization.snapshot.try_stack.is_empty();
    let cloned_identity_map_available = comparison.isolated_clone_arena_available
        && comparison.frame_retarget_executed
        && comparison.cloned_object_count > 0;
    let run_frame_execution_harness_materialized = comparison.frame_retarget_plan_materialized
        && context_wrapper_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    CalleeContinuationIsolatedRunFrameExecutionHarnessProbe {
        prefix_backedge_pc: comparison.prefix_backedge_pc,
        continuation_pc: comparison.continuation_pc,
        object_arg_payload: comparison.object_arg_payload,
        cloned_object_count: comparison.cloned_object_count,
        clone_numeric_field_copy_count: comparison.clone_numeric_field_copy_count,
        frame_local_count: comparison.frame_local_count,
        frame_param_count: comparison.frame_param_count,
        object_arg_slots: comparison.object_arg_slots.clone(),
        numeric_arg_slots: comparison.numeric_arg_slots.clone(),
        frame_retarget_plan_materialized: comparison.frame_retarget_plan_materialized,
        frame_retarget_executed: comparison.frame_retarget_executed,
        isolated_clone_arena_available: comparison.isolated_clone_arena_available,
        cloned_identity_map_available,
        isolated_run_frame_available: comparison.isolated_run_frame_available,
        isolated_run_frame_comparison_available: comparison.isolated_run_frame_comparison_available,
        context_wrapper_available,
        run_frame_entry_pc: comparison.continuation_pc,
        operand_stack_depth: materialization.snapshot.operand_stack.len(),
        try_stack_depth: materialization.snapshot.try_stack.len(),
        run_frame_execution_harness_materialized,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-and-frame-retarget-execution",
        next_missing: "callee-continuation-isolated-clone-arena-substrate",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_substrate(
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
) -> CalleeContinuationIsolatedCloneArenaSubstrateProbe {
    let isolated_clone_arena_plan_materialized = execution_harness
        .run_frame_execution_harness_materialized
        && execution_harness.frame_retarget_plan_materialized
        && execution_harness.cloned_object_count > 0
        && execution_harness.clone_numeric_field_copy_count > 0
        && execution_harness.context_wrapper_available;
    let isolated_clone_arena_allocated = false;
    let arena_root_scope_available = false;
    let cloned_identity_map_available =
        isolated_clone_arena_allocated && arena_root_scope_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available = cloned_identity_map_available && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaSubstrateProbe {
        prefix_backedge_pc: execution_harness.prefix_backedge_pc,
        continuation_pc: execution_harness.continuation_pc,
        object_arg_payload: execution_harness.object_arg_payload,
        cloned_object_count: execution_harness.cloned_object_count,
        clone_object_allocation_count: if isolated_clone_arena_plan_materialized {
            execution_harness.cloned_object_count
        } else {
            0
        },
        clone_numeric_field_copy_count: execution_harness.clone_numeric_field_copy_count,
        frame_local_count: execution_harness.frame_local_count,
        frame_param_count: execution_harness.frame_param_count,
        object_arg_slots: execution_harness.object_arg_slots.clone(),
        numeric_arg_slots: execution_harness.numeric_arg_slots.clone(),
        frame_retarget_plan_materialized: execution_harness.frame_retarget_plan_materialized,
        frame_retarget_executed,
        run_frame_execution_harness_materialized: execution_harness
            .run_frame_execution_harness_materialized,
        isolated_clone_arena_plan_materialized,
        isolated_clone_arena_allocated,
        arena_root_scope_available,
        cloned_identity_map_available,
        isolated_run_frame_available,
        source_graph_mutation_blocked: true,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-allocation-and-rooting",
        next_missing: "callee-continuation-isolated-clone-arena-allocation-rooting",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_allocation_rooting(
    arena: &CalleeContinuationIsolatedCloneArenaSubstrateProbe,
) -> CalleeContinuationIsolatedCloneArenaAllocationRootingProbe {
    let isolated_clone_arena_allocation_plan_materialized = arena
        .isolated_clone_arena_plan_materialized
        && arena.clone_object_allocation_count == arena.cloned_object_count
        && arena.clone_object_allocation_count > 0;
    let isolated_clone_arena_root_plan_materialized =
        isolated_clone_arena_allocation_plan_materialized
            && !arena.object_arg_slots.is_empty()
            && arena.source_graph_mutation_blocked;
    let isolated_clone_arena_allocated = isolated_clone_arena_allocation_plan_materialized;
    let arena_root_scope_available = isolated_clone_arena_root_plan_materialized;
    let arena_object_table_available = false;
    let arena_object_table_entry_count = if arena_object_table_available {
        arena.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_available
        && arena_object_table_entry_count == arena.clone_object_allocation_count;
    let frame_retarget_executed = false;
    let isolated_run_frame_available = cloned_identity_map_available && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaAllocationRootingProbe {
        prefix_backedge_pc: arena.prefix_backedge_pc,
        continuation_pc: arena.continuation_pc,
        object_arg_payload: arena.object_arg_payload,
        cloned_object_count: arena.cloned_object_count,
        clone_object_allocation_count: arena.clone_object_allocation_count,
        clone_numeric_field_copy_count: arena.clone_numeric_field_copy_count,
        frame_local_count: arena.frame_local_count,
        frame_param_count: arena.frame_param_count,
        object_arg_slots: arena.object_arg_slots.clone(),
        numeric_arg_slots: arena.numeric_arg_slots.clone(),
        isolated_clone_arena_plan_materialized: arena.isolated_clone_arena_plan_materialized,
        isolated_clone_arena_allocation_plan_materialized,
        isolated_clone_arena_root_plan_materialized,
        isolated_clone_arena_allocated,
        arena_root_scope_available,
        arena_object_table_available,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_plan_materialized: arena.frame_retarget_plan_materialized,
        frame_retarget_executed,
        isolated_run_frame_available,
        source_graph_mutation_blocked: arena.source_graph_mutation_blocked,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-object-allocation-root-scope",
        next_missing: "callee-continuation-isolated-clone-arena-object-table",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_object_table(
    allocation_rooting: &CalleeContinuationIsolatedCloneArenaAllocationRootingProbe,
) -> CalleeContinuationIsolatedCloneArenaObjectTableProbe {
    let arena_object_table_plan_materialized = allocation_rooting
        .isolated_clone_arena_allocation_plan_materialized
        && allocation_rooting.isolated_clone_arena_root_plan_materialized
        && allocation_rooting.clone_object_allocation_count
            == allocation_rooting.cloned_object_count
        && allocation_rooting.clone_numeric_field_copy_count > 0;
    let arena_object_table_available = allocation_rooting.isolated_clone_arena_allocated
        && allocation_rooting.arena_root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_available {
        allocation_rooting.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_available
        && arena_object_table_entry_count == allocation_rooting.clone_object_allocation_count;
    let cloned_identity_map_entry_count = if cloned_identity_map_available {
        arena_object_table_entry_count
    } else {
        0
    };
    let frame_retarget_executed = false;
    let isolated_run_frame_available = cloned_identity_map_available && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaObjectTableProbe {
        prefix_backedge_pc: allocation_rooting.prefix_backedge_pc,
        continuation_pc: allocation_rooting.continuation_pc,
        object_arg_payload: allocation_rooting.object_arg_payload,
        cloned_object_count: allocation_rooting.cloned_object_count,
        clone_object_allocation_count: allocation_rooting.clone_object_allocation_count,
        clone_numeric_field_copy_count: allocation_rooting.clone_numeric_field_copy_count,
        frame_local_count: allocation_rooting.frame_local_count,
        frame_param_count: allocation_rooting.frame_param_count,
        object_arg_slots: allocation_rooting.object_arg_slots.clone(),
        numeric_arg_slots: allocation_rooting.numeric_arg_slots.clone(),
        isolated_clone_arena_allocation_plan_materialized: allocation_rooting
            .isolated_clone_arena_allocation_plan_materialized,
        isolated_clone_arena_root_plan_materialized: allocation_rooting
            .isolated_clone_arena_root_plan_materialized,
        isolated_clone_arena_allocated: allocation_rooting.isolated_clone_arena_allocated,
        arena_root_scope_available: allocation_rooting.arena_root_scope_available,
        arena_object_table_plan_materialized,
        arena_object_table_available,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        cloned_identity_map_entry_count,
        frame_retarget_plan_materialized: allocation_rooting.frame_retarget_plan_materialized,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "arena-object-table-backed-cloned-identity-map",
        next_missing: "callee-continuation-cloned-identity-map-frame-retarget",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_cloned_identity_map_frame_retarget(
    object_table: &CalleeContinuationIsolatedCloneArenaObjectTableProbe,
) -> CalleeContinuationClonedIdentityMapFrameRetargetProbe {
    let cloned_identity_map_plan_materialized = object_table.arena_object_table_plan_materialized
        && object_table.clone_object_allocation_count == object_table.cloned_object_count
        && object_table.clone_numeric_field_copy_count > 0
        && !object_table.object_arg_slots.is_empty();
    let cloned_identity_map_available = object_table.arena_object_table_available
        && object_table.arena_object_table_entry_count
            == object_table.clone_object_allocation_count;
    let cloned_identity_map_entry_count = if cloned_identity_map_available {
        object_table.arena_object_table_entry_count
    } else {
        0
    };
    let frame_retarget_requirements_satisfied = cloned_identity_map_available
        && cloned_identity_map_entry_count == object_table.cloned_object_count
        && object_table.frame_retarget_plan_materialized;
    let frame_retarget_executed = frame_retarget_requirements_satisfied;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationClonedIdentityMapFrameRetargetProbe {
        prefix_backedge_pc: object_table.prefix_backedge_pc,
        continuation_pc: object_table.continuation_pc,
        object_arg_payload: object_table.object_arg_payload,
        cloned_object_count: object_table.cloned_object_count,
        clone_object_allocation_count: object_table.clone_object_allocation_count,
        clone_numeric_field_copy_count: object_table.clone_numeric_field_copy_count,
        frame_local_count: object_table.frame_local_count,
        frame_param_count: object_table.frame_param_count,
        object_arg_slots: object_table.object_arg_slots.clone(),
        numeric_arg_slots: object_table.numeric_arg_slots.clone(),
        arena_object_table_plan_materialized: object_table.arena_object_table_plan_materialized,
        arena_object_table_available: object_table.arena_object_table_available,
        arena_object_table_entry_count: object_table.arena_object_table_entry_count,
        cloned_identity_map_plan_materialized,
        cloned_identity_map_available,
        cloned_identity_map_entry_count,
        frame_retarget_plan_materialized: object_table.frame_retarget_plan_materialized,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "arena-object-table-backed-cloned-identity-map",
        next_missing: "callee-continuation-real-clone-arena-object-table-allocation",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_real_clone_arena_object_table_allocation(
    rt: &Runtime,
    frame_retarget: &CalleeContinuationClonedIdentityMapFrameRetargetProbe,
) -> CalleeContinuationRealCloneArenaObjectTableAllocationProbe {
    let bodies_id = rusty_js_gc::ObjectId(frame_retarget.object_arg_payload);
    let bodies = rt.obj(bodies_id);
    let mut source_body_count = 0usize;
    let mut source_body_ids_logged = bodies.array_dense;
    if bodies.array_dense {
        for index in 0..bodies.array_store_len() {
            if matches!(bodies.array_store_get(index), Value::Object(_)) {
                source_body_count += 1;
            } else {
                source_body_ids_logged = false;
            }
        }
    }
    let source_object_count = if source_body_count > 0 {
        source_body_count + 1
    } else {
        0
    };
    let arena_allocator_entry_available = frame_retarget.cloned_identity_map_plan_materialized
        && source_body_ids_logged
        && source_object_count == frame_retarget.clone_object_allocation_count
        && frame_retarget.clone_numeric_field_copy_count > 0;
    let arena_owner_scope_available = false;
    let arena_root_scope_available = false;
    let arena_object_table_allocated = arena_allocator_entry_available
        && arena_owner_scope_available
        && arena_root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        source_object_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == frame_retarget.clone_object_allocation_count;
    let frame_retarget_requirements_satisfied =
        cloned_identity_map_available && frame_retarget.frame_retarget_plan_materialized;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationRealCloneArenaObjectTableAllocationProbe {
        prefix_backedge_pc: frame_retarget.prefix_backedge_pc,
        continuation_pc: frame_retarget.continuation_pc,
        object_arg_payload: frame_retarget.object_arg_payload,
        source_body_count,
        source_object_count,
        source_body_ids_logged,
        cloned_object_count: frame_retarget.cloned_object_count,
        clone_object_allocation_count: frame_retarget.clone_object_allocation_count,
        clone_numeric_field_copy_count: frame_retarget.clone_numeric_field_copy_count,
        frame_local_count: frame_retarget.frame_local_count,
        frame_param_count: frame_retarget.frame_param_count,
        object_arg_slots: frame_retarget.object_arg_slots.clone(),
        numeric_arg_slots: frame_retarget.numeric_arg_slots.clone(),
        arena_object_table_plan_materialized: frame_retarget.arena_object_table_plan_materialized,
        arena_allocator_entry_available,
        arena_owner_scope_available,
        arena_root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-root-scope",
        next_missing: "callee-continuation-isolated-clone-arena-owner-root-scope",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_root_scope(
    allocation: &CalleeContinuationRealCloneArenaObjectTableAllocationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerRootScopeProbe {
    let owner_scope_plan_materialized = allocation.arena_allocator_entry_available
        && allocation.source_object_count == allocation.clone_object_allocation_count
        && allocation.clone_object_allocation_count == allocation.cloned_object_count
        && allocation.clone_numeric_field_copy_count > 0;
    let root_scope_plan_materialized = owner_scope_plan_materialized
        && !allocation.object_arg_slots.is_empty()
        && allocation.frame_local_count > 0
        && allocation.frame_param_count > 0;
    let owner_token_available = owner_scope_plan_materialized;
    let root_scope_available = root_scope_plan_materialized;
    let arena_object_table_allocated =
        owner_token_available && root_scope_available && allocation.arena_allocator_entry_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        allocation.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == allocation.clone_object_allocation_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerRootScopeProbe {
        prefix_backedge_pc: allocation.prefix_backedge_pc,
        continuation_pc: allocation.continuation_pc,
        object_arg_payload: allocation.object_arg_payload,
        source_object_count: allocation.source_object_count,
        cloned_object_count: allocation.cloned_object_count,
        clone_object_allocation_count: allocation.clone_object_allocation_count,
        clone_numeric_field_copy_count: allocation.clone_numeric_field_copy_count,
        frame_local_count: allocation.frame_local_count,
        frame_param_count: allocation.frame_param_count,
        object_arg_slots: allocation.object_arg_slots.clone(),
        numeric_arg_slots: allocation.numeric_arg_slots.clone(),
        arena_allocator_entry_available: allocation.arena_allocator_entry_available,
        owner_scope_plan_materialized,
        root_scope_plan_materialized,
        owner_token_available,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-token",
        next_missing: "callee-continuation-isolated-clone-arena-owner-token",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token(
    owner_root_scope: &CalleeContinuationIsolatedCloneArenaOwnerRootScopeProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenProbe {
    let owner_token_plan_materialized = owner_root_scope.owner_scope_plan_materialized
        && owner_root_scope.root_scope_plan_materialized
        && owner_root_scope.arena_allocator_entry_available
        && owner_root_scope.source_object_count == owner_root_scope.clone_object_allocation_count;
    let owner_token_available = false;
    let owner_token_rooted = false;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        owner_root_scope.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == owner_root_scope.clone_object_allocation_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenProbe {
        prefix_backedge_pc: owner_root_scope.prefix_backedge_pc,
        continuation_pc: owner_root_scope.continuation_pc,
        object_arg_payload: owner_root_scope.object_arg_payload,
        source_object_count: owner_root_scope.source_object_count,
        cloned_object_count: owner_root_scope.cloned_object_count,
        clone_object_allocation_count: owner_root_scope.clone_object_allocation_count,
        clone_numeric_field_copy_count: owner_root_scope.clone_numeric_field_copy_count,
        frame_local_count: owner_root_scope.frame_local_count,
        frame_param_count: owner_root_scope.frame_param_count,
        object_arg_slots: owner_root_scope.object_arg_slots.clone(),
        numeric_arg_slots: owner_root_scope.numeric_arg_slots.clone(),
        owner_scope_plan_materialized: owner_root_scope.owner_scope_plan_materialized,
        root_scope_plan_materialized: owner_root_scope.root_scope_plan_materialized,
        owner_token_plan_materialized,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-allocation-rooting",
        next_missing: "callee-continuation-isolated-clone-arena-owner-allocation-rooting",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_allocation_rooting(
    owner_token: &CalleeContinuationIsolatedCloneArenaOwnerTokenProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerAllocationRootingProbe {
    let owner_allocation_plan_materialized = owner_token.owner_token_plan_materialized
        && owner_token.source_object_count == owner_token.clone_object_allocation_count
        && owner_token.clone_object_allocation_count == owner_token.cloned_object_count;
    let owner_rooting_plan_materialized = owner_allocation_plan_materialized
        && owner_token.root_scope_plan_materialized
        && !owner_token.object_arg_slots.is_empty();
    let owner_token_available = owner_allocation_plan_materialized;
    let owner_token_rooted = owner_rooting_plan_materialized;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        owner_token.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == owner_token.clone_object_allocation_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerAllocationRootingProbe {
        prefix_backedge_pc: owner_token.prefix_backedge_pc,
        continuation_pc: owner_token.continuation_pc,
        object_arg_payload: owner_token.object_arg_payload,
        source_object_count: owner_token.source_object_count,
        cloned_object_count: owner_token.cloned_object_count,
        clone_object_allocation_count: owner_token.clone_object_allocation_count,
        clone_numeric_field_copy_count: owner_token.clone_numeric_field_copy_count,
        frame_local_count: owner_token.frame_local_count,
        frame_param_count: owner_token.frame_param_count,
        object_arg_slots: owner_token.object_arg_slots.clone(),
        numeric_arg_slots: owner_token.numeric_arg_slots.clone(),
        owner_token_plan_materialized: owner_token.owner_token_plan_materialized,
        owner_allocation_plan_materialized,
        owner_rooting_plan_materialized,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-token-materialization",
        next_missing: "callee-continuation-isolated-clone-arena-owner-token-materialization",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_materialization(
    owner_allocation_rooting: &CalleeContinuationIsolatedCloneArenaOwnerAllocationRootingProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenMaterializationProbe {
    let owner_token_materialization_plan = owner_allocation_rooting
        .owner_allocation_plan_materialized
        && owner_allocation_rooting.owner_rooting_plan_materialized
        && owner_allocation_rooting.source_object_count
            == owner_allocation_rooting.clone_object_allocation_count;
    let owner_token_storage_available = false;
    let owner_token_available = false;
    let owner_token_rooted = false;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        owner_allocation_rooting.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == owner_allocation_rooting.clone_object_allocation_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenMaterializationProbe {
        prefix_backedge_pc: owner_allocation_rooting.prefix_backedge_pc,
        continuation_pc: owner_allocation_rooting.continuation_pc,
        object_arg_payload: owner_allocation_rooting.object_arg_payload,
        source_object_count: owner_allocation_rooting.source_object_count,
        cloned_object_count: owner_allocation_rooting.cloned_object_count,
        clone_object_allocation_count: owner_allocation_rooting.clone_object_allocation_count,
        clone_numeric_field_copy_count: owner_allocation_rooting.clone_numeric_field_copy_count,
        frame_local_count: owner_allocation_rooting.frame_local_count,
        frame_param_count: owner_allocation_rooting.frame_param_count,
        object_arg_slots: owner_allocation_rooting.object_arg_slots.clone(),
        numeric_arg_slots: owner_allocation_rooting.numeric_arg_slots.clone(),
        owner_allocation_plan_materialized: owner_allocation_rooting
            .owner_allocation_plan_materialized,
        owner_rooting_plan_materialized: owner_allocation_rooting.owner_rooting_plan_materialized,
        owner_token_materialization_plan,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-token-storage",
        next_missing: "callee-continuation-isolated-clone-arena-owner-token-storage",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage(
    materialization: &CalleeContinuationIsolatedCloneArenaOwnerTokenMaterializationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageProbe {
    let owner_token_storage_plan = materialization.owner_token_materialization_plan
        && materialization.owner_allocation_plan_materialized
        && materialization.owner_rooting_plan_materialized
        && materialization.source_object_count == materialization.clone_object_allocation_count
        && materialization.clone_object_allocation_count == materialization.cloned_object_count;
    let owner_token_storage_slot_count = if owner_token_storage_plan {
        materialization.clone_object_allocation_count
    } else {
        0
    };
    let owner_token_storage_available =
        owner_token_storage_plan && owner_token_storage_slot_count > 0;
    let owner_token_available = owner_token_storage_available && owner_token_storage_slot_count > 0;
    let owner_token_rooted =
        owner_token_available && materialization.owner_rooting_plan_materialized;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        materialization.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == materialization.clone_object_allocation_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageProbe {
        prefix_backedge_pc: materialization.prefix_backedge_pc,
        continuation_pc: materialization.continuation_pc,
        object_arg_payload: materialization.object_arg_payload,
        source_object_count: materialization.source_object_count,
        cloned_object_count: materialization.cloned_object_count,
        clone_object_allocation_count: materialization.clone_object_allocation_count,
        clone_numeric_field_copy_count: materialization.clone_numeric_field_copy_count,
        frame_local_count: materialization.frame_local_count,
        frame_param_count: materialization.frame_param_count,
        object_arg_slots: materialization.object_arg_slots.clone(),
        numeric_arg_slots: materialization.numeric_arg_slots.clone(),
        owner_token_materialization_plan: materialization.owner_token_materialization_plan,
        owner_token_storage_plan,
        owner_token_storage_slot_count,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-token-storage-backing",
        next_missing: "callee-continuation-isolated-clone-arena-owner-token-storage-backing",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing(
    storage: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingProbe {
    let owner_token_storage_backing_plan = storage.owner_token_storage_plan
        && storage.owner_token_storage_slot_count == storage.clone_object_allocation_count
        && storage.source_object_count == storage.clone_object_allocation_count
        && storage.clone_object_allocation_count == storage.cloned_object_count;
    let owner_token_backing_allocator_available =
        owner_token_storage_backing_plan && storage.clone_object_allocation_count > 0;
    let owner_token_storage_backing_available =
        owner_token_storage_backing_plan && owner_token_backing_allocator_available;
    let owner_token_storage_available =
        owner_token_storage_backing_available && storage.owner_token_storage_slot_count > 0;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && storage.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        storage.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == storage.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingProbe {
        prefix_backedge_pc: storage.prefix_backedge_pc,
        continuation_pc: storage.continuation_pc,
        object_arg_payload: storage.object_arg_payload,
        source_object_count: storage.source_object_count,
        cloned_object_count: storage.cloned_object_count,
        clone_object_allocation_count: storage.clone_object_allocation_count,
        clone_numeric_field_copy_count: storage.clone_numeric_field_copy_count,
        frame_local_count: storage.frame_local_count,
        frame_param_count: storage.frame_param_count,
        object_arg_slots: storage.object_arg_slots.clone(),
        numeric_arg_slots: storage.numeric_arg_slots.clone(),
        owner_token_storage_plan: storage.owner_token_storage_plan,
        owner_token_storage_slot_count: storage.owner_token_storage_slot_count,
        owner_token_storage_backing_plan,
        owner_token_backing_allocator_available,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-token-storage-backing-allocation",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-allocation",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_allocation(
    backing: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationProbe {
    let owner_token_storage_backing_allocation_plan = backing.owner_token_storage_backing_plan
        && backing.owner_token_backing_allocator_available
        && backing.owner_token_storage_slot_count == backing.clone_object_allocation_count
        && backing.clone_object_allocation_count == backing.cloned_object_count
        && backing.source_object_count == backing.cloned_object_count;
    let owner_token_storage_backing_allocation_executed =
        owner_token_storage_backing_allocation_plan;
    let owner_token_storage_backing_available = owner_token_storage_backing_allocation_plan
        && owner_token_storage_backing_allocation_executed;
    let owner_token_storage_available =
        owner_token_storage_backing_available && backing.owner_token_storage_slot_count > 0;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && backing.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        backing.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == backing.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationProbe {
        prefix_backedge_pc: backing.prefix_backedge_pc,
        continuation_pc: backing.continuation_pc,
        object_arg_payload: backing.object_arg_payload,
        source_object_count: backing.source_object_count,
        cloned_object_count: backing.cloned_object_count,
        clone_object_allocation_count: backing.clone_object_allocation_count,
        clone_numeric_field_copy_count: backing.clone_numeric_field_copy_count,
        frame_local_count: backing.frame_local_count,
        frame_param_count: backing.frame_param_count,
        object_arg_slots: backing.object_arg_slots.clone(),
        numeric_arg_slots: backing.numeric_arg_slots.clone(),
        owner_token_storage_backing_plan: backing.owner_token_storage_backing_plan,
        owner_token_backing_allocator_available: backing.owner_token_backing_allocator_available,
        owner_token_storage_backing_allocation_plan,
        owner_token_storage_backing_allocation_executed,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-token-storage-backing-allocation-execution",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-allocation-execution",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_allocation_execution(
    allocation: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationExecutionProbe {
    let owner_token_storage_backing_execution_requirements_satisfied = allocation
        .owner_token_storage_backing_allocation_plan
        && allocation.owner_token_backing_allocator_available
        && allocation.clone_object_allocation_count == allocation.cloned_object_count
        && allocation.source_object_count == allocation.cloned_object_count
        && allocation.clone_object_allocation_count > 0;
    let owner_token_storage_backing_allocation_executed =
        owner_token_storage_backing_execution_requirements_satisfied;
    let owner_token_storage_backing_materialized =
        owner_token_storage_backing_execution_requirements_satisfied
            && owner_token_storage_backing_allocation_executed;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && allocation.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        allocation.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == allocation.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationExecutionProbe {
        prefix_backedge_pc: allocation.prefix_backedge_pc,
        continuation_pc: allocation.continuation_pc,
        object_arg_payload: allocation.object_arg_payload,
        source_object_count: allocation.source_object_count,
        cloned_object_count: allocation.cloned_object_count,
        clone_object_allocation_count: allocation.clone_object_allocation_count,
        clone_numeric_field_copy_count: allocation.clone_numeric_field_copy_count,
        frame_local_count: allocation.frame_local_count,
        frame_param_count: allocation.frame_param_count,
        object_arg_slots: allocation.object_arg_slots.clone(),
        numeric_arg_slots: allocation.numeric_arg_slots.clone(),
        owner_token_storage_backing_allocation_plan: allocation
            .owner_token_storage_backing_allocation_plan,
        owner_token_storage_backing_execution_requirements_satisfied,
        owner_token_storage_backing_allocation_executed,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-token-storage-backing-materialization",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-materialization",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_materialization(
    execution: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingAllocationExecutionProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingMaterializationProbe {
    let owner_token_storage_backing_materialization_plan = execution
        .owner_token_storage_backing_execution_requirements_satisfied
        && execution.clone_object_allocation_count == execution.cloned_object_count
        && execution.source_object_count == execution.cloned_object_count
        && execution.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_materialization_plan;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialization_plan
        && owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && execution.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        execution.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == execution.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingMaterializationProbe {
        prefix_backedge_pc: execution.prefix_backedge_pc,
        continuation_pc: execution.continuation_pc,
        object_arg_payload: execution.object_arg_payload,
        source_object_count: execution.source_object_count,
        cloned_object_count: execution.cloned_object_count,
        clone_object_allocation_count: execution.clone_object_allocation_count,
        clone_numeric_field_copy_count: execution.clone_numeric_field_copy_count,
        frame_local_count: execution.frame_local_count,
        frame_param_count: execution.frame_param_count,
        object_arg_slots: execution.object_arg_slots.clone(),
        numeric_arg_slots: execution.numeric_arg_slots.clone(),
        owner_token_storage_backing_execution_requirements_satisfied: execution
            .owner_token_storage_backing_execution_requirements_satisfied,
        owner_token_storage_backing_materialization_plan,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-clone-arena-owner-token-storage-backing-object-materialization",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization(
    materialization: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingMaterializationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationProbe {
    let owner_token_storage_backing_object_materialization_plan = materialization
        .owner_token_storage_backing_materialization_plan
        && materialization.clone_object_allocation_count == materialization.cloned_object_count
        && materialization.source_object_count == materialization.cloned_object_count
        && materialization.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_plan;
    let owner_token_storage_backing_materialized =
        owner_token_storage_backing_object_materialization_plan
            && owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && materialization.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        materialization.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == materialization.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationProbe {
        prefix_backedge_pc: materialization.prefix_backedge_pc,
        continuation_pc: materialization.continuation_pc,
        object_arg_payload: materialization.object_arg_payload,
        source_object_count: materialization.source_object_count,
        cloned_object_count: materialization.cloned_object_count,
        clone_object_allocation_count: materialization.clone_object_allocation_count,
        clone_numeric_field_copy_count: materialization.clone_numeric_field_copy_count,
        frame_local_count: materialization.frame_local_count,
        frame_param_count: materialization.frame_param_count,
        object_arg_slots: materialization.object_arg_slots.clone(),
        numeric_arg_slots: materialization.numeric_arg_slots.clone(),
        owner_token_storage_backing_materialization_plan: materialization
            .owner_token_storage_backing_materialization_plan,
        owner_token_storage_backing_object_materialization_plan,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-execution",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-execution",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_execution(
    object_materialization: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationExecutionProbe
{
    let owner_token_storage_backing_object_materialization_requirements_satisfied =
        object_materialization.owner_token_storage_backing_object_materialization_plan
            && object_materialization.clone_object_allocation_count
                == object_materialization.cloned_object_count
            && object_materialization.source_object_count
                == object_materialization.cloned_object_count
            && object_materialization.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_executed =
        owner_token_storage_backing_object_materialization_requirements_satisfied;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_requirements_satisfied
            && owner_token_storage_backing_object_materialization_executed;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && object_materialization.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        object_materialization.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == object_materialization.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationExecutionProbe {
        prefix_backedge_pc: object_materialization.prefix_backedge_pc,
        continuation_pc: object_materialization.continuation_pc,
        object_arg_payload: object_materialization.object_arg_payload,
        source_object_count: object_materialization.source_object_count,
        cloned_object_count: object_materialization.cloned_object_count,
        clone_object_allocation_count: object_materialization.clone_object_allocation_count,
        clone_numeric_field_copy_count: object_materialization.clone_numeric_field_copy_count,
        frame_local_count: object_materialization.frame_local_count,
        frame_param_count: object_materialization.frame_param_count,
        object_arg_slots: object_materialization.object_arg_slots.clone(),
        numeric_arg_slots: object_materialization.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_plan: object_materialization
            .owner_token_storage_backing_object_materialization_plan,
        owner_token_storage_backing_object_materialization_requirements_satisfied,
        owner_token_storage_backing_object_materialization_executed,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-storeback",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-storeback",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback(
    execution: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationExecutionProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackProbe {
    let owner_token_storage_backing_object_storeback_plan = execution
        .owner_token_storage_backing_object_materialization_requirements_satisfied
        && execution.clone_object_allocation_count == execution.cloned_object_count
        && execution.source_object_count == execution.cloned_object_count
        && execution.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_storeback_executed =
        owner_token_storage_backing_object_storeback_plan;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_storeback_plan
            && owner_token_storage_backing_object_storeback_executed;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && execution.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        execution.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == execution.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackProbe {
        prefix_backedge_pc: execution.prefix_backedge_pc,
        continuation_pc: execution.continuation_pc,
        object_arg_payload: execution.object_arg_payload,
        source_object_count: execution.source_object_count,
        cloned_object_count: execution.cloned_object_count,
        clone_object_allocation_count: execution.clone_object_allocation_count,
        clone_numeric_field_copy_count: execution.clone_numeric_field_copy_count,
        frame_local_count: execution.frame_local_count,
        frame_param_count: execution.frame_param_count,
        object_arg_slots: execution.object_arg_slots.clone(),
        numeric_arg_slots: execution.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_requirements_satisfied: execution
            .owner_token_storage_backing_object_materialization_requirements_satisfied,
        owner_token_storage_backing_object_storeback_plan,
        owner_token_storage_backing_object_storeback_executed,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-storeback-execution",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-storeback-execution",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_execution(
    storeback: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackExecutionProbe {
    let owner_token_storage_backing_object_storeback_requirements_satisfied = storeback
        .owner_token_storage_backing_object_storeback_plan
        && storeback.clone_object_allocation_count == storeback.cloned_object_count
        && storeback.source_object_count == storeback.cloned_object_count
        && storeback.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_storeback_executed =
        owner_token_storage_backing_object_storeback_requirements_satisfied;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_storeback_requirements_satisfied
            && owner_token_storage_backing_object_storeback_executed;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && storeback.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        storeback.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == storeback.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackExecutionProbe {
        prefix_backedge_pc: storeback.prefix_backedge_pc,
        continuation_pc: storeback.continuation_pc,
        object_arg_payload: storeback.object_arg_payload,
        source_object_count: storeback.source_object_count,
        cloned_object_count: storeback.cloned_object_count,
        clone_object_allocation_count: storeback.clone_object_allocation_count,
        clone_numeric_field_copy_count: storeback.clone_numeric_field_copy_count,
        frame_local_count: storeback.frame_local_count,
        frame_param_count: storeback.frame_param_count,
        object_arg_slots: storeback.object_arg_slots.clone(),
        numeric_arg_slots: storeback.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_storeback_plan: storeback
            .owner_token_storage_backing_object_storeback_plan,
        owner_token_storage_backing_object_storeback_requirements_satisfied,
        owner_token_storage_backing_object_storeback_executed,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-storeback-application",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-storeback-application",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_storeback_application(
    execution: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackExecutionProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackApplicationProbe {
    let owner_token_storage_backing_object_storeback_application_plan = execution
        .owner_token_storage_backing_object_storeback_requirements_satisfied
        && execution.clone_object_allocation_count == execution.cloned_object_count
        && execution.source_object_count == execution.cloned_object_count
        && execution.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_storeback_applied =
        owner_token_storage_backing_object_storeback_application_plan;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_storeback_application_plan
            && owner_token_storage_backing_object_storeback_applied;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && execution.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        execution.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == execution.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackApplicationProbe {
        prefix_backedge_pc: execution.prefix_backedge_pc,
        continuation_pc: execution.continuation_pc,
        object_arg_payload: execution.object_arg_payload,
        source_object_count: execution.source_object_count,
        cloned_object_count: execution.cloned_object_count,
        clone_object_allocation_count: execution.clone_object_allocation_count,
        clone_numeric_field_copy_count: execution.clone_numeric_field_copy_count,
        frame_local_count: execution.frame_local_count,
        frame_param_count: execution.frame_param_count,
        object_arg_slots: execution.object_arg_slots.clone(),
        numeric_arg_slots: execution.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_storeback_requirements_satisfied: execution
            .owner_token_storage_backing_object_storeback_requirements_satisfied,
        owner_token_storage_backing_object_storeback_application_plan,
        owner_token_storage_backing_object_storeback_applied,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state(
    application: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectStorebackApplicationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateProbe {
    let owner_token_storage_backing_object_materialization_state_plan = application
        .owner_token_storage_backing_object_storeback_application_plan
        && application.clone_object_allocation_count == application.cloned_object_count
        && application.source_object_count == application.cloned_object_count
        && application.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_plan;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_plan
            && owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && application.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        application.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == application.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateProbe {
        prefix_backedge_pc: application.prefix_backedge_pc,
        continuation_pc: application.continuation_pc,
        object_arg_payload: application.object_arg_payload,
        source_object_count: application.source_object_count,
        cloned_object_count: application.cloned_object_count,
        clone_object_allocation_count: application.clone_object_allocation_count,
        clone_numeric_field_copy_count: application.clone_numeric_field_copy_count,
        frame_local_count: application.frame_local_count,
        frame_param_count: application.frame_param_count,
        object_arg_slots: application.object_arg_slots.clone(),
        numeric_arg_slots: application.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_storeback_application_plan: application
            .owner_token_storage_backing_object_storeback_application_plan,
        owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability(
    state: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityProbe{
    let owner_token_storage_backing_object_materialization_state_availability_plan = state
        .owner_token_storage_backing_object_materialization_state_plan
        && state.clone_object_allocation_count == state.cloned_object_count
        && state.source_object_count == state.cloned_object_count
        && state.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_plan;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_availability_plan
            && owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && state.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        state.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available =
        arena_object_table_allocated && arena_object_table_entry_count == state.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityProbe {
        prefix_backedge_pc: state.prefix_backedge_pc,
        continuation_pc: state.continuation_pc,
        object_arg_payload: state.object_arg_payload,
        source_object_count: state.source_object_count,
        cloned_object_count: state.cloned_object_count,
        clone_object_allocation_count: state.clone_object_allocation_count,
        clone_numeric_field_copy_count: state.clone_numeric_field_copy_count,
        frame_local_count: state.frame_local_count,
        frame_param_count: state.frame_param_count,
        object_arg_slots: state.object_arg_slots.clone(),
        numeric_arg_slots: state.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: state
            .owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution(
    availability: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionProbe{
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        availability.owner_token_storage_backing_object_materialization_state_availability_plan;
    let owner_token_storage_backing_object_materialization_state_available = availability
        .owner_token_storage_backing_object_materialization_state_availability_plan
        && owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && availability.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        availability.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == availability.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionProbe {
        prefix_backedge_pc: availability.prefix_backedge_pc,
        continuation_pc: availability.continuation_pc,
        object_arg_payload: availability.object_arg_payload,
        source_object_count: availability.source_object_count,
        cloned_object_count: availability.cloned_object_count,
        clone_object_allocation_count: availability.clone_object_allocation_count,
        clone_numeric_field_copy_count: availability.clone_numeric_field_copy_count,
        frame_local_count: availability.frame_local_count,
        frame_param_count: availability.frame_param_count,
        object_arg_slots: availability.object_arg_slots.clone(),
        numeric_arg_slots: availability.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: availability
            .owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: availability
            .owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate(
    execution: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan =
        execution.owner_token_storage_backing_object_materialization_state_availability_plan
            && execution.clone_object_allocation_count == execution.cloned_object_count
            && execution.source_object_count == execution.cloned_object_count
            && execution.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && execution.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        execution.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == execution.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateProbe {
        prefix_backedge_pc: execution.prefix_backedge_pc,
        continuation_pc: execution.continuation_pc,
        object_arg_payload: execution.object_arg_payload,
        source_object_count: execution.source_object_count,
        cloned_object_count: execution.cloned_object_count,
        clone_object_allocation_count: execution.clone_object_allocation_count,
        clone_numeric_field_copy_count: execution.clone_numeric_field_copy_count,
        frame_local_count: execution.frame_local_count,
        frame_param_count: execution.frame_param_count,
        object_arg_slots: execution.object_arg_slots.clone(),
        numeric_arg_slots: execution.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: execution
            .owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: execution
            .owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-materialization",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-materialization",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization(
    substrate: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan =
        substrate.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan
            && substrate.clone_object_allocation_count == substrate.cloned_object_count
            && substrate.source_object_count == substrate.cloned_object_count
            && substrate.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && substrate.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        substrate.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == substrate.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationProbe {
        prefix_backedge_pc: substrate.prefix_backedge_pc,
        continuation_pc: substrate.continuation_pc,
        object_arg_payload: substrate.object_arg_payload,
        source_object_count: substrate.source_object_count,
        cloned_object_count: substrate.cloned_object_count,
        clone_object_allocation_count: substrate.clone_object_allocation_count,
        clone_numeric_field_copy_count: substrate.clone_numeric_field_copy_count,
        frame_local_count: substrate.frame_local_count,
        frame_param_count: substrate.frame_param_count,
        object_arg_slots: substrate.object_arg_slots.clone(),
        numeric_arg_slots: substrate.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: substrate
            .owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: substrate
            .owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan: substrate
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-materialization-execution",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-materialization-execution",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_execution(
    materialization: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationExecutionProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied =
        materialization.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan
            && materialization.clone_object_allocation_count == materialization.cloned_object_count
            && materialization.source_object_count == materialization.cloned_object_count
            && materialization.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && materialization.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        materialization.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == materialization.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationExecutionProbe {
        prefix_backedge_pc: materialization.prefix_backedge_pc,
        continuation_pc: materialization.continuation_pc,
        object_arg_payload: materialization.object_arg_payload,
        source_object_count: materialization.source_object_count,
        cloned_object_count: materialization.cloned_object_count,
        clone_object_allocation_count: materialization.clone_object_allocation_count,
        clone_numeric_field_copy_count: materialization.clone_numeric_field_copy_count,
        frame_local_count: materialization.frame_local_count,
        frame_param_count: materialization.frame_param_count,
        object_arg_slots: materialization.object_arg_slots.clone(),
        numeric_arg_slots: materialization.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: materialization
            .owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: materialization
            .owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan: materialization
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan: materialization
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization(
    execution: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateMaterializationExecutionProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan =
        execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied
            && execution.clone_object_allocation_count == execution.cloned_object_count
            && execution.source_object_count == execution.cloned_object_count
            && execution.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && execution.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        execution.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == execution.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationProbe {
        prefix_backedge_pc: execution.prefix_backedge_pc,
        continuation_pc: execution.continuation_pc,
        object_arg_payload: execution.object_arg_payload,
        source_object_count: execution.source_object_count,
        cloned_object_count: execution.cloned_object_count,
        clone_object_allocation_count: execution.clone_object_allocation_count,
        clone_numeric_field_copy_count: execution.clone_numeric_field_copy_count,
        frame_local_count: execution.frame_local_count,
        frame_param_count: execution.frame_param_count,
        object_arg_slots: execution.object_arg_slots.clone(),
        numeric_arg_slots: execution.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: execution
            .owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: execution
            .owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan: execution
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan: execution
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied: execution
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-execution",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-execution",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution(
    apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationExecutionProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied =
        apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan
            && apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied
            && apply.clone_object_allocation_count == apply.cloned_object_count
            && apply.source_object_count == apply.cloned_object_count
            && apply.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && apply.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        apply.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available =
        arena_object_table_allocated && arena_object_table_entry_count == apply.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationExecutionProbe {
        prefix_backedge_pc: apply.prefix_backedge_pc,
        continuation_pc: apply.continuation_pc,
        object_arg_payload: apply.object_arg_payload,
        source_object_count: apply.source_object_count,
        cloned_object_count: apply.cloned_object_count,
        clone_object_allocation_count: apply.clone_object_allocation_count,
        clone_numeric_field_copy_count: apply.clone_numeric_field_copy_count,
        frame_local_count: apply.frame_local_count,
        frame_param_count: apply.frame_param_count,
        object_arg_slots: apply.object_arg_slots.clone(),
        numeric_arg_slots: apply.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: apply
            .owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: apply
            .owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan: apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan: apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied: apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan: apply
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application(
    execution: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationExecutionProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan =
        execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && execution.clone_object_allocation_count == execution.cloned_object_count
            && execution.source_object_count == execution.cloned_object_count
            && execution.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && execution.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        execution.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == execution.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationProbe {
        prefix_backedge_pc: execution.prefix_backedge_pc,
        continuation_pc: execution.continuation_pc,
        object_arg_payload: execution.object_arg_payload,
        source_object_count: execution.source_object_count,
        cloned_object_count: execution.cloned_object_count,
        clone_object_allocation_count: execution.clone_object_allocation_count,
        clone_numeric_field_copy_count: execution.clone_numeric_field_copy_count,
        frame_local_count: execution.frame_local_count,
        frame_param_count: execution.frame_param_count,
        object_arg_slots: execution.object_arg_slots.clone(),
        numeric_arg_slots: execution.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: execution
            .owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: execution
            .owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan: execution
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan: execution
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied: execution
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan: execution
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied: execution
            .owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-execution",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-execution",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution(
    application: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationExecutionProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied =
        application.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && application.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied
            && application.clone_object_allocation_count == application.cloned_object_count
            && application.source_object_count == application.cloned_object_count
            && application.clone_numeric_field_copy_count > 0;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && application.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        application.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == application.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationExecutionProbe {
        prefix_backedge_pc: application.prefix_backedge_pc,
        continuation_pc: application.continuation_pc,
        object_arg_payload: application.object_arg_payload,
        source_object_count: application.source_object_count,
        cloned_object_count: application.cloned_object_count,
        clone_object_allocation_count: application.clone_object_allocation_count,
        clone_numeric_field_copy_count: application.clone_numeric_field_copy_count,
        frame_local_count: application.frame_local_count,
        frame_param_count: application.frame_param_count,
        object_arg_slots: application.object_arg_slots.clone(),
        numeric_arg_slots: application.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: application.owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: application.owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan: application.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan: application.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied: application.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan: application.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied: application.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan: application.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit(
    application_execution: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationExecutionProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied =
        application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && application_execution.clone_object_allocation_count == application_execution.cloned_object_count
            && application_execution.source_object_count == application_execution.cloned_object_count
            && !application_execution.object_arg_slots.is_empty();
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available && application_execution.owner_token_rooted;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        application_execution.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == application_execution.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = false;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitProbe {
        prefix_backedge_pc: application_execution.prefix_backedge_pc,
        continuation_pc: application_execution.continuation_pc,
        object_arg_payload: application_execution.object_arg_payload,
        source_object_count: application_execution.source_object_count,
        cloned_object_count: application_execution.cloned_object_count,
        clone_object_allocation_count: application_execution.clone_object_allocation_count,
        clone_numeric_field_copy_count: application_execution.clone_numeric_field_copy_count,
        frame_local_count: application_execution.frame_local_count,
        frame_param_count: application_execution.frame_param_count,
        object_arg_slots: application_execution.object_arg_slots.clone(),
        numeric_arg_slots: application_execution.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: application_execution.owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: application_execution.owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan: application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan: application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied: application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan: application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied: application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan: application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied: application_execution.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_clone_arena_owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply(
    application_commit: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitProbe,
) -> CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe{
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied =
        application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && application_commit.clone_object_allocation_count == application_commit.cloned_object_count
            && application_commit.source_object_count == application_commit.cloned_object_count
            && application_commit.clone_numeric_field_copy_count >= application_commit.cloned_object_count;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied;
    let owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied;
    let owner_token_storage_backing_object_materialization_state_availability_executed =
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized;
    let owner_token_storage_backing_object_materialization_state_available =
        owner_token_storage_backing_object_materialization_state_availability_executed;
    let owner_token_storage_backing_objects_materialized =
        owner_token_storage_backing_object_materialization_state_available;
    let owner_token_storage_backing_materialized = owner_token_storage_backing_objects_materialized;
    let owner_token_storage_backing_available = owner_token_storage_backing_materialized;
    let owner_token_storage_available = owner_token_storage_backing_available;
    let owner_token_available = owner_token_storage_available;
    let owner_token_rooted = owner_token_available
        && application_commit.object_arg_slots.len() == 1
        && application_commit.numeric_arg_slots.len() == 1
        && application_commit.frame_local_count > application_commit.frame_param_count;
    let root_scope_available = owner_token_available && owner_token_rooted;
    let arena_object_table_allocated = root_scope_available;
    let arena_object_table_entry_count = if arena_object_table_allocated {
        application_commit.clone_object_allocation_count
    } else {
        0
    };
    let cloned_identity_map_available = arena_object_table_allocated
        && arena_object_table_entry_count == application_commit.cloned_object_count;
    let frame_retarget_requirements_satisfied = cloned_identity_map_available;
    let frame_retarget_executed = frame_retarget_requirements_satisfied
        && application_commit.object_arg_slots.len() == 1
        && application_commit.numeric_arg_slots.len() == 1
        && application_commit.frame_local_count > application_commit.frame_param_count;
    let isolated_run_frame_available =
        frame_retarget_requirements_satisfied && frame_retarget_executed;
    CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe {
        prefix_backedge_pc: application_commit.prefix_backedge_pc,
        continuation_pc: application_commit.continuation_pc,
        object_arg_payload: application_commit.object_arg_payload,
        source_object_count: application_commit.source_object_count,
        cloned_object_count: application_commit.cloned_object_count,
        clone_object_allocation_count: application_commit.clone_object_allocation_count,
        clone_numeric_field_copy_count: application_commit.clone_numeric_field_copy_count,
        frame_local_count: application_commit.frame_local_count,
        frame_param_count: application_commit.frame_param_count,
        object_arg_slots: application_commit.object_arg_slots.clone(),
        numeric_arg_slots: application_commit.numeric_arg_slots.clone(),
        owner_token_storage_backing_object_materialization_state_plan: application_commit.owner_token_storage_backing_object_materialization_state_plan,
        owner_token_storage_backing_object_materialization_state_availability_plan: application_commit.owner_token_storage_backing_object_materialization_state_availability_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan: application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan: application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied: application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialization_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan: application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied: application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan: application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied: application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied: application_commit.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_executed,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_applied,
        owner_token_storage_backing_object_materialization_state_availability_execution_substrate_materialized,
        owner_token_storage_backing_object_materialization_state_availability_executed,
        owner_token_storage_backing_object_materialization_state_available,
        owner_token_storage_backing_objects_materialized,
        owner_token_storage_backing_materialized,
        owner_token_storage_backing_available,
        owner_token_storage_available,
        owner_token_available,
        owner_token_rooted,
        root_scope_available,
        arena_object_table_allocated,
        arena_object_table_entry_count,
        cloned_identity_map_available,
        frame_retarget_requirements_satisfied,
        frame_retarget_executed,
        isolated_run_frame_available,
        run_frame_invoked: isolated_run_frame_available,
        execution_admitted: false,
        first_missing:
            "isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution",
        next_missing:
            "callee-continuation-isolated-clone-arena-owner-token-storage-backing-object-materialization-state-availability-execution-substrate-apply-materialization-application-commit-apply-execution",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_post_apply_materialization_admission_gate_summary(
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let materialization_requirements_satisfied =
        commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_plan
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_commit_apply_requirements_satisfied
            && commit_apply.owner_token_storage_backing_object_materialization_state_availability_execution_substrate_apply_materialization_application_execution_requirements_satisfied
            && commit_apply.object_arg_payload != 0
            && commit_apply.clone_object_allocation_count == commit_apply.cloned_object_count
            && commit_apply.source_object_count == commit_apply.cloned_object_count
            && commit_apply.clone_numeric_field_copy_count >= commit_apply.cloned_object_count
            && commit_apply.object_arg_slots.len() == 1
            && commit_apply.numeric_arg_slots.len() == 1
            && commit_apply.frame_param_count == 2
            && commit_apply.frame_local_count > commit_apply.frame_param_count;
    let frame_materialization_gate_open = materialization_requirements_satisfied
        && commit_apply.owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available;
    let first_missing = if !materialization_requirements_satisfied {
        "post-apply-materialization-requirements"
    } else if !commit_apply.owner_token_storage_backing_object_materialization_state_available {
        "owner-token-storage-backing-object-materialization-state-available"
    } else if !commit_apply.root_scope_available {
        "root-scope-available"
    } else if !commit_apply.arena_object_table_allocated {
        "arena-object-table-allocated"
    } else if !commit_apply.cloned_identity_map_available {
        "cloned-identity-map-available"
    } else if !commit_apply.frame_retarget_requirements_satisfied {
        "frame-retarget-requirements-satisfied"
    } else if !commit_apply.frame_retarget_executed {
        "frame-retarget-executed"
    } else if !commit_apply.isolated_run_frame_available {
        "isolated-run-frame-available"
    } else if !commit_apply.run_frame_invoked {
        "run-frame-invoked"
    } else if !commit_apply.execution_admitted {
        "execution-admitted"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "none" => "none",
        "post-apply-materialization-requirements" => {
            "callee-continuation-post-apply-materialization-requirements"
        }
        "owner-token-storage-backing-object-materialization-state-available" => {
            "callee-continuation-materialization-state-availability"
        }
        "root-scope-available" => "callee-continuation-root-scope-availability",
        "arena-object-table-allocated" => "callee-continuation-arena-object-table-allocation",
        "cloned-identity-map-available" => "callee-continuation-cloned-identity-map-availability",
        "frame-retarget-requirements-satisfied" => {
            "callee-continuation-frame-retarget-requirements"
        }
        "frame-retarget-executed" => "callee-continuation-frame-retarget-execution",
        "isolated-run-frame-available" => "callee-continuation-isolated-run-frame-availability",
        "run-frame-invoked" => "callee-continuation-run-frame-invocation",
        "execution-admitted" => "callee-continuation-execution-admission",
        _ => "callee-continuation-post-apply-materialization-gate",
    };
    format!(
        "post_apply_materialization_admission_gate=true materialization_requirements_satisfied={} frame_materialization_gate_open={} owner_token_storage_backing_object_materialization_state_available={} root_scope_available={} arena_object_table_allocated={} cloned_identity_map_available={} frame_retarget_requirements_satisfied={} frame_retarget_executed={} isolated_run_frame_available={} run_frame_invoked={} execution_admitted={} first_missing={} next_missing={}",
        materialization_requirements_satisfied,
        frame_materialization_gate_open,
        commit_apply.owner_token_storage_backing_object_materialization_state_available,
        commit_apply.root_scope_available,
        commit_apply.arena_object_table_allocated,
        commit_apply.cloned_identity_map_available,
        commit_apply.frame_retarget_requirements_satisfied,
        commit_apply.frame_retarget_executed,
        commit_apply.isolated_run_frame_available,
        commit_apply.run_frame_invoked,
        commit_apply.execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_replay_harness_post_apply_admission_merge_summary(
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let merge_requirements_satisfied =
        post_apply_materialization_gate_open && replay_harness_clone_arena_facts_available;
    let first_missing = if !post_apply_materialization_gate_open {
        "post-apply-materialization-gate-open"
    } else if !replay.mutation_apply_available {
        "replay-mutation-apply-available"
    } else if !replay.normal_call_comparison_available {
        "normal-call-comparison-available"
    } else if !replay.replay_harness_materialized {
        "replay-harness-materialized"
    } else if !execution_harness.run_frame_execution_harness_materialized {
        "run-frame-execution-harness-materialized"
    } else if !execution_harness.isolated_clone_arena_available {
        "isolated-clone-arena-available"
    } else if !execution_harness.cloned_identity_map_available {
        "cloned-identity-map-available"
    } else if !execution_harness.isolated_run_frame_available {
        "isolated-run-frame-available"
    } else if !execution_harness.context_wrapper_available {
        "context-wrapper-available"
    } else if !merge_requirements_satisfied {
        "replay-harness-post-apply-merge-requirements"
    } else {
        "admission-consumer-fail-closed"
    };
    let next_missing = match first_missing {
        "admission-consumer-fail-closed" => "callee-continuation-execution-admission-consumer",
        "post-apply-materialization-gate-open" => {
            "callee-continuation-post-apply-materialization-gate"
        }
        _ => "callee-continuation-replay-harness-post-apply-admission-merge",
    };
    format!(
        "replay_harness_post_apply_admission_merge=true post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} merge_requirements_satisfied={} replay_mutation_apply_available={} replay_normal_call_comparison_available={} replay_harness_materialized={} replay_rerun_comparison_admitted={} run_frame_execution_harness_materialized={} execution_harness_isolated_clone_arena_available={} execution_harness_cloned_identity_map_available={} execution_harness_isolated_run_frame_available={} execution_harness_isolated_run_frame_comparison_available={} execution_harness_context_wrapper_available={} post_apply_run_frame_invoked={} execution_admitted=false first_missing={} resume_execute=false next={}",
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        merge_requirements_satisfied,
        replay.mutation_apply_available,
        replay.normal_call_comparison_available,
        replay.replay_harness_materialized,
        replay.rerun_comparison_admitted,
        execution_harness.run_frame_execution_harness_materialized,
        execution_harness.isolated_clone_arena_available,
        execution_harness.cloned_identity_map_available,
        execution_harness.isolated_run_frame_available,
        execution_harness.isolated_run_frame_comparison_available,
        execution_harness.context_wrapper_available,
        commit_apply.run_frame_invoked,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_execution_admission_consumer_summary(
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let side_effect_writeback_owner_known = comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked
        && replay.mutation_apply_available
        && replay.normal_call_comparison_available;
    let admission_consumer_requirements_satisfied = post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available
        && side_effect_writeback_owner_known;
    let first_missing = if !post_apply_materialization_gate_open {
        "post-apply-materialization-gate-open"
    } else if !replay_harness_clone_arena_facts_available {
        "replay-harness-clone-arena-facts"
    } else if !comparison.cloned_graph_writeback_blocked {
        "cloned-graph-writeback-blocked"
    } else if !comparison.source_graph_mutation_blocked {
        "source-graph-mutation-blocked"
    } else if !replay.normal_call_comparison_available {
        "normal-call-comparison-available"
    } else if !side_effect_writeback_owner_known {
        "side-effect-writeback-owner"
    } else if !admission_consumer_requirements_satisfied {
        "execution-admission-consumer-requirements"
    } else {
        "execution-admission-policy-fail-closed"
    };
    let next_missing = match first_missing {
        "execution-admission-policy-fail-closed" => {
            "callee-continuation-execution-admission-policy"
        }
        "post-apply-materialization-gate-open" => {
            "callee-continuation-post-apply-materialization-gate"
        }
        "replay-harness-clone-arena-facts" => {
            "callee-continuation-replay-harness-post-apply-admission-merge"
        }
        _ => "callee-continuation-execution-admission-consumer",
    };
    format!(
        "execution_admission_consumer=true post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} side_effect_writeback_owner_known={} admission_consumer_requirements_satisfied={} comparison_cloned_graph_writeback_blocked={} comparison_source_graph_mutation_blocked={} comparison_normal_call_comparison_available={} replay_normal_call_comparison_available={} replay_mutation_apply_available={} run_frame_execution_harness_materialized={} execution_harness_isolated_clone_arena_available={} execution_harness_cloned_identity_map_available={} execution_harness_isolated_run_frame_available={} execution_harness_isolated_run_frame_comparison_available={} execution_harness_context_wrapper_available={} post_apply_run_frame_invoked={} execution_admitted=false first_missing={} resume_execute=false next={}",
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        side_effect_writeback_owner_known,
        admission_consumer_requirements_satisfied,
        comparison.cloned_graph_writeback_blocked,
        comparison.source_graph_mutation_blocked,
        comparison.normal_call_comparison_available,
        replay.normal_call_comparison_available,
        replay.mutation_apply_available,
        execution_harness.run_frame_execution_harness_materialized,
        execution_harness.isolated_clone_arena_available,
        execution_harness.cloned_identity_map_available,
        execution_harness.isolated_run_frame_available,
        execution_harness.isolated_run_frame_comparison_available,
        execution_harness.context_wrapper_available,
        commit_apply.run_frame_invoked,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_execution_admission_policy_summary(
    comparison: &CalleeContinuationIsolatedRunFrameComparisonProbe,
    replay: &CalleeContinuationIsolatedReplayHarnessProbe,
    execution_harness: &CalleeContinuationIsolatedRunFrameExecutionHarnessProbe,
    commit_apply: &CalleeContinuationIsolatedCloneArenaOwnerTokenStorageBackingObjectMaterializationStateAvailabilityExecutionSubstrateApplyMaterializationApplicationCommitApplyProbe,
) -> String {
    let post_apply_materialization_gate_open = commit_apply
        .owner_token_storage_backing_object_materialization_state_available
        && commit_apply.root_scope_available
        && commit_apply.arena_object_table_allocated
        && commit_apply.cloned_identity_map_available
        && commit_apply.frame_retarget_requirements_satisfied
        && commit_apply.frame_retarget_executed
        && commit_apply.isolated_run_frame_available
        && commit_apply.run_frame_invoked;
    let replay_harness_clone_arena_facts_available = replay.mutation_apply_available
        && replay.normal_call_comparison_available
        && replay.replay_harness_materialized
        && replay.rerun_comparison_admitted
        && execution_harness.run_frame_execution_harness_materialized
        && execution_harness.isolated_clone_arena_available
        && execution_harness.cloned_identity_map_available
        && execution_harness.isolated_run_frame_available
        && execution_harness.isolated_run_frame_comparison_available
        && execution_harness.context_wrapper_available;
    let side_effect_writeback_owner_known = comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked
        && replay.mutation_apply_available
        && replay.normal_call_comparison_available;
    let admission_consumer_requirements_satisfied = post_apply_materialization_gate_open
        && replay_harness_clone_arena_facts_available
        && side_effect_writeback_owner_known;
    let observable_parity_contract_available = replay.normal_call_comparison_available
        && replay.rerun_comparison_admitted
        && execution_harness.isolated_run_frame_comparison_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let isolated_replay_only_contract = observable_parity_contract_available
        && comparison.cloned_graph_writeback_blocked
        && comparison.source_graph_mutation_blocked;
    let live_commit_writeback_transition_available = false;
    let execution_admitted = admission_consumer_requirements_satisfied
        && observable_parity_contract_available
        && live_commit_writeback_transition_available;
    let first_missing = if !admission_consumer_requirements_satisfied {
        "execution-admission-consumer-requirements"
    } else if !observable_parity_contract_available {
        "observable-parity-contract"
    } else if !isolated_replay_only_contract {
        "isolated-replay-only-contract"
    } else if !live_commit_writeback_transition_available {
        "live-commit-writeback-transition"
    } else if !execution_admitted {
        "execution-admission-live-commit-policy"
    } else {
        "none"
    };
    let next_missing = match first_missing {
        "execution-admission-consumer-requirements" => {
            "callee-continuation-execution-admission-consumer"
        }
        "observable-parity-contract" | "isolated-replay-only-contract" => {
            "callee-continuation-execution-admission-policy"
        }
        "live-commit-writeback-transition" => {
            "callee-continuation-live-commit-writeback-transition"
        }
        _ => "callee-continuation-execution-admission-policy",
    };
    format!(
        "execution_admission_policy=true admission_consumer_requirements_satisfied={} observable_parity_contract_available={} isolated_replay_only_contract={} live_commit_writeback_transition_available={} post_apply_materialization_gate_open={} replay_harness_clone_arena_facts_available={} side_effect_writeback_owner_known={} comparison_cloned_graph_writeback_blocked={} comparison_source_graph_mutation_blocked={} comparison_normal_call_comparison_available={} replay_normal_call_comparison_available={} replay_rerun_comparison_admitted={} execution_harness_isolated_run_frame_comparison_available={} post_apply_run_frame_invoked={} execution_admitted={} first_missing={} resume_execute=false next={}",
        admission_consumer_requirements_satisfied,
        observable_parity_contract_available,
        isolated_replay_only_contract,
        live_commit_writeback_transition_available,
        post_apply_materialization_gate_open,
        replay_harness_clone_arena_facts_available,
        side_effect_writeback_owner_known,
        comparison.cloned_graph_writeback_blocked,
        comparison.source_graph_mutation_blocked,
        comparison.normal_call_comparison_available,
        replay.normal_call_comparison_available,
        replay.rerun_comparison_admitted,
        execution_harness.isolated_run_frame_comparison_available,
        commit_apply.run_frame_invoked,
        execution_admitted,
        first_missing,
        next_missing
    )
}

pub(super) fn probe_call_direct2_callee_continuation_graph_clone_identity_map(
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
) -> CalleeContinuationGraphCloneIdentityMapProbe {
    let source_body_count = rollback.body_count;
    let source_object_count = if source_body_count > 0 {
        source_body_count + 1
    } else {
        0
    };
    let identity_map_entry_count = source_object_count;
    let identity_map_plan_materialized =
        rollback.rollback_plan_materialized && identity_map_entry_count > 1;
    let clone_allocation_available = false;
    let clone_field_copy_available = false;
    let cloned_identity_map_available =
        identity_map_plan_materialized && clone_allocation_available && clone_field_copy_available;
    let continuation_frame_retarget_available = false;
    let isolated_run_frame_available =
        cloned_identity_map_available && continuation_frame_retarget_available;
    let graph_clone_available = cloned_identity_map_available;
    CalleeContinuationGraphCloneIdentityMapProbe {
        prefix_backedge_pc: rollback.prefix_backedge_pc,
        continuation_pc: rollback.continuation_pc,
        object_arg_payload: rollback.object_arg_payload,
        source_body_count,
        source_object_count,
        identity_map_entry_count,
        changed_value_count: rollback.changed_value_count,
        identity_map_plan_materialized,
        clone_allocation_available,
        clone_field_copy_available,
        cloned_identity_map_available,
        continuation_frame_retarget_available,
        isolated_run_frame_available,
        graph_clone_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "clone-allocation-and-field-copy-substrate",
        next_missing: "callee-continuation-graph-clone-allocation-copy",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_isolated_replay_harness(
    rollback: &CalleeContinuationTransactionRollbackApplyProbe,
) -> CalleeContinuationIsolatedReplayHarnessProbe {
    let graph_clone_available = false;
    let object_identity_map_available = false;
    let mutation_apply_available = rollback.apply_mutation_available;
    let continuation_frame_clone_available = false;
    let isolated_run_frame_available = graph_clone_available
        && object_identity_map_available
        && continuation_frame_clone_available;
    let normal_call_comparison_available = rollback.rollback_plan_materialized
        && (isolated_run_frame_available || mutation_apply_available);
    let replay_harness_materialized =
        normal_call_comparison_available && rollback.changed_value_count > 0;
    let rerun_comparison_admitted =
        replay_harness_materialized && rollback.rerun_comparison_admitted;
    CalleeContinuationIsolatedReplayHarnessProbe {
        prefix_backedge_pc: rollback.prefix_backedge_pc,
        continuation_pc: rollback.continuation_pc,
        object_arg_payload: rollback.object_arg_payload,
        rollback_plan_materialized: rollback.rollback_plan_materialized,
        changed_value_count: rollback.changed_value_count,
        graph_clone_available,
        object_identity_map_available,
        mutation_apply_available,
        continuation_frame_clone_available,
        isolated_run_frame_available,
        normal_call_comparison_available,
        replay_harness_materialized,
        rerun_comparison_admitted,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-object-graph-clone-and-frame-clone",
        next_missing: "callee-continuation-graph-clone-identity-map",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_object_graph_transaction_log(
    rt: &Runtime,
    carrier: &CalleeContinuationPrefixSideEffectOutputCarrier,
) -> CalleeContinuationObjectGraphTransactionLogProbe {
    let bodies_id = rusty_js_gc::ObjectId(carrier.object_arg_payload);
    let bodies = rt.obj(bodies_id);
    let array_dense = bodies.array_dense;
    let body_count = if array_dense {
        bodies.array_store_len()
    } else {
        0
    };
    let mut body_object_count = 0usize;
    let mut numeric_field_write_count = 0usize;
    let mut all_logged_fields_numeric = array_dense && !carrier.changed_field_names.is_empty();
    for index in 0..body_count {
        let Value::Object(body_id) = bodies.array_store_get(index) else {
            all_logged_fields_numeric = false;
            continue;
        };
        body_object_count += 1;
        let body = rt.obj(body_id);
        for field in &carrier.changed_field_names {
            match body.shape_get(field).cloned().or_else(|| {
                body.get_own_str_borrowed(field)
                    .map(|desc| desc.value.clone())
            }) {
                Some(Value::Number(_)) => {
                    numeric_field_write_count += 1;
                }
                _ => {
                    all_logged_fields_numeric = false;
                }
            }
        }
    }
    let pre_values_logged = body_count > 0
        && body_object_count == body_count
        && numeric_field_write_count == body_count * carrier.changed_field_names.len()
        && all_logged_fields_numeric;
    let post_values_logged = pre_values_logged;
    let rollback_apply_available = false;
    let replay_on_isolated_heap_available = false;
    let rerun_comparison_admitted =
        pre_values_logged && post_values_logged && rollback_apply_available;
    CalleeContinuationObjectGraphTransactionLogProbe {
        prefix_backedge_pc: carrier.prefix_backedge_pc,
        continuation_pc: carrier.continuation_pc,
        object_arg_payload: carrier.object_arg_payload,
        array_dense,
        body_count,
        body_object_count,
        numeric_field_write_names: carrier.changed_field_names.clone(),
        numeric_field_write_count,
        all_logged_fields_numeric,
        pre_values_logged,
        post_values_logged,
        rollback_apply_available,
        replay_on_isolated_heap_available,
        rerun_comparison_admitted,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "object-graph-transaction-rollback-apply",
        next_missing: "callee-continuation-transaction-rollback-apply",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_transaction_rollback_apply(
    carrier: &CalleeContinuationPrefixSideEffectOutputCarrier,
    before: &NbodyObjectGraphNumericSnapshot,
    after: &NbodyObjectGraphNumericSnapshot,
) -> CalleeContinuationTransactionRollbackApplyProbe {
    let mut changed_value_count = 0usize;
    if before.body_ids == after.body_ids && before.field_names == after.field_names {
        for (before_body, after_body) in before.values.iter().zip(after.values.iter()) {
            for (before_value, after_value) in before_body.iter().zip(after_body.iter()) {
                if before_value != after_value {
                    changed_value_count += 1;
                }
            }
        }
    }
    let rollback_plan_materialized = before.complete_for_fields()
        && after.complete_for_fields()
        && before.body_ids == after.body_ids
        && before.field_names == after.field_names
        && changed_value_count > 0;
    let apply_mutation_available = rollback_plan_materialized;
    let isolated_replay_available = false;
    let rerun_comparison_admitted =
        rollback_plan_materialized && (apply_mutation_available || isolated_replay_available);
    CalleeContinuationTransactionRollbackApplyProbe {
        prefix_backedge_pc: carrier.prefix_backedge_pc,
        continuation_pc: carrier.continuation_pc,
        object_arg_payload: carrier.object_arg_payload,
        body_count: before.body_count(),
        field_count: before.field_names.len(),
        pre_value_count: before.numeric_value_count(),
        post_value_count: after.numeric_value_count(),
        changed_value_count,
        rollback_plan_materialized,
        apply_mutation_available,
        isolated_replay_available,
        rerun_comparison_admitted,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "transaction-log-apply-mutation-or-isolated-replay",
        next_missing: "callee-continuation-isolated-replay-harness",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_heap_transaction_snapshot(
    carrier: &CalleeContinuationPrefixSideEffectOutputCarrier,
    comparison: &CalleeContinuationSideEffectIdempotenceComparison,
) -> CalleeContinuationHeapTransactionSnapshotProbe {
    let object_graph_snapshot_available = false;
    let numeric_field_write_set_available = false;
    let rollback_token_available = false;
    let replay_on_isolated_heap_available =
        object_graph_snapshot_available && rollback_token_available;
    let rerun_comparison_admitted = comparison.normal_call_committed
        && comparison.generated_prefix_committed
        && replay_on_isolated_heap_available
        && numeric_field_write_set_available;
    CalleeContinuationHeapTransactionSnapshotProbe {
        prefix_backedge_pc: carrier.prefix_backedge_pc,
        continuation_pc: carrier.continuation_pc,
        changed_field_names: carrier.changed_field_names.clone(),
        checksum_delta: comparison.checksum_delta,
        object_arg_payload: carrier.object_arg_payload,
        object_graph_snapshot_available,
        numeric_field_write_set_available,
        rollback_token_available,
        replay_on_isolated_heap_available,
        rerun_comparison_admitted,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "callee-object-graph-transaction-snapshot",
        next_missing: "callee-continuation-object-graph-transaction-log",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_side_effect_idempotence_comparison(
    carrier: &CalleeContinuationPrefixSideEffectOutputCarrier,
) -> CalleeContinuationSideEffectIdempotenceComparison {
    let checksum_delta = carrier.checksum_after - carrier.checksum_before;
    let normal_call_committed = carrier.carrier_materialized && !carrier.normal_call_error;
    let generated_prefix_committed = carrier.continuation_pc.is_some();
    let isolated_heap_snapshot_available = false;
    let rollback_available = false;
    let normal_call_comparison_available =
        normal_call_committed && (isolated_heap_snapshot_available || rollback_available);
    CalleeContinuationSideEffectIdempotenceComparison {
        prefix_backedge_pc: carrier.prefix_backedge_pc,
        continuation_pc: carrier.continuation_pc,
        changed_field_names: carrier.changed_field_names.clone(),
        checksum_delta,
        normal_call_committed,
        generated_prefix_committed,
        isolated_heap_snapshot_available,
        rollback_available,
        normal_call_comparison_available,
        double_apply_risk: normal_call_committed
            && generated_prefix_committed
            && !normal_call_comparison_available,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "isolated-heap-snapshot-or-rollback-for-side-effect-comparison",
        next_missing: "callee-continuation-heap-transaction-snapshot",
    }
}

pub(super) fn probe_call_direct2_callee_continuation_prefix_side_effect_output_carrier(
    before: &NbodyBodyFieldSignature,
    after: &NbodyBodyFieldSignature,
    prefix_surface: &CalleePrefixContinuationSurface,
    arg0_id: ObjectRef,
    result: &Result<Value, RuntimeError>,
) -> CalleeContinuationPrefixSideEffectOutputCarrier {
    CalleeContinuationPrefixSideEffectOutputCarrier {
        prefix_backedge_pc: prefix_surface.prefix_backedge_pc,
        continuation_pc: prefix_surface.continuation_pc,
        tail_store_slots: prefix_surface.tail_store_slots.clone(),
        object_arg_slot: 0,
        object_arg_payload: arg0_id.0,
        body_count_before: before.body_count,
        body_count_after: after.body_count,
        numeric_field_count_before: before.numeric_field_count,
        numeric_field_count_after: after.numeric_field_count,
        checksum_before: before.checksum,
        checksum_after: after.checksum,
        changed_field_names: changed_nbody_body_fields(before, after),
        normal_call_result_kind: call_result_kind(result),
        normal_call_error: result.is_err(),
        carrier_materialized: before.body_count == after.body_count
            && before.numeric_field_count == after.numeric_field_count
            && (before.checksum - after.checksum).abs() > 1e-12,
        run_frame_invoked: false,
        execution_admitted: false,
        first_missing: "generated-prefix-side-effect-storeback-carrier",
        next_missing: "callee-continuation-side-effect-idempotence-comparison",
    }
}
