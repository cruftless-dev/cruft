use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{F64, I64};
use cranelift_codegen::ir::{FuncRef, InstBuilder, Value as ClValue};
use cranelift_frontend::FunctionBuilder;
use std::fmt::Display;

use super::admission_rewrite::{
    CountedCallRegionHelperStatusCarrier,
    CountedCallRegionStaticReasonDynamicPayloadSidecarContract,
};

#[allow(dead_code)]
pub(super) fn emit_counted_call_region_generated_branch_trip_call(
    builder: &mut FunctionBuilder,
    status: ClValue,
    current_induction: ClValue,
    trip_ref: FuncRef,
    payload: &CountedCallRegionStaticReasonDynamicPayloadSidecarContract,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> Result<(), String> {
    use crate::deopt::{DeoptLiveLocal, DeoptReason, DeoptSite};

    let tag_shift = builder.ins().iconst(
        I64,
        i64::from(CountedCallRegionHelperStatusCarrier::failure_tag_shift()),
    );
    let shifted = builder.ins().ushr(status, tag_shift);
    let byte_mask = builder.ins().iconst(I64, 0xff);
    let tag = builder.ins().band(shifted, byte_mask);
    let expected_tag = builder
        .ins()
        .iconst(I64, CountedCallRegionHelperStatusCarrier::failure_tag());
    let failed = builder.ins().icmp(IntCC::Equal, tag, expected_tag);
    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    builder
        .ins()
        .brif(failed, deopt_block, &[], cont_block, &[]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id = deopt_sites.len() as i64;
    let site_id_v = builder.ins().iconst(I64, site_id);
    let prefix_mask = builder.ins().iconst(
        I64,
        CountedCallRegionHelperStatusCarrier::committed_prefix_mask(),
    );
    let committed_prefix = builder.ins().band(status, prefix_mask);
    deopt_sites.push(DeoptSite {
        reason: DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc: payload
                .payload
                .lowering
                .emitter
                .consumer
                .payload
                .boundary
                .candidate
                .call_pc as u32,
            loop_head_pc: payload
                .payload
                .lowering
                .emitter
                .consumer
                .payload
                .loop_head_pc,
            induction_slot: u32::from(payload.payload.reconstructed_interp_slot),
            committed_prefix_count: payload.static_reason_committed_prefix_count,
        },
        resume_pc: payload.payload.lowering.emitter.resume_pc,
        live_locals: vec![DeoptLiveLocal {
            interp_slot: payload.payload.reconstructed_interp_slot,
            jit_location: payload.payload.reconstructed_location,
        }],
        stack_depth: payload.payload.lowering.stack_depth,
        stack_slots: vec![],
    });
    let zero0 = builder.ins().iconst(I64, 0);
    let zero1 = builder.ins().iconst(I64, 0);
    let call_inst = builder.ins().call(
        trip_ref,
        &[site_id_v, current_induction, committed_prefix, zero0, zero1],
    );
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    Ok(())
}

pub(super) fn emit_counted_call_region_existing_site_branch_trip_call(
    builder: &mut FunctionBuilder,
    status: ClValue,
    current_induction: ClValue,
    trip_ref: FuncRef,
    site_id: usize,
) -> Result<(), String> {
    let tag_shift = builder.ins().iconst(
        I64,
        i64::from(CountedCallRegionHelperStatusCarrier::failure_tag_shift()),
    );
    let shifted = builder.ins().ushr(status, tag_shift);
    let byte_mask = builder.ins().iconst(I64, 0xff);
    let tag = builder.ins().band(shifted, byte_mask);
    let expected_tag = builder
        .ins()
        .iconst(I64, CountedCallRegionHelperStatusCarrier::failure_tag());
    let failed = builder.ins().icmp(IntCC::Equal, tag, expected_tag);
    let deopt_block = builder.create_block();
    let cont_block = builder.create_block();
    builder
        .ins()
        .brif(failed, deopt_block, &[], cont_block, &[]);

    builder.switch_to_block(deopt_block);
    builder.seal_block(deopt_block);
    let site_id_v = builder.ins().iconst(I64, site_id as i64);
    let prefix_mask = builder.ins().iconst(
        I64,
        CountedCallRegionHelperStatusCarrier::committed_prefix_mask(),
    );
    let committed_prefix = builder.ins().band(status, prefix_mask);
    let zero0 = builder.ins().iconst(I64, 0);
    let zero1 = builder.ins().iconst(I64, 0);
    let call_inst = builder.ins().call(
        trip_ref,
        &[site_id_v, current_induction, committed_prefix, zero0, zero1],
    );
    let sentinel = builder.inst_results(call_inst)[0];
    let sentinel_f64 = builder.ins().fcvt_from_sint(F64, sentinel);
    builder.ins().return_(&[sentinel_f64]);

    builder.switch_to_block(cont_block);
    builder.seal_block(cont_block);
    Ok(())
}

pub(super) fn emit_counted_call_region_existing_site_branch_trip_call_with_success_contract(
    builder: &mut FunctionBuilder,
    status: ClValue,
    current_induction: ClValue,
    trip_ref: FuncRef,
    site_id: usize,
    status_ok_committed_prefix_count: u32,
    status_ok_continuation_op: &str,
    status_ok_result_discard_ready: bool,
) -> Result<(), String> {
    if status_ok_committed_prefix_count != 1 {
        return Err(format!(
            "factory object push status OK commits {status_ok_committed_prefix_count} prefixes; expected exactly one"
        ));
    }
    if status_ok_continuation_op != "Pop" || !status_ok_result_discard_ready {
        return Err(format!(
            "factory object push status OK requires post-call Pop discard continuation; got op={status_ok_continuation_op} discard_ready={status_ok_result_discard_ready}"
        ));
    }
    emit_counted_call_region_existing_site_branch_trip_call(
        builder,
        status,
        current_induction,
        trip_ref,
        site_id,
    )
}

pub(super) fn trace_call_direct2_obj_num_void_status_consumer(
    pc: usize,
    callee_slot: u16,
    status_consumer: &str,
    trip_ref_available: bool,
    osr_resume_mode: impl Display,
    osr_deopt_block_available: bool,
    deopt_site_count: usize,
    status_contract: &str,
    status_action: &str,
) {
    eprintln!(
        "[lejit-call-sideeffect-void-status-consumer] pc={pc} callee_slot={callee_slot} status_value_emitted=true status_consumer={status_consumer} trip_ref_available={trip_ref_available} osr_resume_mode={osr_resume_mode} osr_deopt_block_available={osr_deopt_block_available} deopt_site_count={deopt_site_count} {status_contract} action={status_action} next=broaden-neutral-policy-exhaustion-or-next-receiver",
    );
}
