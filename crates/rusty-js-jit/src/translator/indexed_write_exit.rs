
use super::indexed_write_resume::IndexedWriteResumePair;
use super::post_write_transport::{
    emit_cwc_suffix_frame_base_deopt_trip,
    typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan,
};
use super::retry_transport::emit_indexed_write_retry_trip;
use super::retry_transport::IndexedWriteRetryTransport;
use super::{
    IndexedPostWriteResumeContract, IndexedWriteChangedSlotRepresentation,
    IndexedWriteStatusDeoptCarrier,
};
use cranelift_codegen::ir::{
    condcodes::IntCC,
    types::{F64, I64},
    FuncRef, InstBuilder, TrapCode, Value,
};
use cranelift_frontend::{FunctionBuilder, Variable};

pub(super) fn emit_indexed_write_status_exits(
    builder: &mut FunctionBuilder,
    pair: &IndexedWriteResumePair,
    status: Value,
    trip_ref: FuncRef,
    retry_site_id: i64,
    completed_site_id: i64,
    local_vars: &[Variable],
    original_operands: [Value; 3],
) -> Result<(), String> {
    if !pair.integer_key_admitted {
        return Err("indexed-write helper requires source-proven integer key".into());
    }
    let return_type = match builder.func.signature.returns.as_slice() {
        [result] if result.value_type == I64 || result.value_type == F64 => result.value_type,
        _ => return Err("indexed-write exit requires one scalar return".into()),
    };
    if builder.func.dfg.value_type(status) != I64
        || retry_site_id < 0
        || completed_site_id < 0
        || retry_site_id == completed_site_id
    {
        return Err("indexed-write status or site IDs violate exit ABI".into());
    }
    let completed = &pair.completed.deopt_site;
    let plan = typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(completed)
        .ok_or("indexed-write completed layout is invalid")?;
    if completed.resume_pc <= pair.retry.deopt_site().resume_pc {
        return Err("indexed-write completed resume must follow the write".into());
    }
    for local in &completed.deopt_live_local_table {
        let variable = local_vars
            .get(local.interp_slot as usize)
            .ok_or("indexed-write completed local outside frame")?;
        let value = builder.use_var(*variable);
        let expected = if completed
            .f64_bitcast_local_slots
            .contains(&local.interp_slot)
        {
            F64
        } else {
            I64
        };
        if builder.func.dfg.value_type(value) != expected {
            return Err("indexed-write completed local representation/type mismatch".into());
        }
    }
    let retry_block = builder.create_block();
    let handled_test = builder.create_block();
    let completed_block = builder.create_block();
    let invalid_block = builder.create_block();
    let merge = builder.create_block();
    builder.append_block_param(merge, I64);
    let miss = builder
        .ins()
        .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_MISS);
    builder
        .ins()
        .brif(miss, retry_block, &[], handled_test, &[]);

    builder.switch_to_block(retry_block);
    builder.seal_block(retry_block);
    let retry = emit_indexed_write_retry_trip(
        builder,
        &pair.retry,
        trip_ref,
        retry_site_id,
        local_vars,
        original_operands,
    )?;
    builder.ins().jump(merge, &[retry]);

    builder.switch_to_block(handled_test);
    builder.seal_block(handled_test);
    let handled =
        builder
            .ins()
            .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_OK);
    builder
        .ins()
        .brif(handled, completed_block, &[], invalid_block, &[]);

    builder.switch_to_block(completed_block);
    builder.seal_block(completed_block);
    let completed = emit_cwc_suffix_frame_base_deopt_trip(
        builder,
        &plan,
        trip_ref,
        completed_site_id,
        local_vars,
    )?;
    builder.ins().jump(merge, &[completed]);

    builder.switch_to_block(invalid_block);
    builder.seal_block(invalid_block);
    builder.ins().trap(TrapCode::unwrap_user(1));

    builder.switch_to_block(merge);
    builder.seal_block(merge);
    let sentinel = builder.block_params(merge)[0];
    let result = if return_type == F64 {
        builder.ins().fcvt_from_sint(F64, sentinel)
    } else {
        sentinel
    };
    builder.ins().return_(&[result]);
    Ok(())
}

pub(super) fn emit_indexed_write_status_carrier_exits(
    builder: &mut FunctionBuilder,
    status: Value,
    trip_ref: FuncRef,
    carrier: &IndexedWriteStatusDeoptCarrier,
    retry_site_id: i64,
    completed_site_id: i64,
    original_operands: [Value; 3],
    changed_local: Option<Value>,
) -> Result<(), String> {
    let return_type = match builder.func.signature.returns.as_slice() {
        [result] if result.value_type == I64 || result.value_type == F64 => result.value_type,
        _ => return Err("indexed-write status carrier requires one scalar return".into()),
    };
    if builder.func.dfg.value_type(status) != I64
        || builder.func.dfg.value_type(original_operands[0]) != I64
        || builder.func.dfg.value_type(original_operands[1]) != I64
        || builder.func.dfg.value_type(original_operands[2]) != F64
        || retry_site_id < 0
        || completed_site_id < 0
        || retry_site_id == completed_site_id
        || !matches!(
            carrier.retry.reason,
            crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE
            }
        )
        || !matches!(
            carrier.completed.reason,
            crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE
            }
        )
        || carrier.retry.resume_pc >= carrier.completed.resume_pc
        || carrier.retry.stack_depth != 3
        || carrier.completed.stack_depth != 3
        || carrier.retry.live_locals.len() != 0
        || carrier.retry.stack_slots.len() != 3
        || carrier.completed.stack_slots.len() != 3
        || !matches!(
            carrier.retry.stack_slots.as_slice(),
            [
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: crate::deopt::JitLocation::Register(2),
                },
            ]
        )
        || !matches!(
            carrier.completed.stack_slots.as_slice(),
            [
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: crate::deopt::JitLocation::Register(0),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: crate::deopt::JitLocation::Register(1),
                },
                crate::deopt::DeoptLiveLocal {
                    interp_slot: 2,
                    jit_location: crate::deopt::JitLocation::Register(2),
                },
            ]
        )
    {
        return Err("indexed-write status carrier violates fixed-register ABI".into());
    }
    match (
        carrier.completed.live_locals.as_slice(),
        carrier.completed_changed_slot,
        changed_local,
    ) {
        ([], None, None) => {}
        (
            [crate::deopt::DeoptLiveLocal {
                interp_slot,
                jit_location: crate::deopt::JitLocation::Register(3),
                ..
            }],
            Some((changed_slot, IndexedWriteChangedSlotRepresentation::NumericI64)),
            Some(value),
        ) if *interp_slot == changed_slot && builder.func.dfg.value_type(value) == I64 => {}
        (
            [crate::deopt::DeoptLiveLocal {
                interp_slot,
                jit_location: crate::deopt::JitLocation::Register(3),
                ..
            }],
            Some((changed_slot, IndexedWriteChangedSlotRepresentation::NumberF64Bits)),
            Some(value),
        ) if *interp_slot == changed_slot && builder.func.dfg.value_type(value) == F64 => {}
        _ => return Err("indexed-write status carrier changed-local ABI mismatch".into()),
    }

    let retry_block = builder.create_block();
    let handled_test = builder.create_block();
    let completed_block = builder.create_block();
    let invalid_block = builder.create_block();
    let merge = builder.create_block();
    builder.append_block_param(merge, I64);
    let miss = builder
        .ins()
        .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_MISS);
    builder
        .ins()
        .brif(miss, retry_block, &[], handled_test, &[]);

    let value_bits = builder.ins().bitcast(
        I64,
        cranelift_codegen::ir::MemFlags::new(),
        original_operands[2],
    );
    let zero = builder.ins().iconst(I64, 0);
    builder.switch_to_block(retry_block);
    builder.seal_block(retry_block);
    let retry_id = builder.ins().iconst(I64, retry_site_id);
    let retry_call = builder.ins().call(
        trip_ref,
        &[
            retry_id,
            original_operands[0],
            original_operands[1],
            value_bits,
            zero,
        ],
    );
    let retry_sentinel = builder.inst_results(retry_call)[0];
    builder.ins().jump(merge, &[retry_sentinel]);

    builder.switch_to_block(handled_test);
    builder.seal_block(handled_test);
    let handled =
        builder
            .ins()
            .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_OK);
    builder
        .ins()
        .brif(handled, completed_block, &[], invalid_block, &[]);

    builder.switch_to_block(completed_block);
    builder.seal_block(completed_block);
    let completed_id = builder.ins().iconst(I64, completed_site_id);

    let completed_local = match (carrier.completed_changed_slot, changed_local) {
        (Some((_, IndexedWriteChangedSlotRepresentation::NumberF64Bits)), Some(value)) => builder
            .ins()
            .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), value),
        (_, Some(value)) => value,
        (None, None) => zero,
        _ => return Err("indexed-write status carrier changed-local ABI vanished".into()),
    };
    let completed_call = builder.ins().call(
        trip_ref,
        &[
            completed_id,
            original_operands[0],
            original_operands[1],
            value_bits,
            completed_local,
        ],
    );
    let completed_sentinel = builder.inst_results(completed_call)[0];
    builder.ins().jump(merge, &[completed_sentinel]);

    builder.switch_to_block(invalid_block);
    builder.seal_block(invalid_block);
    builder.ins().trap(TrapCode::unwrap_user(1));

    builder.switch_to_block(merge);
    builder.seal_block(merge);
    let sentinel = builder.block_params(merge)[0];
    let result = if return_type == F64 {
        builder.ins().fcvt_from_sint(F64, sentinel)
    } else {
        sentinel
    };
    builder.ins().return_(&[result]);
    Ok(())
}

pub(super) fn emit_first_paired_indexed_write_status_continue(
    builder: &mut FunctionBuilder,
    status: Value,
    trip_ref: FuncRef,
    carrier: &IndexedWriteStatusDeoptCarrier,
    retry_site_id: i64,
    original_operands: [Value; 3],
) -> Result<(), String> {
    let return_type = match builder.func.signature.returns.as_slice() {
        [result] if result.value_type == I64 || result.value_type == F64 => result.value_type,
        _ => return Err("paired indexed-write status requires one scalar return".into()),
    };
    if builder.func.dfg.value_type(status) != I64
        || builder.func.dfg.value_type(original_operands[0]) != I64
        || builder.func.dfg.value_type(original_operands[1]) != I64
        || builder.func.dfg.value_type(original_operands[2]) != F64
        || retry_site_id < 0
        || !matches!(
            carrier.retry.reason,
            crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE
            }
        )
        || !matches!(
            carrier.completed.reason,
            crate::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id: crate::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE
            }
        )
        || !matches!(
            carrier.completed_changed_slot,
            Some((_, IndexedWriteChangedSlotRepresentation::NumberF64Bits))
        )
        || carrier.retry.resume_pc >= carrier.completed.resume_pc
        || carrier.retry.stack_depth != 3
        || carrier.retry.live_locals.len() != 0
    {
        return Err("paired indexed-write first status carrier violates ABI".into());
    }
    let miss_block = builder.create_block();
    let handled_test = builder.create_block();
    let continue_block = builder.create_block();
    let invalid_block = builder.create_block();

    let value_bits = builder.ins().bitcast(
        I64,
        cranelift_codegen::ir::MemFlags::new(),
        original_operands[2],
    );
    let zero = builder.ins().iconst(I64, 0);
    let miss = builder
        .ins()
        .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_MISS);
    builder.ins().brif(miss, miss_block, &[], handled_test, &[]);
    builder.switch_to_block(miss_block);
    builder.seal_block(miss_block);
    let retry_id = builder.ins().iconst(I64, retry_site_id);
    let retry_call = builder.ins().call(
        trip_ref,
        &[
            retry_id,
            original_operands[0],
            original_operands[1],
            value_bits,
            zero,
        ],
    );
    let retry_sentinel = builder.inst_results(retry_call)[0];
    let result = if return_type == F64 {
        builder.ins().fcvt_from_sint(F64, retry_sentinel)
    } else {
        retry_sentinel
    };
    builder.ins().return_(&[result]);

    builder.switch_to_block(handled_test);
    builder.seal_block(handled_test);
    let handled =
        builder
            .ins()
            .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_OK);
    builder
        .ins()
        .brif(handled, continue_block, &[], invalid_block, &[]);

    builder.switch_to_block(invalid_block);
    builder.seal_block(invalid_block);
    builder.ins().trap(TrapCode::unwrap_user(1));

    builder.switch_to_block(continue_block);
    builder.seal_block(continue_block);
    Ok(())
}

pub(super) fn emit_first_paired_indexed_write_frame_base_continue(
    builder: &mut FunctionBuilder,
    status: Value,
    trip_ref: FuncRef,
    retry: &IndexedWriteRetryTransport,
    retry_site_id: i64,
    local_vars: &[Variable],
    original_operands: [Value; 3],
) -> Result<(), String> {
    let return_type = match builder.func.signature.returns.as_slice() {
        [result] if result.value_type == I64 || result.value_type == F64 => result.value_type,
        _ => return Err("paired frame-base status requires one scalar return".into()),
    };
    if builder.func.dfg.value_type(status) != I64 || retry_site_id < 0 {
        return Err("paired frame-base status ABI mismatch".into());
    }
    let miss_block = builder.create_block();
    let handled_test = builder.create_block();
    let continue_block = builder.create_block();
    let invalid_block = builder.create_block();
    let miss = builder
        .ins()
        .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_MISS);
    builder.ins().brif(miss, miss_block, &[], handled_test, &[]);

    builder.switch_to_block(miss_block);
    builder.seal_block(miss_block);
    let sentinel = emit_indexed_write_retry_trip(
        builder,
        retry,
        trip_ref,
        retry_site_id,
        local_vars,
        original_operands,
    )?;
    let result = if return_type == F64 {
        builder.ins().fcvt_from_sint(F64, sentinel)
    } else {
        sentinel
    };
    builder.ins().return_(&[result]);

    builder.switch_to_block(handled_test);
    builder.seal_block(handled_test);
    let handled =
        builder
            .ins()
            .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_OK);
    builder
        .ins()
        .brif(handled, continue_block, &[], invalid_block, &[]);

    builder.switch_to_block(invalid_block);
    builder.seal_block(invalid_block);
    builder.ins().trap(TrapCode::unwrap_user(1));

    builder.switch_to_block(continue_block);
    builder.seal_block(continue_block);
    Ok(())
}

pub(super) fn emit_second_paired_indexed_write_frame_base_exits(
    builder: &mut FunctionBuilder,
    status: Value,
    trip_ref: FuncRef,
    retry: &IndexedWriteRetryTransport,
    retry_site_id: i64,
    completion: &IndexedPostWriteResumeContract,
    completion_site_id: i64,
    local_vars: &[Variable],
    original_operands: [Value; 3],
) -> Result<(), String> {
    let return_type = match builder.func.signature.returns.as_slice() {
        [result] if result.value_type == I64 || result.value_type == F64 => result.value_type,
        _ => return Err("paired frame-base status requires one scalar return".into()),
    };
    if builder.func.dfg.value_type(status) != I64
        || retry_site_id < 0
        || completion_site_id < 0
        || retry_site_id == completion_site_id
        || retry.deopt_site().resume_pc >= completion.deopt_site.resume_pc
        || retry.deopt_site().stack_depth != 3
        || completion.deopt_site.stack_depth != 0
    {
        return Err("paired second frame-base status ABI mismatch".into());
    }
    let completion_plan =
        typed_array_multi_receiver_indexed_post_write_frame_base_deopt_plan(&completion.deopt_site)
            .ok_or("paired second frame-base completion layout is invalid")?;
    let retry_block = builder.create_block();
    let handled_test = builder.create_block();
    let completed_block = builder.create_block();
    let invalid_block = builder.create_block();
    let merge = builder.create_block();
    builder.append_block_param(merge, I64);
    let miss = builder
        .ins()
        .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_MISS);
    builder
        .ins()
        .brif(miss, retry_block, &[], handled_test, &[]);

    builder.switch_to_block(retry_block);
    builder.seal_block(retry_block);
    let retry_sentinel = emit_indexed_write_retry_trip(
        builder,
        retry,
        trip_ref,
        retry_site_id,
        local_vars,
        original_operands,
    )?;
    builder.ins().jump(merge, &[retry_sentinel]);

    builder.switch_to_block(handled_test);
    builder.seal_block(handled_test);
    let handled =
        builder
            .ins()
            .icmp_imm(IntCC::Equal, status, crate::deopt::JIT_SETINDEX_STATUS_OK);
    builder
        .ins()
        .brif(handled, completed_block, &[], invalid_block, &[]);

    builder.switch_to_block(completed_block);
    builder.seal_block(completed_block);
    let completed_sentinel = emit_cwc_suffix_frame_base_deopt_trip(
        builder,
        &completion_plan,
        trip_ref,
        completion_site_id,
        local_vars,
    )?;
    builder.ins().jump(merge, &[completed_sentinel]);

    builder.switch_to_block(invalid_block);
    builder.seal_block(invalid_block);
    builder.ins().trap(TrapCode::unwrap_user(1));

    builder.switch_to_block(merge);
    builder.seal_block(merge);
    let sentinel = builder.block_params(merge)[0];
    let result = if return_type == F64 {
        builder.ins().fcvt_from_sint(F64, sentinel)
    } else {
        sentinel
    };
    builder.ins().return_(&[result]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::emit_first_paired_indexed_write_status_continue;
    use crate::continuation_roles::PreservedLiveSlotContract;
    use crate::translator::indexed_write_resume::indexed_write_status_deopt_carrier;
    use crate::translator::{
        IndexedWriteChangedSlotRepresentation as C, IndexedWriteOperandRepresentation as R,
        IndexedWriteStatusTransaction,
    };
    use cranelift_codegen::ir::{types::F64, types::I64, AbiParam, InstBuilder};
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    fn first_transaction() -> IndexedWriteStatusTransaction {
        IndexedWriteStatusTransaction {
            preservation: PreservedLiveSlotContract {
                write_pc: 25,
                retry_resume_pc: 25,
                resume_pc: 27,
                changed_slots: vec![11],
                retry_preserved_slots: vec![1, 3, 11],
                completed_preserved_slots: vec![1, 3, 11],
                strict: true,
            },
            operand_representations: [R::BorrowedObjectBits, R::NumericI64, R::NumberF64Bits],
            changed_slot_representations: vec![(11, C::NumberF64Bits)],
            receiver_root_slot: 3,
            integer_key_admitted: true,
            miss_means_no_write: true,
            ok_means_write_committed: true,
        }
    }

    #[test]
    fn first_paired_status_emitter_verifies_a_terminated_split_before_continuing() {
        let mut module = JITModule::new(
            JITBuilder::new(cranelift_module::default_libcall_names())
                .expect("construct JIT module"),
        );
        let mut trip_signature = module.make_signature();
        for _ in 0..5 {
            trip_signature.params.push(AbiParam::new(I64));
        }
        trip_signature.returns.push(AbiParam::new(I64));
        let trip = module
            .declare_function("paired_status_trip", Linkage::Import, &trip_signature)
            .expect("declare trip import");
        let mut context = module.make_context();
        context.func.signature.params.push(AbiParam::new(I64));
        context.func.signature.params.push(AbiParam::new(I64));
        context.func.signature.params.push(AbiParam::new(I64));
        context.func.signature.params.push(AbiParam::new(F64));
        context.func.signature.returns.push(AbiParam::new(I64));
        let mut builder_context = FunctionBuilderContext::new();
        {
            let mut builder = FunctionBuilder::new(&mut context.func, &mut builder_context);
            let entry = builder.create_block();
            builder.append_block_params_for_function_params(entry);
            builder.switch_to_block(entry);
            builder.seal_block(entry);
            let params = builder.block_params(entry).to_vec();
            let trip_ref = module.declare_func_in_func(trip, &mut builder.func);
            let carrier = indexed_write_status_deopt_carrier(&first_transaction())
                .expect("typed first-write carrier");
            emit_first_paired_indexed_write_status_continue(
                &mut builder,
                params[0],
                trip_ref,
                &carrier,
                0,
                [params[1], params[2], params[3]],
            )
            .expect("emit split");
            let continuation_result = builder.ins().iconst(I64, 7);
            builder.ins().return_(&[continuation_result]);
            builder.finalize();
        }
        cranelift_codegen::verify_function(&context.func, module.isa().flags())
            .expect("the emitted first-status split verifies");
    }
}
