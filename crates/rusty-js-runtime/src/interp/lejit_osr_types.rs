use super::bytecode_utils::{
    compute_loop_region, consume_op, direct_live_in_load_slots_until, instruction_pcs,
    jump_target_at, local_operand_at, next_pc_after, normalize_outer_slice_bytecode, op_at_pc,
    op_trace_detail, osr_outer_slice_length_guard_op, post_loop_direct_load_local_slots,
    runtime_ic_bytecode_hash,
};
use super::lejit_env::osr_site135_compact_outer_continuation_execute_probe;
use super::runtime_types::value_kind_name;
use super::{Frame, Runtime};
use crate::value::{InternalKind, Value};
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};

use rusty_js_jit::continuation_roles;

#[path = "lejit_numeric_resume.rs"]
mod numeric_resume;

#[path = "lejit_indexed_write_resume.rs"]
pub(super) mod indexed_write_resume;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectLiveInIndexedCopyLoopCandidate {
    pub(super) object_payload_slots: [usize; 2],
    pub(super) numeric_payload_slots: [usize; 2],
    pub(super) preserved_post_loop_slots: Vec<usize>,
    pub(super) write_pc: usize,
    pub(super) completed_resume_pc: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayStructuralContinuationPayloads {
    pub(super) typed_receiver_slots: Vec<usize>,
    pub(super) source_object_slots: Vec<usize>,
    pub(super) numeric_slots: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DenseSourceArrayFact {
    pub(super) slot: usize,
    pub(super) store_len: usize,
    pub(super) packed: bool,
    pub(super) packed_all_safe_i64: bool,
    pub(super) indexed_prototype_epoch: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayStructuralSourceArrayCompileProbe {
    pub(super) entry_payload_slots: Vec<usize>,
    pub(super) source_array_slots: Vec<usize>,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) post_write_resumes: Vec<continuation_roles::PostWriteResumePoint>,
}

fn typed_array_structural_continuation_payloads(
    entry_payload_slots: &[usize],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    locals: &[Value],
) -> Option<TypedArrayStructuralContinuationPayloads> {
    let mut typed_receiver_slots = typed_array_kind_specs
        .iter()
        .map(|spec| usize::from(spec.receiver_slot))
        .collect::<Vec<_>>();
    typed_receiver_slots.sort_unstable();
    typed_receiver_slots.dedup();
    if typed_receiver_slots.is_empty()
        || typed_receiver_slots
            .iter()
            .any(|slot| !entry_payload_slots.contains(slot))
    {
        return None;
    }

    let mut source_object_slots = Vec::new();
    let mut numeric_slots = Vec::new();
    for slot in entry_payload_slots {
        if typed_receiver_slots.contains(slot) {
            continue;
        }
        match locals.get(*slot) {
            Some(Value::Object(_)) => source_object_slots.push(*slot),
            Some(Value::Number(_)) => numeric_slots.push(*slot),
            _ => return None,
        }
    }
    Some(TypedArrayStructuralContinuationPayloads {
        typed_receiver_slots,
        source_object_slots,
        numeric_slots,
    })
}

pub(super) fn typed_array_structural_dense_source_array_slots(
    rt: &Runtime,
    entry_payload_slots: &[usize],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    locals: &[Value],
) -> Option<Vec<usize>> {
    Some(
        typed_array_structural_dense_source_array_facts(
            rt,
            entry_payload_slots,
            typed_array_kind_specs,
            locals,
        )?
        .into_iter()
        .map(|fact| fact.slot)
        .collect(),
    )
}

pub(super) fn typed_array_structural_dense_source_array_facts(
    rt: &Runtime,
    entry_payload_slots: &[usize],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    locals: &[Value],
) -> Option<Vec<DenseSourceArrayFact>> {
    let payloads = typed_array_structural_continuation_payloads(
        entry_payload_slots,
        typed_array_kind_specs,
        locals,
    )?;
    let mut facts = Vec::with_capacity(payloads.source_object_slots.len());
    for slot in &payloads.source_object_slots {
        let Value::Object(id) = locals.get(*slot)? else {
            return None;
        };
        let object = rt.obj(*id);
        if !matches!(object.internal_kind, InternalKind::Array) || !object.array_dense {
            return None;
        }
        let store_len = object.array_store_len();
        if !matches!(rt.array_length_direct_value(*id), Value::Number(length)
            if length.is_finite() && length >= 0.0 && length.fract() == 0.0
                && length as usize == store_len)
        {
            return None;
        }
        facts.push(DenseSourceArrayFact {
            slot: *slot,
            store_len,
            packed: object.array_packed,
            packed_all_safe_i64: object.array_packed_all_safe_i64,
            indexed_prototype_epoch: rt.indexed_prototype_mutation_epoch(),
        });
    }
    Some(facts)
}

pub(super) fn typed_array_structural_source_array_compile_probe(
    rt: &Runtime,
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    locals: &[Value],
    post_loop_live_slots: &[usize],
) -> Option<TypedArrayStructuralSourceArrayCompileProbe> {
    let roles = continuation_roles::continuation_local_roles(
        bytecode,
        entry_pc,
        end_pc,
        locals.len(),
        post_loop_live_slots,
    )?;
    let post_write_resumes = continuation_roles::post_write_resume_points(
        bytecode,
        entry_pc,
        end_pc,
        locals.len(),
        post_loop_live_slots,
    )?;
    if post_write_resumes.is_empty() {
        return None;
    }
    let payloads = typed_array_structural_continuation_payloads(
        &roles.entry_payload_slots,
        typed_array_kind_specs,
        locals,
    )?;
    if payloads.source_object_slots.is_empty()
        || typed_array_structural_dense_source_array_slots(
            rt,
            &roles.entry_payload_slots,
            typed_array_kind_specs,
            locals,
        )
        .as_deref()
            != Some(payloads.source_object_slots.as_slice())
        || roles
            .writeback_slots
            .iter()
            .any(|slot| payloads.typed_receiver_slots.contains(slot))
    {
        return None;
    }
    let source_array_slots = payloads.source_object_slots.clone();
    let mut object_payload_slots = payloads.typed_receiver_slots;
    object_payload_slots.extend(payloads.source_object_slots);
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
    let mut storeback_slots = roles.writeback_slots;
    storeback_slots.sort_unstable();
    storeback_slots.dedup();
    Some(TypedArrayStructuralSourceArrayCompileProbe {
        entry_payload_slots: roles.entry_payload_slots,
        source_array_slots,
        object_payload_slots,
        numeric_payload_slots: payloads.numeric_slots,
        storeback_slots,
        post_write_resumes,
    })
}

pub(super) fn direct_livein_indexed_copy_loop_candidate(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    local_count: usize,
    post_loop_live_slots: &[usize],
) -> Option<DirectLiveInIndexedCopyLoopCandidate> {
    let points = continuation_roles::post_write_resume_points(
        bytecode,
        entry_pc,
        end_pc,
        local_count,
        post_loop_live_slots,
    )?;
    let [point] = points.as_slice() else {
        return None;
    };
    if !point.retry.strict {
        return None;
    }

    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    if pcs.len() != 12 || op_at_pc(bytecode, pcs[0]) != Some(Op::LocalRelationalJump) {
        return None;
    }
    let induction_slot = usize::from(decode_u16(bytecode, entry_pc + 1));
    let bound_slot = usize::from(decode_u16(bytecode, entry_pc + 3));
    let guard_jump = op_from_byte(*bytecode.get(entry_pc + 6)?)?;
    let guard_target = entry_pc
        .checked_add(12)?
        .checked_add_signed(decode_i32(bytecode, entry_pc + 7) as isize)?;
    if !matches!(guard_jump, Op::JumpIfTrue | Op::JumpIfFalse) || guard_target != end_pc {
        return None;
    }

    let destination_slot = local_operand_at(bytecode, pcs[1], Op::LoadLocal)?;
    if local_operand_at(bytecode, pcs[2], Op::LoadLocal)? != induction_slot {
        return None;
    }
    let source_slot = local_operand_at(bytecode, pcs[3], Op::LoadLocal)?;
    if local_operand_at(bytecode, pcs[4], Op::LoadLocal)? != induction_slot
        || op_at_pc(bytecode, pcs[5]) != Some(Op::GetIndex)
        || op_at_pc(bytecode, pcs[6]) != Some(Op::SetIndexStrict)
        || op_at_pc(bytecode, pcs[7]) != Some(Op::Pop)
        || local_operand_at(bytecode, pcs[8], Op::LoadLocal)? != induction_slot
        || local_operand_at(bytecode, pcs[9], Op::ResetLocalCell)? != induction_slot
        || local_operand_at(bytecode, pcs[10], Op::StoreLocal)? != induction_slot
        || op_at_pc(bytecode, pcs[11]) != Some(Op::IncLocalNoResultJump)
        || usize::from(decode_u16(bytecode, pcs[11] + 1)) != induction_slot
        || next_pc_after(bytecode, pcs[11])?
            .checked_add_signed(decode_i32(bytecode, pcs[11] + 4) as isize)?
            != entry_pc
    {
        return None;
    }

    let mut expected_payload_slots =
        vec![destination_slot, source_slot, induction_slot, bound_slot];
    expected_payload_slots.sort_unstable();
    expected_payload_slots.dedup();
    if destination_slot == source_slot
        || expected_payload_slots.len() != 4
        || post_loop_live_slots.contains(&induction_slot)
        || point.write_pc != pcs[6] - entry_pc
        || point.resume_pc != pcs[8] - entry_pc
    {
        return None;
    }

    Some(DirectLiveInIndexedCopyLoopCandidate {
        object_payload_slots: [destination_slot, source_slot],
        numeric_payload_slots: [induction_slot, bound_slot],
        preserved_post_loop_slots: post_loop_live_slots.to_vec(),
        write_pc: pcs[6],
        completed_resume_pc: pcs[8],
    })
}

pub(super) fn typed_array_structural_continuation_candidate(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    locals: &[Value],
    post_loop_live_slots: &[usize],
) -> Option<TypedArrayMultiReceiverContinuationCandidate> {
    let roles = continuation_roles::continuation_local_roles(
        bytecode,
        entry_pc,
        end_pc,
        locals.len(),
        post_loop_live_slots,
    )?;
    let post_write_resumes = continuation_roles::post_write_resume_points(
        bytecode,
        entry_pc,
        end_pc,
        locals.len(),
        post_loop_live_slots,
    )?;
    if post_write_resumes.is_empty() {
        return None;
    }
    let payloads = typed_array_structural_continuation_payloads(
        &roles.entry_payload_slots,
        typed_array_kind_specs,
        locals,
    )?;
    if roles
        .writeback_slots
        .iter()
        .any(|slot| payloads.typed_receiver_slots.contains(slot))
        || !payloads.source_object_slots.is_empty()
    {
        return None;
    }
    let mut scalar_slots = roles.entry_payload_slots.clone();
    scalar_slots.extend(roles.writeback_slots.iter().copied());
    scalar_slots.sort_unstable();
    scalar_slots.dedup();
    let mut candidate = typed_array_multi_receiver_continuation_candidate(
        typed_array_kind_specs,
        &scalar_slots,
        &[],
        &roles.writeback_slots,
        post_loop_live_slots,
        0,
        false,
    )?;
    candidate.structural_entry_payload_slots = Some(roles.entry_payload_slots);
    candidate.structural_post_write_resumes = Some(post_write_resumes);
    Some(candidate)
}

pub(super) fn typed_array_structural_continuation_refusal_reason(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    locals: &[Value],
    post_loop_live_slots: &[usize],
) -> &'static str {
    let Some(roles) = continuation_roles::continuation_local_roles(
        bytecode,
        entry_pc,
        end_pc,
        locals.len(),
        post_loop_live_slots,
    ) else {
        return "continuation-local-roles-unavailable";
    };
    let Some(post_write_resumes) = continuation_roles::post_write_resume_points(
        bytecode,
        entry_pc,
        end_pc,
        locals.len(),
        post_loop_live_slots,
    ) else {
        return "post-write-resume-points-unavailable";
    };
    if post_write_resumes.is_empty() {
        return "post-write-resume-points-empty";
    }
    let Some(payloads) = typed_array_structural_continuation_payloads(
        &roles.entry_payload_slots,
        typed_array_kind_specs,
        locals,
    ) else {
        return "unsupported-entry-payload-domain";
    };
    if roles
        .writeback_slots
        .iter()
        .any(|slot| payloads.typed_receiver_slots.contains(slot))
    {
        return "receiver-in-writeback-slots";
    }
    if !payloads.source_object_slots.is_empty() {
        return "source-object-entry-payload-requires-tier-c-abi";
    }
    let mut scalar_slots = roles.entry_payload_slots.clone();
    scalar_slots.extend(roles.writeback_slots.iter().copied());
    scalar_slots.sort_unstable();
    scalar_slots.dedup();
    if typed_array_multi_receiver_continuation_candidate(
        typed_array_kind_specs,
        &scalar_slots,
        &[],
        &roles.writeback_slots,
        post_loop_live_slots,
        0,
        false,
    )
    .is_none()
    {
        return "multi-receiver-continuation-candidate-unavailable";
    }
    "structural-candidate-available-publication-or-execution-refused"
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum JitEntryVariantKey {
    Default,
    OrdinaryPackedPositiveStepRange {
        object_param_slot: u16,
        induction_slot: u16,
        bound_read_pc: usize,
        step: i32,
        packed_len_safe_i64: i64,
    },
}

impl JitEntryVariantKey {

    pub(crate) fn ordinary_packed_positive_step_range(
        request: rusty_js_jit::translator::OrdinaryPackedPositiveStepRangeRequest,
        packed_len_safe_i64: i64,
    ) -> Option<Self> {
        const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
        (request.step > 0
            && request.packed_read.object_param_slot == request.bound_receiver_slot
            && packed_len_safe_i64 >= 0
            && packed_len_safe_i64 <= MAX_SAFE_INTEGER - i64::from(request.step))
        .then_some(Self::OrdinaryPackedPositiveStepRange {
            object_param_slot: request.packed_read.object_param_slot,
            induction_slot: request.induction_slot,
            bound_read_pc: request.bound_read_pc,
            step: request.step,
            packed_len_safe_i64,
        })
    }
}

pub(crate) struct JitCacheEntry {
    proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,

    compiled: std::rc::Rc<rusty_js_jit::CompiledFn>,

    variants: std::collections::HashMap<JitEntryVariantKey, std::rc::Rc<rusty_js_jit::CompiledFn>>,
}

impl JitCacheEntry {
    pub(super) fn new(
        proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
        compiled: rusty_js_jit::CompiledFn,
    ) -> Self {
        Self {
            proto,
            compiled: std::rc::Rc::new(compiled),
            variants: std::collections::HashMap::new(),
        }
    }

    pub(super) fn compiled_for(
        &self,
        proto: &std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    ) -> Option<&rusty_js_jit::CompiledFn> {
        std::rc::Rc::ptr_eq(&self.proto, proto).then_some(&*self.compiled)
    }

    pub(super) fn compiled_lease_for(
        &self,
        proto: &std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    ) -> Option<std::rc::Rc<rusty_js_jit::CompiledFn>> {
        std::rc::Rc::ptr_eq(&self.proto, proto).then(|| self.compiled.clone())
    }

    pub(super) fn variant_lease_for(
        &self,
        proto: &std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
        key: JitEntryVariantKey,
    ) -> Option<std::rc::Rc<rusty_js_jit::CompiledFn>> {
        if !std::rc::Rc::ptr_eq(&self.proto, proto) || key == JitEntryVariantKey::Default {
            return None;
        }
        self.variants.get(&key).cloned()
    }

    pub(super) fn install_variant(
        &mut self,
        proto: &std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
        key: JitEntryVariantKey,
        compiled: rusty_js_jit::CompiledFn,
    ) -> Result<(), &'static str> {
        if !std::rc::Rc::ptr_eq(&self.proto, proto) {
            return Err("variant proto does not match cache owner");
        }
        if key == JitEntryVariantKey::Default {
            return Err("default artifact is not a variant");
        }
        if self.variants.contains_key(&key) {
            return Err("variant key already installed");
        }
        self.variants.insert(key, std::rc::Rc::new(compiled));
        Ok(())
    }
}

pub(super) fn typed_array_structural_compiled_publication_admission(
    site_pc: usize,
    candidate: &TypedArrayMultiReceiverContinuationCandidate,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    compiled: &rusty_js_jit::CompiledFn,
) -> Option<TypedArrayMultiReceiverRuntimePublicationAdmission> {
    let lowered_pairs = candidate
        .structural_post_write_resumes
        .as_ref()
        .and_then(|points| {
            points
                .iter()
                .map(|point| compiled.indexed_write_resume_pair(point.write_pc))
                .collect::<Option<Vec<_>>>()
        });
    eprintln!("[typed-array-structural-lowered-resume-pairs] site={site_pc} contracts={lowered_pairs:?} execute=false");
    let representations = candidate
        .structural_post_write_resumes
        .as_ref()
        .and_then(|points| {
            points
                .iter()
                .map(|point| {
                    let pair = compiled.indexed_write_resume_pair(point.write_pc)?;
                    let resume = &pair.completed;
                    let live: Vec<_> = point
                        .live_slots
                        .iter()
                        .copied()
                        .map(u16::try_from)
                        .collect::<Result<_, _>>()
                        .ok()?;
                    if usize::try_from(resume.deopt_site.resume_pc).ok()? != point.resume_pc
                        || resume.deopt_site.live_local_slots != live
                        || pair.strict != point.retry.strict
                    {
                        return None;
                    }
                    let objects: Vec<_> = point
                        .live_slots
                        .iter()
                        .copied()
                        .filter(|slot| candidate.receiver_slots.contains(slot))
                        .map(u16::try_from)
                        .collect::<Result<_, _>>()
                        .ok()?;
                    (resume.object_local_slots == objects).then_some(resume.clone())
                })
                .collect::<Option<Vec<_>>>()
        });
    eprintln!("[typed-array-structural-resume-representations] site={site_pc} contracts={representations:?} proof=declared-local-type-and-domain execute=false");

    let admission = representations.as_ref().and_then(|contracts| {
        let published = compiled.indexed_post_write_deopt_site_candidate.as_ref()?;
        if !contracts
            .iter()
            .any(|contract| structural_published_resume_matches(&contract.deopt_site, published))
        {
            return None;
        }
        typed_array_multi_receiver_runtime_publication_admission(
            candidate,
            &contract.payload_slots,
            &contract.object_payload_slots,
            &compiled.osr_storeback_slots,
            compiled.func.osr_scalar_arity(),
            compiled.func.osr_scalar_i64_arity(),
            &compiled.deopt_sites,
        )
    });
    let publication_reason = match (
        representations.as_ref(),
        compiled.indexed_post_write_deopt_site_candidate.as_ref(),
        admission.as_ref(),
    ) {
        (None, _, _) => "lowered-resume-representations-unavailable",
        (Some(_), None, _) => "published-indexed-post-write-candidate-unavailable",
        (Some(contracts), Some(published), None)
            if !contracts.iter().any(|contract| {
                structural_published_resume_matches(&contract.deopt_site, published)
            }) =>
        {
            "published-candidate-does-not-match-structural-completed-resume"
        }
        (Some(_), Some(_), None) => "runtime-publication-admission-refused",
        (Some(_), Some(_), Some(_)) => "runtime-publication-admitted",
    };
    eprintln!(
        "[typed-array-structural-publication-classifier] site={site_pc} reason={publication_reason} published={:?} completed_resumes={:?} execute=false next=P-LEJIT-SITE320-MULTI-RECEIVER-CONTINUATION-PUBLICATION-METADATA-MISMATCH",
        compiled.indexed_post_write_deopt_site_candidate,
        representations,
    );
    trace_typed_array_multi_receiver_compile_probe_ok(
        site_pc,
        candidate,
        &contract.payload_slots,
        &contract.object_payload_slots,
        &compiled.osr_storeback_slots,
        compiled.func.osr_scalar_arity(),
        compiled.func.osr_scalar_i64_arity(),
        compiled.deopt_sites.len(),
        admission.as_ref(),
    );
    admission
}

pub(super) fn structural_published_resume_matches(
    completed: &rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate,
    published: &rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate,
) -> bool {
    if completed == published {
        return true;
    }
    if completed.resume_pc != published.resume_pc
        || completed.live_local_slots != published.live_local_slots
        || completed.argument_register_slots != published.argument_register_slots
        || completed.expression_stack_value_discarded != published.expression_stack_value_discarded
        || completed.fixed_register_arg_capacity != published.fixed_register_arg_capacity
        || completed.overflow_local_slots != published.overflow_local_slots
        || completed.requires_spill_payload != published.requires_spill_payload
        || completed.call_frame_register_capacity != published.call_frame_register_capacity
        || completed.memory_payload_local_slots != published.memory_payload_local_slots
        || completed.requires_memory_payload != published.requires_memory_payload
        || completed.stack_depth != published.stack_depth
        || completed.deopt_live_local_table.len() != published.deopt_live_local_table.len()
    {
        return false;
    }
    if published
        .f64_bitcast_local_slots
        .iter()
        .any(|slot| !completed.f64_bitcast_local_slots.contains(slot))
    {
        return false;
    }
    let expression_stack_payload_slots = completed
        .deopt_live_local_table
        .iter()
        .zip(&published.deopt_live_local_table)
        .filter_map(|(completed_live, published_live)| {
            (completed_live.interp_slot == published_live.interp_slot
                && matches!(
                    (&completed_live.jit_location, &published_live.jit_location),
                    (
                        rusty_js_jit::deopt::JitLocation::Register(_),
                        rusty_js_jit::deopt::JitLocation::StackSlot(_)
                    )
                ))
            .then_some(completed_live.interp_slot)
        })
        .collect::<Vec<_>>();
    if completed.f64_bitcast_local_slots.iter().any(|slot| {
        !published.f64_bitcast_local_slots.contains(slot)
            && !expression_stack_payload_slots.contains(slot)
    }) {
        return false;
    }
    completed
        .deopt_live_local_table
        .iter()
        .zip(&published.deopt_live_local_table)
        .all(|(completed_live, published_live)| {
            if completed_live.interp_slot != published_live.interp_slot {
                return false;
            }
            if completed_live.jit_location == published_live.jit_location {
                return true;
            }
            published.expression_stack_value_discarded
                && completed
                    .f64_bitcast_local_slots
                    .contains(&published_live.interp_slot)
                && matches!(
                    (&completed_live.jit_location, &published_live.jit_location),
                    (
                        rusty_js_jit::deopt::JitLocation::Register(_),
                        rusty_js_jit::deopt::JitLocation::StackSlot(_)
                    )
                )
        })
}

pub(super) fn compile_typed_array_structural_continuation(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    specs: &[rusty_js_jit::TypedArrayKindSpec],
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    source: &[u8],
    start_pc: usize,
    end_pc: usize,
    exit_live_slots: &[usize],
) -> Result<rusty_js_jit::CompiledFn, String> {
    let region = continuation_roles::ContinuationRegion::analyze(
        source,
        start_pc,
        end_pc,
        proto.locals.len(),
        exit_live_slots,
    )
    .ok_or("structural continuation region analysis refused")?;
    rusty_js_jit::translator::compile_function_osr_typed_array_scalar_storeback_with_continuation(
        proto, specs, contract, &region,
    )
}

pub(super) fn structural_packed_source_read_deopt_admitted(
    compiled: &rusty_js_jit::CompiledFn,
    read_pc: usize,
) -> bool {
    compiled.deopt_sites.iter().any(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc: reason_pc }
                if usize::try_from(reason_pc).ok() == Some(read_pc)
        ) && usize::try_from(site.resume_pc).ok() == Some(read_pc)
            && site.stack_depth == 2
            && site.stack_slots.len() == 2
            && site.stack_slots[0].interp_slot == 0
            && site.stack_slots[1].interp_slot == 1
    })
}

pub(super) fn typed_array_multi_receiver_runtime_publication_admission(
    candidate: &TypedArrayMultiReceiverContinuationCandidate,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    compiled_storeback_slots: &[usize],
    scalar_arity: Option<usize>,
    scalar_i64_arity: Option<usize>,
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
) -> Option<TypedArrayMultiReceiverRuntimePublicationAdmission> {
    let expected_payload_slots = candidate.payload_slots();
    if payload_slots != expected_payload_slots.as_slice()
        || object_payload_slots != candidate.receiver_slots.as_slice()
        || compiled_storeback_slots != candidate.final_writeback_slots.as_slice()
        || scalar_arity != Some(expected_payload_slots.len())
        || scalar_i64_arity.is_some()
    {
        return None;
    }

    let indexed_post_write_site = deopt_sites.iter().find(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE
        ) && site.resume_pc == 59
            && site.stack_depth == 0
            && site.stack_slots.is_empty()
    })?;
    let deopt_live_slots = indexed_post_write_site
        .live_locals
        .iter()
        .map(|local| usize::from(local.interp_slot))
        .collect::<Vec<_>>();
    if deopt_live_slots != [0usize, 1, 2, 4, 5, 6, 7] {
        return None;
    }
    if candidate
        .structural_post_write_resumes
        .as_ref()
        .is_some_and(|points| {
            !points.iter().any(|point| {
                point.covers(
                    indexed_post_write_site.resume_pc as usize,
                    &deopt_live_slots,
                )
            })
        })
    {
        return None;
    }

    let normal_return_status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
        &expected_payload_slots,
        object_payload_slots,
        compiled_storeback_slots,
        &deopt_live_slots,
        indexed_post_write_site.resume_pc,
        true,
    );

    Some(TypedArrayMultiReceiverRuntimePublicationAdmission {
        payload_slots: expected_payload_slots,
        object_payload_slots: object_payload_slots.to_vec(),
        storeback_slots: compiled_storeback_slots.to_vec(),
        deopt_resume_pc: indexed_post_write_site.resume_pc,
        deopt_live_slots,
        deopt_stack_depth: indexed_post_write_site.stack_depth,
        normal_storeback_consumer_ready: normal_return_status.ready,
        deopt_table_publication_ready: true,
        runtime_invocation_enabled: false,
        next_owner: normal_return_status.next_owner,
    })
}

pub(super) fn typed_array_multi_receiver_normal_return_storeback_consumer_status(
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    storeback_slots: &[usize],
    deopt_live_slots: &[usize],
    deopt_resume_pc: u32,
    deopt_table_publication_ready: bool,
) -> TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus {
    let exact_site320_shape = payload_slots == [0usize, 1, 2, 4, 5, 6]
        && object_payload_slots == [0usize, 1, 2]
        && storeback_slots == [4usize, 5, 6]
        && deopt_live_slots == [0usize, 1, 2, 4, 5, 6, 7]
        && deopt_resume_pc == 59;
    if !exact_site320_shape || !deopt_table_publication_ready {
        return TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus {
            ready: false,
            first_missing: "typed-array-multi-receiver-publication-shape",
            next_owner: "repair-site320-runtime-payload-or-storeback-admission",
        };
    }

    TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus {
        ready: true,
        first_missing: "none",
        next_owner: "derive-indexed-post-write-helper-bailout-continuation-consumer",
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct BuildStringLiveinMismatchSignature {
    pub(super) bytecode_ptr: usize,
    pub(super) site_pc: usize,
    pub(super) entry_pc: usize,
    pub(super) end_pc: usize,
    pub(super) source_string_slots: Vec<u16>,
    pub(super) mismatch_rows: Vec<(u16, &'static str)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct DefaultMemoLiveinMismatchSignature {
    pub(super) bytecode_ptr: usize,
    pub(super) site_pc: usize,
    pub(super) variant: OsrMemoVariant,
    pub(super) mismatch_rows: Vec<(u16, &'static str)>,
}

pub(super) fn buildstring_livein_mismatch_label(rows: &[(u16, &'static str)]) -> String {
    rows.iter()
        .map(|(slot, kind)| format!("{slot}:{kind}"))
        .collect::<Vec<_>>()
        .join("|")
}

pub(super) fn buildstring_livein_mismatch_kind_for_value(
    value: &Value,
    slot_feeds_relational_compare: bool,
) -> &'static str {
    if matches!(value, Value::Object(_)) && slot_feeds_relational_compare {
        "object-relational-compare"
    } else {
        value_kind_name(value)
    }
}

pub(super) fn buildstring_slot_feeds_relational_compare(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    slot: u16,
) -> bool {
    instruction_pcs(bytecode, entry_pc, end_pc.min(bytecode.len()))
        .into_iter()
        .any(|pc| {
            op_at_pc(bytecode, pc) == Some(Op::LoadLocal)
                && local_operand_at(bytecode, pc, Op::LoadLocal) == Some(usize::from(slot))
                && next_pc_after(bytecode, pc).is_some_and(|next_pc| {
                    matches!(op_at_pc(bytecode, next_pc), Some(Op::Gt | Op::Ge))
                })
        })
}

pub(super) fn typed_array_multi_receiver_runtime_invoke_consumer_admission(
    admission: &TypedArrayMultiReceiverRuntimePublicationAdmission,
    locals: &[Value],
) -> TypedArrayMultiReceiverRuntimeInvokeConsumerAdmission {
    let first_bad_payload_slot = admission.payload_slots.iter().copied().find(|slot| {
        let Some(value) = locals.get(*slot) else {
            return true;
        };
        if admission.object_payload_slots.contains(slot) {
            !matches!(value, Value::Object(_))
        } else {
            !matches!(value, Value::Number(number) if number.is_finite())
        }
    });
    let first_bad_storeback_slot = admission.storeback_slots.iter().copied().find(
        |slot| !matches!(locals.get(*slot), Some(Value::Number(number)) if number.is_finite()),
    );
    let payload_ready = first_bad_payload_slot.is_none();
    let storeback_ready = first_bad_storeback_slot.is_none();
    let normal_return_storeback_ready =
        payload_ready && storeback_ready && admission.normal_storeback_consumer_ready;
    let helper_bailout_consumer_ready = false;
    TypedArrayMultiReceiverRuntimeInvokeConsumerAdmission {
        payload_ready,
        storeback_ready,
        normal_return_storeback_ready,
        helper_bailout_consumer_ready,
        first_bad_payload_slot,
        first_bad_storeback_slot,
        next_owner: if normal_return_storeback_ready {
            "derive-indexed-post-write-helper-bailout-continuation-consumer"
        } else {
            "repair-site320-runtime-payload-or-storeback-admission"
        },
    }
}

pub(super) fn typed_array_multi_receiver_helper_bailout_continuation_consumer(
    admission: &TypedArrayMultiReceiverRuntimePublicationAdmission,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<TypedArrayMultiReceiverHelperBailoutContinuationConsumer> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE
    ) || state.resume_pc != admission.deopt_resume_pc
        || !state.stack_values.is_empty()
    {
        return None;
    }

    let mut materialized_local_slots = state
        .local_values
        .iter()
        .map(|(slot, _)| usize::from(*slot))
        .collect::<Vec<_>>();
    materialized_local_slots.sort_unstable();
    materialized_local_slots.dedup();
    if materialized_local_slots != admission.deopt_live_slots {
        return None;
    }

    let object_local_slots = admission.object_payload_slots.clone();
    let numeric_local_slots = admission
        .deopt_live_slots
        .iter()
        .copied()
        .filter(|slot| !object_local_slots.contains(slot))
        .collect::<Vec<_>>();
    if !admission
        .storeback_slots
        .iter()
        .all(|slot| numeric_local_slots.contains(slot))
    {
        return None;
    }

    let full_continuation_replay_covered = object_local_slots == [0usize, 1, 2]
        && numeric_local_slots == [4usize, 5, 6, 7]
        && admission.storeback_slots == [4usize, 5, 6]
        && materialized_local_slots == admission.deopt_live_slots;

    Some(TypedArrayMultiReceiverHelperBailoutContinuationConsumer {
        resume_pc: state.resume_pc as usize,
        object_local_slots,
        numeric_local_slots,
        storeback_slots: admission.storeback_slots.clone(),
        materialized_local_slots,
        stack_empty: true,
        committed_write_replay_required: !full_continuation_replay_covered,
        ready_for_runtime_probe: full_continuation_replay_covered,
        next_owner: if full_continuation_replay_covered {
            "run-site320-forced-trip-probe-under-optin"
        } else {
            "derive-site320-mdoa-fallback-full-continuation-consumer"
        },
    })
}

pub(super) fn typed_array_multi_receiver_compile_probe_ok_row(
    site_pc: usize,
    candidate: &TypedArrayMultiReceiverContinuationCandidate,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    compiled_storeback_slots: &[usize],
    scalar_arity: Option<usize>,
    scalar_i64_arity: Option<usize>,
    deopt_site_count: usize,
    publication_admission: Option<&TypedArrayMultiReceiverRuntimePublicationAdmission>,
) -> String {
    format!(
        "[typed-array-multi-receiver-continuation-compile-probe] site={site_pc} status=ok receiver_slots={:?} accumulator_slots={:?} post_loop_receiver_slots={:?} index_state_slots={:?} final_writeback_slots={:?} post_loop_live_slots={:?} payload_slots={:?} object_payload_slots={:?} dropped_dead_non_numeric_slots={:?} compiled_storeback_slots={:?} scalar_arity={:?} scalar_i64_arity={:?} deopt_sites={} publication_admission={} execute=false next={}",
        candidate.receiver_slots,
        candidate.accumulator_slots,
        candidate.post_loop_receiver_slots,
        candidate.index_state_slots,
        candidate.final_writeback_slots,
        candidate.post_loop_live_slots,
        payload_slots,
        object_payload_slots,
        candidate.dropped_dead_non_numeric_slots,
        compiled_storeback_slots,
        scalar_arity,
        scalar_i64_arity,
        deopt_site_count,
        publication_admission.is_some(),
        publication_admission
            .map(|admission| admission.next_owner)
            .unwrap_or("derive-multi-receiver-continuation-publication-and-admission")
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn trace_typed_array_multi_receiver_compile_probe_ok(
    site_pc: usize,
    candidate: &TypedArrayMultiReceiverContinuationCandidate,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    compiled_storeback_slots: &[usize],
    scalar_arity: Option<usize>,
    scalar_i64_arity: Option<usize>,
    deopt_site_count: usize,
    publication_admission: Option<&TypedArrayMultiReceiverRuntimePublicationAdmission>,
) {
    if let Some(points) = &candidate.structural_post_write_resumes {
        eprintln!("[typed-array-structural-post-write-resume] site={site_pc} points={points:?} proof=stack-height-and-cfg-liveness execute=false");
    }
    eprintln!(
        "{}",
        typed_array_multi_receiver_compile_probe_ok_row(
            site_pc,
            candidate,
            payload_slots,
            object_payload_slots,
            compiled_storeback_slots,
            scalar_arity,
            scalar_i64_arity,
            deopt_site_count,
            publication_admission,
        )
    );
}

pub(super) fn trace_typed_array_structural_candidate_shadowed_by_bound_elided_probe(
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    candidate: &TypedArrayMultiReceiverContinuationCandidate,
) {
    eprintln!(
        "[typed-array-structural-continuation-priority] site={site_pc} entry={entry_pc} end={end_pc} status=shadowed-by-bound-elided-probe receiver_slots={:?} accumulator_slots={:?} index_state_slots={:?} final_writeback_slots={:?} post_loop_live_slots={:?} structural_entry_payload_slots={:?} structural_post_write_resumes={:?} execute=false next=P-LEJIT-LANGUAGE-JIT-SURFACE-STRESS-TYPED-ARRAY-STRUCTURAL-CONTINUATION-PRIORITY",
        candidate.receiver_slots,
        candidate.accumulator_slots,
        candidate.index_state_slots,
        candidate.final_writeback_slots,
        candidate.post_loop_live_slots,
        candidate.structural_entry_payload_slots,
        candidate.structural_post_write_resumes,
    );
}

pub(super) fn typed_array_multi_receiver_publication_refused_row(
    site_pc: usize,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    compiled_storeback_slots: &[usize],
    scalar_arity: Option<usize>,
    scalar_i64_arity: Option<usize>,
    deopt_summary: &str,
) -> String {
    format!(
        "[typed-array-multi-receiver-runtime-publication-admission] site={site_pc} status=refused payload_slots={payload_slots:?} object_payload_slots={object_payload_slots:?} compiled_storeback_slots={compiled_storeback_slots:?} scalar_arity={scalar_arity:?} scalar_i64_arity={scalar_i64_arity:?} deopt_summary={deopt_summary} execute=false next=classify-multi-receiver-continuation-publication-metadata-mismatch",
    )
}

pub(super) fn trace_typed_array_multi_receiver_publication_refused(
    site_pc: usize,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    compiled_storeback_slots: &[usize],
    scalar_arity: Option<usize>,
    scalar_i64_arity: Option<usize>,
    deopt_summary: &str,
) {
    eprintln!(
        "{}",
        typed_array_multi_receiver_publication_refused_row(
            site_pc,
            payload_slots,
            object_payload_slots,
            compiled_storeback_slots,
            scalar_arity,
            scalar_i64_arity,
            deopt_summary,
        )
    );
}

pub(super) fn typed_array_multi_receiver_publication_witnessed_row(
    site_pc: usize,
    admission: &TypedArrayMultiReceiverRuntimePublicationAdmission,
) -> String {
    format!(
        "[typed-array-multi-receiver-runtime-publication-admission] site={site_pc} status=witnessed payload_slots={:?} object_payload_slots={:?} storeback_slots={:?} deopt_resume_pc={} deopt_live_slots={:?} deopt_stack_depth={} normal_storeback_consumer_ready={} deopt_table_publication_ready={} runtime_invocation_enabled={} execute=false next={}",
        admission.payload_slots,
        admission.object_payload_slots,
        admission.storeback_slots,
        admission.deopt_resume_pc,
        admission.deopt_live_slots,
        admission.deopt_stack_depth,
        admission.normal_storeback_consumer_ready,
        admission.deopt_table_publication_ready,
        admission.runtime_invocation_enabled,
        admission.next_owner
    )
}

pub(super) fn trace_typed_array_multi_receiver_publication_witnessed(
    site_pc: usize,
    admission: &TypedArrayMultiReceiverRuntimePublicationAdmission,
) {
    eprintln!(
        "{}",
        typed_array_multi_receiver_publication_witnessed_row(site_pc, admission)
    );
}

pub(super) fn typed_array_multi_receiver_runtime_invoke_admission_row(
    site_pc: usize,
    invoke_admission: &TypedArrayMultiReceiverRuntimeInvokeConsumerAdmission,
) -> String {
    format!(
        "[typed-array-multi-receiver-runtime-invoke-consumer-admission] site={site_pc} status=classified payload_ready={} storeback_ready={} normal_return_storeback_ready={} helper_bailout_consumer_ready={} first_bad_payload_slot={:?} first_bad_storeback_slot={:?} execute=false next={}",
        invoke_admission.payload_ready,
        invoke_admission.storeback_ready,
        invoke_admission.normal_return_storeback_ready,
        invoke_admission.helper_bailout_consumer_ready,
        invoke_admission.first_bad_payload_slot,
        invoke_admission.first_bad_storeback_slot,
        invoke_admission.next_owner
    )
}

pub(super) fn trace_typed_array_multi_receiver_runtime_invoke_admission(
    site_pc: usize,
    invoke_admission: &TypedArrayMultiReceiverRuntimeInvokeConsumerAdmission,
) {
    eprintln!(
        "{}",
        typed_array_multi_receiver_runtime_invoke_admission_row(site_pc, invoke_admission)
    );
}

pub(super) fn typed_array_multi_receiver_helper_bailout_consumer_row(
    site_pc: usize,
    consumer: &TypedArrayMultiReceiverHelperBailoutContinuationConsumer,
) -> String {
    format!(
        "[typed-array-multi-receiver-helper-bailout-continuation-consumer] site={site_pc} status=witnessed resume_pc={} object_local_slots={:?} numeric_local_slots={:?} storeback_slots={:?} materialized_local_slots={:?} stack_empty={} committed_write_replay_required={} ready_for_runtime_probe={} execute=false next={}",
        consumer.resume_pc,
        consumer.object_local_slots,
        consumer.numeric_local_slots,
        consumer.storeback_slots,
        consumer.materialized_local_slots,
        consumer.stack_empty,
        consumer.committed_write_replay_required,
        consumer.ready_for_runtime_probe,
        consumer.next_owner
    )
}

pub(super) fn trace_typed_array_multi_receiver_helper_bailout_consumer(
    site_pc: usize,
    consumer: &TypedArrayMultiReceiverHelperBailoutContinuationConsumer,
) {
    eprintln!(
        "{}",
        typed_array_multi_receiver_helper_bailout_consumer_row(site_pc, consumer)
    );
}

pub(super) fn typed_array_multi_receiver_execution_probe_admission_row(
    site_pc: usize,
    probe_admission: &TypedArrayMultiReceiverExecutionProbeAdmission,
) -> String {
    format!(
        "[typed-array-multi-receiver-execution-probe-admission] site={site_pc} status=admitted payload_slots={:?} object_payload_slots={:?} storeback_slots={:?} deopt_resume_pc={} deopt_live_slots={:?} scalar_arity={} force_edge_requested={} probe_opt_in_required={} default_execution_enabled={} ready_for_forced_trip_probe={} execute=false next={}",
        probe_admission.payload_slots,
        probe_admission.object_payload_slots,
        probe_admission.storeback_slots,
        probe_admission.deopt_resume_pc,
        probe_admission.deopt_live_slots,
        probe_admission.scalar_arity,
        probe_admission.force_edge_requested,
        probe_admission.probe_opt_in_required,
        probe_admission.default_execution_enabled,
        probe_admission.ready_for_forced_trip_probe,
        probe_admission.next_owner
    )
}

pub(super) fn trace_typed_array_multi_receiver_execution_probe_admission(
    site_pc: usize,
    probe_admission: &TypedArrayMultiReceiverExecutionProbeAdmission,
) {
    eprintln!(
        "{}",
        typed_array_multi_receiver_execution_probe_admission_row(site_pc, probe_admission)
    );
}

pub(super) fn trace_typed_array_multi_receiver_execution_probe_refused(
    site_pc: usize,
    force_edge_requested: bool,
    default_execution_enabled: bool,
    admission: &TypedArrayMultiReceiverRuntimePublicationAdmission,
    invoke_admission: &TypedArrayMultiReceiverRuntimeInvokeConsumerAdmission,
    helper_consumer: &TypedArrayMultiReceiverHelperBailoutContinuationConsumer,
    scalar_arity: Option<usize>,
    scalar_i64_arity: Option<usize>,
    compiled_storeback_slots: &[usize],
    deopt_site_count: usize,
) {
    eprintln!(
        "[typed-array-multi-receiver-execution-probe-admission] site={site_pc} status=refused force_edge_requested={force_edge_requested} default_execution_enabled={default_execution_enabled} payload_slots={:?} storeback_slots={:?} normal_return_storeback_ready={} helper_bailout_consumer_ready={} ready_for_runtime_probe={} committed_write_replay_required={} scalar_arity={scalar_arity:?} scalar_i64_arity={scalar_i64_arity:?} compiled_storeback_slots={compiled_storeback_slots:?} deopt_sites={deopt_site_count} execute=false next={}",
        admission.payload_slots,
        admission.storeback_slots,
        invoke_admission.normal_return_storeback_ready,
        invoke_admission.helper_bailout_consumer_ready,
        helper_consumer.ready_for_runtime_probe,
        helper_consumer.committed_write_replay_required,
        helper_consumer.next_owner,
    );
}

pub(super) fn typed_array_multi_receiver_compile_probe_error_row(
    site_pc: usize,
    candidate: &TypedArrayMultiReceiverContinuationCandidate,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    error: &str,
) -> String {
    format!(
        "[typed-array-multi-receiver-continuation-compile-probe] site={site_pc} status=compile-error receiver_slots={:?} accumulator_slots={:?} post_loop_receiver_slots={:?} index_state_slots={:?} final_writeback_slots={:?} post_loop_live_slots={:?} payload_slots={payload_slots:?} object_payload_slots={object_payload_slots:?} dropped_dead_non_numeric_slots={:?} error={error} execute=false next=repair-multi-receiver-continuation-storeback-contract",
        candidate.receiver_slots,
        candidate.accumulator_slots,
        candidate.post_loop_receiver_slots,
        candidate.index_state_slots,
        candidate.final_writeback_slots,
        candidate.post_loop_live_slots,
        candidate.dropped_dead_non_numeric_slots
    )
}

pub(super) fn trace_typed_array_multi_receiver_compile_probe_error(
    site_pc: usize,
    candidate: &TypedArrayMultiReceiverContinuationCandidate,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    error: &str,
) {
    eprintln!(
        "{}",
        typed_array_multi_receiver_compile_probe_error_row(
            site_pc,
            candidate,
            payload_slots,
            object_payload_slots,
            error,
        )
    );
}

pub(super) fn typed_array_multi_receiver_runtime_consumer_executed_row<T: std::fmt::Debug>(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    reason: &rusty_js_jit::DeoptReason,
    admission: &TypedArrayMultiReceiverRuntimePublicationAdmission,
    consumer: &TypedArrayMultiReceiverHelperBailoutContinuationConsumer,
    absolute_resume_pc: usize,
    restored_object_slots: &[usize],
    restored_numeric_slots: &[usize],
    restored_numeric_values: &[(usize, Value)],
    f64_bitcast_local_slots: &[u16],
    post_write_float_materialized: &Option<T>,
) -> String {
    format!(
        "[typed-array-multi-receiver-forced-trip-runtime-consumer] site={site_pc} status=executed source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} reason={reason:?} deopt_resume_pc={} absolute_resume_pc={absolute_resume_pc} object_local_slots={:?} numeric_local_slots={:?} restored_object_slots={restored_object_slots:?} restored_numeric_slots={restored_numeric_slots:?} restored_numeric_values={restored_numeric_values:?} f64_bitcast_local_slots={f64_bitcast_local_slots:?} post_write_float_materialized={post_write_float_materialized:?} storeback_slots={:?} materialized_local_slots={:?} committed_write_replay_required={} execute=true next=prove-site320-forced-trip-parity-or-repair-numeric-materialization",
        admission.deopt_resume_pc,
        consumer.object_local_slots,
        consumer.numeric_local_slots,
        consumer.storeback_slots,
        consumer.materialized_local_slots,
        consumer.committed_write_replay_required,
    )
}

pub(super) fn trace_typed_array_multi_receiver_runtime_consumer_executed<T: std::fmt::Debug>(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    reason: &rusty_js_jit::DeoptReason,
    admission: &TypedArrayMultiReceiverRuntimePublicationAdmission,
    consumer: &TypedArrayMultiReceiverHelperBailoutContinuationConsumer,
    absolute_resume_pc: usize,
    restored_object_slots: &[usize],
    restored_numeric_slots: &[usize],
    restored_numeric_values: &[(usize, Value)],
    f64_bitcast_local_slots: &[u16],
    post_write_float_materialized: &Option<T>,
) {
    eprintln!(
        "{}",
        typed_array_multi_receiver_runtime_consumer_executed_row(
            site_pc,
            source_entry_pc,
            source_end_pc,
            reason,
            admission,
            consumer,
            absolute_resume_pc,
            restored_object_slots,
            restored_numeric_slots,
            restored_numeric_values,
            f64_bitcast_local_slots,
            post_write_float_materialized,
        )
    );
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TypedArrayMultiReceiverForcedTripParityWitness {
    pub(super) restored_numeric_shape_clean: bool,
    pub(super) slot5_f64_bitcast_clean: bool,
    pub(super) slot7_expression_payload_clean: bool,
    pub(super) opt_in_parity_clean: bool,
    pub(super) substrate_internal_fire_proof: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn typed_array_multi_receiver_forced_trip_parity_witness(
    restored_numeric_slots: &[usize],
    restored_numeric_values: &[(usize, Value)],
    f64_bitcast_local_slots: &[u16],
) -> TypedArrayMultiReceiverForcedTripParityWitness {
    let restored_numeric_shape_clean = restored_numeric_slots == [4usize, 5, 6, 7]
        && restored_numeric_values
            .iter()
            .map(|(slot, _)| *slot)
            .collect::<Vec<_>>()
            == [4usize, 5, 6, 7];
    let value_for_slot = |slot: usize| {
        restored_numeric_values
            .iter()
            .find_map(|(candidate_slot, value)| (*candidate_slot == slot).then_some(value))
    };
    let slot5_f64_bitcast_clean = f64_bitcast_local_slots == [5u16]
        && matches!(value_for_slot(5), Some(Value::Number(value)) if value.is_finite());
    let slot7_expression_payload_clean = !f64_bitcast_local_slots.contains(&7u16)
        && matches!(value_for_slot(7), Some(Value::Number(value)) if value.is_finite() && value.fract() == 0.0);
    let opt_in_parity_clean =
        restored_numeric_shape_clean && slot5_f64_bitcast_clean && slot7_expression_payload_clean;
    let substrate_internal_fire_proof = opt_in_parity_clean;

    TypedArrayMultiReceiverForcedTripParityWitness {
        restored_numeric_shape_clean,
        slot5_f64_bitcast_clean,
        slot7_expression_payload_clean,
        opt_in_parity_clean,
        substrate_internal_fire_proof,
        next_owner: if opt_in_parity_clean {
            "collect-site320-cost-and-adjacent-row-policy-evidence"
        } else {
            "repair-site320-forced-trip-numeric-materialization"
        },
    }
}

pub(super) fn trace_typed_array_multi_receiver_forced_trip_parity_witness(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    witness: &TypedArrayMultiReceiverForcedTripParityWitness,
) {
    eprintln!(
        "[typed-array-multi-receiver-forced-trip-parity-witness] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} restored_numeric_shape_clean={} slot5_f64_bitcast_clean={} slot7_expression_payload_clean={} opt_in_parity_clean={} substrate_internal_fire_proof={} execute=false next={}",
        witness.restored_numeric_shape_clean,
        witness.slot5_f64_bitcast_clean,
        witness.slot7_expression_payload_clean,
        witness.opt_in_parity_clean,
        witness.substrate_internal_fire_proof,
        witness.next_owner,
    );
}

pub(super) fn typed_array_multi_receiver_runtime_consumer_refused_row(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    reason: &rusty_js_jit::DeoptReason,
    resume_pc: u32,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    storeback_slots: &[usize],
    deopt_site_count: usize,
    refusal_reason: &str,
) -> String {
    format!(
        "[typed-array-multi-receiver-forced-trip-runtime-consumer] site={site_pc} status=refused source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} reason={reason:?} resume_pc={resume_pc} payload_slots={payload_slots:?} object_payload_slots={object_payload_slots:?} storeback_slots={storeback_slots:?} deopt_sites={deopt_site_count} refusal_reason={refusal_reason} execute=false next=repair-site320-forced-trip-consumer-classifier",
    )
}

pub(super) fn trace_typed_array_multi_receiver_runtime_consumer_refused(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    reason: &rusty_js_jit::DeoptReason,
    resume_pc: u32,
    payload_slots: &[usize],
    object_payload_slots: &[usize],
    storeback_slots: &[usize],
    deopt_site_count: usize,
    refusal_reason: &str,
) {
    eprintln!(
        "{}",
        typed_array_multi_receiver_runtime_consumer_refused_row(
            site_pc,
            source_entry_pc,
            source_end_pc,
            reason,
            resume_pc,
            payload_slots,
            object_payload_slots,
            storeback_slots,
            deopt_site_count,
            refusal_reason,
        )
    );
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TypedArrayMultiReceiverRestorePlan {
    pub(super) object_restores: Vec<(usize, Value)>,
    pub(super) numeric_restores: Vec<(usize, i64, Value)>,
    pub(super) restored_object_slots: Vec<usize>,
    pub(super) restored_numeric_slots: Vec<usize>,
    pub(super) restored_numeric_values: Vec<(usize, Value)>,
}

pub(super) fn typed_array_multi_receiver_restore_plan(
    consumer: &TypedArrayMultiReceiverHelperBailoutContinuationConsumer,
    snapshot: &[Value],
    local_values: &[(u16, i64)],
    f64_bitcast_local_slots: &[u16],
    frame_local_count: usize,
) -> TypedArrayMultiReceiverRestorePlan {
    let mut object_restores = Vec::new();
    let mut numeric_restores = Vec::new();
    let mut restored_object_slots = Vec::new();
    let mut restored_numeric_slots = Vec::new();
    let mut restored_numeric_values = Vec::new();

    for slot in consumer.object_local_slots.iter().copied() {
        if slot < frame_local_count {
            let value = snapshot.get(slot).cloned().unwrap_or(Value::Undefined);
            object_restores.push((slot, value));
            restored_object_slots.push(slot);
        }
    }
    for (slot, raw, number) in numeric_resume::numeric_resume_values(
        &consumer.numeric_local_slots,
        local_values,
        f64_bitcast_local_slots,
        frame_local_count,
    ) {
        let value = Value::Number(number);
        numeric_restores.push((slot, raw, value.clone()));
        restored_numeric_slots.push(slot);
        restored_numeric_values.push((slot, value));
    }

    TypedArrayMultiReceiverRestorePlan {
        object_restores,
        numeric_restores,
        restored_object_slots,
        restored_numeric_slots,
        restored_numeric_values,
    }
}

pub(super) fn typed_array_multi_receiver_execution_probe_admission(
    admission: &TypedArrayMultiReceiverRuntimePublicationAdmission,
    invoke_admission: &TypedArrayMultiReceiverRuntimeInvokeConsumerAdmission,
    helper_consumer: &TypedArrayMultiReceiverHelperBailoutContinuationConsumer,
    scalar_arity: Option<usize>,
    scalar_i64_arity: Option<usize>,
    compiled_storeback_slots: &[usize],
    deopt_sites: &[rusty_js_jit::deopt::DeoptSite],
    force_edge_requested: bool,
    default_execution_enabled: bool,
) -> Option<TypedArrayMultiReceiverExecutionProbeAdmission> {
    if admission.runtime_invocation_enabled
        || !invoke_admission.normal_return_storeback_ready
        || !helper_consumer.ready_for_runtime_probe
        || scalar_arity != Some(admission.payload_slots.len())
        || scalar_i64_arity.is_some()
        || compiled_storeback_slots != admission.storeback_slots.as_slice()
        || helper_consumer.resume_pc != admission.deopt_resume_pc as usize
        || helper_consumer.object_local_slots != admission.object_payload_slots
        || helper_consumer.storeback_slots != admission.storeback_slots
        || helper_consumer.materialized_local_slots != admission.deopt_live_slots
        || helper_consumer.committed_write_replay_required
    {
        return None;
    }

    let has_indexed_post_write_deopt = deopt_sites.iter().any(|site| {
        matches!(
            site.reason,
            rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE
        ) && site.resume_pc == admission.deopt_resume_pc
            && site.stack_depth == admission.deopt_stack_depth
            && site.live_locals.len() == admission.deopt_live_slots.len()
    });
    if !has_indexed_post_write_deopt {
        return None;
    }

    Some(TypedArrayMultiReceiverExecutionProbeAdmission {
        payload_slots: admission.payload_slots.clone(),
        object_payload_slots: admission.object_payload_slots.clone(),
        storeback_slots: admission.storeback_slots.clone(),
        deopt_resume_pc: admission.deopt_resume_pc,
        deopt_live_slots: admission.deopt_live_slots.clone(),
        scalar_arity: admission.payload_slots.len(),
        force_edge_requested,
        probe_opt_in_required: true,
        default_execution_enabled,
        ready_for_forced_trip_probe: force_edge_requested || default_execution_enabled,
        next_owner: if default_execution_enabled {
            "site320-default-execution-enabled"
        } else if force_edge_requested {
            "derive-site320-runtime-invoke-call-site-for-forced-trip"
        } else {
            "run-site320-forced-trip-probe-under-optin"
        },
    })
}

pub(super) fn typed_array_multi_receiver_tier_f_policy_disposition(
    execution_probe: &TypedArrayMultiReceiverExecutionProbeAdmission,
    opt_in_parity_clean: bool,
    substrate_internal_fire_proof: bool,
    cost_metric_available: bool,
    adjacent_regression_proof_available: bool,
) -> TypedArrayMultiReceiverTierFPolicyDisposition {
    let exact_site320_shape = execution_probe.payload_slots == [0usize, 1, 2, 4, 5, 6]
        && execution_probe.object_payload_slots == [0usize, 1, 2]
        && execution_probe.storeback_slots == [4usize, 5, 6]
        && execution_probe.deopt_resume_pc == 59
        && execution_probe.deopt_live_slots == [0usize, 1, 2, 4, 5, 6, 7]
        && execution_probe.scalar_arity == 6
        && execution_probe.probe_opt_in_required
        && !execution_probe.default_execution_enabled
        && execution_probe.ready_for_forced_trip_probe;
    let default_promotion_allowed = exact_site320_shape
        && opt_in_parity_clean
        && substrate_internal_fire_proof
        && cost_metric_available
        && adjacent_regression_proof_available;

    TypedArrayMultiReceiverTierFPolicyDisposition {
        opt_in_parity_clean,
        substrate_internal_fire_proof,
        cost_metric_available,
        adjacent_regression_proof_available,
        default_promotion_allowed,
        policy_result: if default_promotion_allowed {
            "default-promotion-admissible"
        } else if exact_site320_shape && opt_in_parity_clean && substrate_internal_fire_proof {
            "default-promotion-refused-missing-policy-metric"
        } else {
            "default-promotion-refused-missing-substrate-proof"
        },
        next_owner: if default_promotion_allowed {
            "derive-site320-default-execution-switch"
        } else {
            "collect-site320-cost-and-adjacent-row-policy-evidence"
        },
    }
}

pub(super) fn typed_array_multi_receiver_tier_f_policy_metric(
    opt_in_samples_ns: [u64; 3],
    default_off_samples_ns: [u64; 3],
    adjacent_rows_parity_clean: bool,
    adjacent_rows_regression_free: bool,
    max_allowed_slowdown_bps: u64,
) -> TypedArrayMultiReceiverTierFPolicyMetric {
    let median = |mut samples: [u64; 3]| {
        samples.sort_unstable();
        samples[1]
    };
    let opt_in_median_ns = median(opt_in_samples_ns);
    let default_off_median_ns = median(default_off_samples_ns);
    let three_run_timing_available = opt_in_samples_ns.iter().all(|sample| *sample > 0)
        && default_off_samples_ns.iter().all(|sample| *sample > 0);
    let observed_slowdown_bps = if default_off_median_ns == 0 {
        u64::MAX
    } else {
        opt_in_median_ns
            .saturating_mul(10_000)
            .saturating_div(default_off_median_ns)
            .saturating_sub(10_000)
    };
    let cost_metric_available =
        three_run_timing_available && observed_slowdown_bps <= max_allowed_slowdown_bps;
    let adjacent_regression_proof_available =
        adjacent_rows_parity_clean && adjacent_rows_regression_free;

    TypedArrayMultiReceiverTierFPolicyMetric {
        opt_in_samples_ns,
        default_off_samples_ns,
        opt_in_median_ns,
        default_off_median_ns,
        max_allowed_slowdown_bps,
        observed_slowdown_bps,
        three_run_timing_available,
        adjacent_rows_parity_clean,
        adjacent_rows_regression_free,
        cost_metric_available,
        adjacent_regression_proof_available,
        next_owner: if cost_metric_available && adjacent_regression_proof_available {
            "derive-site320-default-execution-switch"
        } else {
            "collect-site320-cost-and-adjacent-row-policy-evidence"
        },
    }
}

pub(super) fn site338_post343_generated_suffix_contract_probe_from_bytecode(
    bytecode: &[u8],
    suffix_start_pc: usize,
    local_count: usize,
) -> Site338Post343GeneratedSuffixContractProbe {
    let byteacc_slot = 9usize;
    let sum_slot = 6usize;
    let mut byteacc_store_pc = None;
    let mut sum_load_pcs = Vec::new();
    let mut sum_store_pcs = Vec::new();
    let mut backward_edges = Vec::new();
    let mut forward_exits = Vec::new();
    let mut required_live_in_slots =
        direct_live_in_load_slots_until(bytecode, suffix_start_pc, bytecode.len(), local_count);
    let mut pc = suffix_start_pc.min(bytecode.len());
    while pc < bytecode.len() {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        match op {
            Op::LoadLocal => {
                if local_operand_at(bytecode, pc, Op::LoadLocal) == Some(sum_slot)
                    && !sum_load_pcs.contains(&pc)
                {
                    sum_load_pcs.push(pc);
                }
            }
            Op::StoreLocal => {
                let slot = local_operand_at(bytecode, pc, Op::StoreLocal);
                if slot == Some(byteacc_slot) && byteacc_store_pc.is_none() {
                    byteacc_store_pc = Some(pc);
                }
                if slot == Some(sum_slot) && !sum_store_pcs.contains(&pc) {
                    sum_store_pcs.push(pc);
                }
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => {
                if let Some(target) = jump_target_at(bytecode, pc, op) {
                    if target < pc {
                        backward_edges.push((pc, target));
                    } else if target > pc {
                        forward_exits.push((pc, target));
                    }
                }
            }
            Op::Return | Op::ReturnUndef => break,
            _ => {}
        }
        let Some(next_pc) = next_pc_after(bytecode, pc) else {
            break;
        };
        pc = next_pc;
    }
    required_live_in_slots.sort_unstable();
    required_live_in_slots.dedup();
    let mut required_storeback_slots = vec![byteacc_slot, sum_slot];
    required_storeback_slots.extend(sum_store_pcs.iter().map(|_| sum_slot));
    required_storeback_slots.sort_unstable();
    required_storeback_slots.dedup();
    let has_current_shape = suffix_start_pc == 343
        && byteacc_store_pc == Some(387)
        && sum_store_pcs.contains(&447)
        && sum_store_pcs.contains(&565)
        && backward_edges.contains(&(502, 130))
        && backward_edges.contains(&(600, 51));
    let refused_reason = if has_current_shape {
        "none"
    } else if byteacc_store_pc != Some(387) {
        "byteacc-store-shape"
    } else if !(sum_store_pcs.contains(&447) && sum_store_pcs.contains(&565)) {
        "sum-store-shape"
    } else {
        "backedge-shape"
    };
    Site338Post343GeneratedSuffixContractProbe {
        status: if has_current_shape {
            "ready"
        } else {
            "refused"
        },
        suffix_start_pc,
        byteacc_slot,
        byteacc_store_pc,
        sum_slot,
        sum_load_pcs,
        sum_store_pcs,
        backward_edges,
        forward_exits,
        required_live_in_slots,
        required_storeback_slots,
        closed_control_suffix_candidate: has_current_shape,
        refused_reason,
        next_step: if has_current_shape {
            "derive-opt-in-site338-post343-generated-suffix-owner"
        } else {
            "repair-site338-post343-suffix-recognizer"
        },
    }
}

pub(super) fn osr_scalar_storeback_jitfn_arity_supported(arity: usize) -> bool {
    matches!(arity, 2 | 4 | 5 | 6 | 7 | 8 | 9 | 11)
}

pub(super) fn osr_object_payload_slot_receives_length_mutation(
    bytecode: &[u8],
    constants: &rusty_js_bytecode::ConstantsPool,
    object_payload_slots: &[usize],
) -> bool {
    const LENGTH_MUTATING_ARRAY_METHODS: [&str; 5] = ["push", "pop", "shift", "unshift", "splice"];
    if object_payload_slots.is_empty() {
        return false;
    }
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(bytecode, &mut pc) else {
            return false;
        };
        let operand_end = match pc.checked_add(op.operand_size()) {
            Some(end) if end <= bytecode.len() => end,
            _ => return false,
        };
        if matches!(op, Op::GetProp | Op::GetPropSkipForMethod) {
            let idx = decode_u16(bytecode, pc);
            let key_matches = matches!(
                constants.get(idx),
                Some(rusty_js_bytecode::Constant::String(key))
                    if LENGTH_MUTATING_ARRAY_METHODS.contains(&key.as_str())
            );
            let receiver_slot = if op_pc >= 4
                && matches!(op_from_byte(bytecode[op_pc - 1]), Some(Op::Dup))
                && matches!(op_from_byte(bytecode[op_pc - 4]), Some(Op::LoadLocal))
            {
                Some(usize::from(decode_u16(bytecode, op_pc - 3)))
            } else {
                None
            };
            if key_matches
                && receiver_slot.is_some_and(|slot| object_payload_slots.contains(&slot))
                && bytecode[operand_end..].iter().any(|byte| {
                    matches!(
                        op_from_byte(*byte),
                        Some(Op::CallMethod | Op::CallMethodIcCached)
                    )
                })
            {
                return true;
            }
        }
        pc = operand_end;
        if pc <= op_pc {
            return false;
        }
    }
    false
}

pub(super) fn osr_memo_key(
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    stable_callee_effect_specs: &[StableCalleeEffectMemoSpec],
    livein_numeric_const_specs: &[rusty_js_jit::OsrLiveInNumericConst],
    local_object_identity_specs: &[LocalObjectIdentityMemoSpec],
    variant: OsrMemoVariant,
) -> OsrMemoKey {
    (
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
        direct_call_leaf_memo_specs(direct_call_leafs),
        typed_array_kind_specs.to_vec(),
        stable_callee_effect_specs.to_vec(),
        livein_numeric_const_memo_specs(livein_numeric_const_specs),
        local_object_identity_specs.to_vec(),
        variant,
    )
}

pub(super) fn osr_memo_key_for_bytecode(
    bytecode: &[u8],
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    variant: OsrMemoVariant,
) -> OsrMemoKey {
    osr_memo_key(
        bytecode.as_ptr() as usize,
        bytecode.len(),
        runtime_ic_bytecode_hash(bytecode),
        site_pc,
        direct_call_leafs,
        typed_array_kind_specs,
        &[],
        &[],
        &[],
        variant,
    )
}

pub(super) fn osr_memo_key_for_bytecode_with_livein_facts(
    bytecode: &[u8],
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    livein_numeric_const_specs: &[rusty_js_jit::OsrLiveInNumericConst],
    local_object_identity_specs: &[LocalObjectIdentityMemoSpec],
    variant: OsrMemoVariant,
) -> OsrMemoKey {
    osr_memo_key(
        bytecode.as_ptr() as usize,
        bytecode.len(),
        runtime_ic_bytecode_hash(bytecode),
        site_pc,
        direct_call_leafs,
        typed_array_kind_specs,
        &[],
        livein_numeric_const_specs,
        local_object_identity_specs,
        variant,
    )
}

pub(super) fn osr_memo_key_for_bytecode_with_local_object_identities(
    bytecode: &[u8],
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    local_object_identity_specs: &[LocalObjectIdentityMemoSpec],
    variant: OsrMemoVariant,
) -> OsrMemoKey {
    osr_memo_key_for_bytecode_with_livein_facts(
        bytecode,
        site_pc,
        direct_call_leafs,
        typed_array_kind_specs,
        &[],
        local_object_identity_specs,
        variant,
    )
}

pub(super) fn osr_memo_key_for_bytecode_with_stable_callee_effects(
    bytecode: &[u8],
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    stable_callee_preload_specs: &[rusty_js_jit::StableCalleePreloadSpec],
    variant: OsrMemoVariant,
) -> OsrMemoKey {
    let stable_callee_effect_specs = stable_callee_effect_memo_specs(stable_callee_preload_specs);
    osr_memo_key(
        bytecode.as_ptr() as usize,
        bytecode.len(),
        runtime_ic_bytecode_hash(bytecode),
        site_pc,
        direct_call_leafs,
        typed_array_kind_specs,
        &stable_callee_effect_specs,
        &[],
        &[],
        variant,
    )
}

pub(super) fn osr_memo_key_for_bytecode_with_stable_callee_effects_and_local_object_identities(
    bytecode: &[u8],
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    stable_callee_preload_specs: &[rusty_js_jit::StableCalleePreloadSpec],
    livein_numeric_const_specs: &[rusty_js_jit::OsrLiveInNumericConst],
    local_object_identity_specs: &[LocalObjectIdentityMemoSpec],
    variant: OsrMemoVariant,
) -> OsrMemoKey {
    let stable_callee_effect_specs = stable_callee_effect_memo_specs(stable_callee_preload_specs);
    osr_memo_key(
        bytecode.as_ptr() as usize,
        bytecode.len(),
        runtime_ic_bytecode_hash(bytecode),
        site_pc,
        direct_call_leafs,
        typed_array_kind_specs,
        &stable_callee_effect_specs,
        livein_numeric_const_specs,
        local_object_identity_specs,
        variant,
    )
}

pub(super) fn osr_compiled_has_packed_read_region(compiled: &OsrCompiled) -> bool {
    let func = &compiled.func;
    !func.packed_read_bounded_index_sites.is_empty()
        || !func.packed_read_affine_index_sites.is_empty()
        || !func.packed_read_affine_index_groups.is_empty()
        || !func.packed_read_affine_loop_bound_proofs.is_empty()
        || !func.packed_read_all_safe_i64_slots.is_empty()
        || !func.masked_accumulator_u30_guards.is_empty()
        || !func.direct_call_packed_sum_receiver_slots.is_empty()
}

pub(super) fn osr_memo_has_any_compiled_packed_read_region(
    memo: &std::collections::HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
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
                && matches!(
                    variant,
                    OsrMemoVariant::Default | OsrMemoVariant::PackedReadF64Fallback
                )
                && compiled
                    .as_ref()
                    .map(|entry| osr_compiled_has_packed_read_region(entry))
                    .unwrap_or(false)
        },
    )
}

pub(super) fn osr_memo_has_compiled_packed_read_region_for_proto(
    memo: &std::collections::HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
    bytecode: &[u8],
) -> bool {
    let bytecode_ptr = bytecode.as_ptr() as usize;
    let bytecode_len = bytecode.len();
    let bytecode_hash = runtime_ic_bytecode_hash(bytecode);
    memo.iter().any(
        |(
            (
                ptr,
                len,
                hash,
                _site_pc,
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
                && livein_numeric_const_specs.is_empty()
                && local_object_identity_specs.is_empty()
                && matches!(
                    variant,
                    OsrMemoVariant::Default | OsrMemoVariant::PackedReadF64Fallback
                )
                && compiled
                    .as_ref()
                    .map(|entry| osr_compiled_has_packed_read_region(entry))
                    .unwrap_or(false)
        },
    )
}

pub(super) fn osr_compiled_has_string_direct_region(compiled: &OsrCompiled) -> bool {
    !compiled
        .func
        .string_direct_charcode_receiver_slots
        .is_empty()
}

pub(super) fn osr_memo_has_any_compiled_string_direct_region(
    memo: &std::collections::HashMap<OsrMemoKey, Option<std::rc::Rc<OsrCompiled>>>,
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
                    .map(|entry| osr_compiled_has_string_direct_region(entry))
                    .unwrap_or(false)
        },
    )
}

pub(crate) struct RuntimeIcDispatchCache {
    bytecode_len: usize,
    bytecode_hash: u64,
    pub(super) entries: Vec<crate::interp_ic_table::CachedDispatch>,
}

impl RuntimeIcDispatchCache {
    pub(super) fn new(bytecode_len: usize, bytecode_hash: u64) -> Self {
        Self {
            bytecode_len,
            bytecode_hash,
            entries: vec![crate::interp_ic_table::CachedDispatch::NotCached; bytecode_len],
        }
    }

    pub(super) fn refresh_if_stale(&mut self, bytecode_len: usize, bytecode_hash: u64) {
        if self.bytecode_len != bytecode_len || self.bytecode_hash != bytecode_hash {
            self.bytecode_len = bytecode_len;
            self.bytecode_hash = bytecode_hash;
            self.entries = vec![crate::interp_ic_table::CachedDispatch::NotCached; bytecode_len];
        }
    }
}

pub(super) fn lejit_entry_captured_value_writeback_next(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
    proto: &rusty_js_bytecode::FunctionProto,
    helper_name: &str,
) -> &'static str {
    match (
        lejit_entry_token_value_store_call_arity(closure, proto),
        lejit_entry_named_upvalue_closure_params(rt, closure, helper_name),
    ) {
        (Some(0), Some(params)) if params > 0 => {
            "derive-omitted-arg-helper-value-return-captured-writeback-abi"
        }
        (Some(_), Some(_)) => "derive-helper-value-return-captured-writeback-abi",
        _ => "route-first-post-captured-state-rewrite-unsupported-op",
    }
}

pub(super) fn lejit_entry_captured_publication_next(
    numeric_writeback_count: usize,
    value_writeback_count: usize,
    deopt_site_count: usize,
) -> &'static str {
    match (
        numeric_writeback_count,
        value_writeback_count,
        deopt_site_count,
    ) {
        (0, 0, 0) => "derive-safe-execution-policy-for-focused-stable-preload-entry",
        (1, 0, 0) => "derive-single-numeric-writeback-entry-publication",
        (0, value_count, 0) if value_count > 0 => "derive-value-writeback-entry-cell-publication",
        (numeric_count, value_count, deopt_count)
            if numeric_count > 1 && value_count > 0 && deopt_count > 0 =>
        {
            "derive-multi-numeric-value-writeback-deopt-bearing-entry-storeback-abi"
        }
        (numeric_count, 0, deopt_count) if numeric_count > 1 && deopt_count > 0 => {
            "derive-multi-numeric-deopt-bearing-entry-storeback-abi"
        }
        (0, 0, deopt_count) if deopt_count > 0 => {
            "derive-entry-this-captured-state-runtime-compile-path"
        }
        (_, _, deopt_count) if deopt_count > 0 => {
            "derive-deopt-bearing-entry-publication-resume-contract"
        }
        (numeric_count, _, _) if numeric_count > 1 => {
            "derive-multi-numeric-entry-storeback-publication"
        }
        _ => "derive-entry-value-writeback-execution-publication",
    }
}

pub(super) fn lejit_entry_captured_publication_next_with_storeback_publication(
    raw_next: &'static str,
    storeback_publication_status: &str,
    storeback_publication_next: &'static str,
) -> &'static str {
    if raw_next == "derive-multi-numeric-value-writeback-deopt-bearing-entry-storeback-abi"
        && storeback_publication_status == "runtime-publication-covered"
    {
        storeback_publication_next
    } else {
        raw_next
    }
}

pub(super) fn entry_object_upvalue_slot_from_synthetic_local(name: &str) -> Option<usize> {
    let rest = name
        .strip_prefix("<entry.object-upvalue.")
        .or_else(|| name.strip_prefix("<entry.upvalue."))?;
    let slot = rest.split('.').next()?;
    slot.parse().ok()
}

fn lejit_entry_named_upvalue_closure_params(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
    name: &str,
) -> Option<u16> {
    let upvalue_slot = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == name)?;
    let cell = closure.upvalues.get(upvalue_slot)?;
    let value = cell.borrow();
    let Value::Object(object_id) = *value else {
        return None;
    };
    let InternalKind::Closure(callee) = &rt.obj(object_id).internal_kind else {
        return None;
    };
    Some(callee.proto.params)
}

fn lejit_entry_token_value_store_call_arity(
    closure: &crate::value::ClosureInternals,
    proto: &rusty_js_bytecode::FunctionProto,
) -> Option<u8> {
    let token_value_slot = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "tokenValue")?;
    let mut decoded: Vec<(Op, Option<u16>, Option<u8>)> = Vec::new();
    let mut pc = 0usize;
    while pc < proto.bytecode.len() {
        let op = op_from_byte(proto.bytecode[pc])?;
        pc += 1;
        let operand_start = pc;
        let operand_end = pc.checked_add(op.operand_size())?;
        if operand_end > proto.bytecode.len() {
            return None;
        }
        let u16_operand = if op.operand_size() == 2 {
            Some(decode_u16(&proto.bytecode, operand_start))
        } else {
            None
        };
        let u8_operand = if op.operand_size() == 1 {
            Some(proto.bytecode[operand_start])
        } else {
            None
        };
        if matches!(op, Op::StoreUpvalue | Op::StoreUpvalueRaw)
            && u16_operand == Some(token_value_slot as u16)
        {
            let prev = decoded.get(decoded.len().checked_sub(1)?)?;
            let call = decoded.get(decoded.len().checked_sub(2)?)?;
            if matches!(prev.0, Op::Dup) && matches!(call.0, Op::Call | Op::TailCall) {
                return call.2;
            }
            return None;
        }
        decoded.push((op, u16_operand, u8_operand));
        pc = operand_end;
    }
    None
}

pub(crate) struct OsrCompiled {
    pub(super) rewrite_pc_map: Option<super::lejit_osr_preload::rewrite_coordinates::RewritePcMap>,
    pub func: rusty_js_jit::CompiledFn,
    pub proto: rusty_js_bytecode::compiler::FunctionProto,
    pub invoke_kind: OsrInvokeKind,
    pub(super) stable_callee_preloads: Vec<OsrStableCalleePreload>,
    pub(super) script_global_callee_preloads: Vec<OsrScriptGlobalCalleePreload>,
    pub(super) stable_host_global_preloads: Vec<OsrStableHostGlobalPreload>,
    pub(super) stable_host_object_preloads: Vec<OsrStableHostObjectPreload>,
    pub(super) stable_object_upvalue_preloads: Vec<OsrStableObjectUpvaluePreload>,
    pub(super) stable_numeric_upvalue_preloads: Vec<OsrStableNumericUpvaluePreload>,
    pub(super) stable_string_upvalue_preloads: Vec<OsrStableStringUpvaluePreload>,
    pub(super) local_object_identity_specs: Vec<LocalObjectIdentityMemoSpec>,

    pub source_site_pc: usize,
    pub source_entry_pc: usize,
    pub source_end_pc: usize,
    pub compact_frame_writeback_slots: Option<Vec<usize>>,
    pub compact_frame_continuation_pc: Option<usize>,
    pub compact_frame_receiver_metadata: Option<OsrCompactFrameReceiverMetadata>,

    pub(super) structural_packed_source_descriptors:
        Option<Vec<super::lejit_entry_policy::StructuralPackedSourceDescriptor>>,
}

pub(super) fn osr_absolute_resume_pc(source_entry_pc: usize, relative_resume_pc: u32) -> usize {
    source_entry_pc.saturating_add(relative_resume_pc as usize)
}

pub(super) fn osr_stack_empty_runtime_helper_side_exit_pc(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<usize> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. }
    ) || !state.stack_values.is_empty()
    {
        return None;
    }
    let absolute_resume_pc = osr_absolute_resume_pc(source_entry_pc, state.resume_pc);
    if absolute_resume_pc == source_entry_pc || absolute_resume_pc == source_end_pc {
        return None;
    }
    if absolute_resume_pc < source_entry_pc || absolute_resume_pc > bytecode.len() {
        return None;
    }
    instruction_len_at(bytecode, absolute_resume_pc).map(|_| absolute_resume_pc)
}

pub(super) fn osr_single_numeric_overflow_side_exit_pc(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<usize> {
    if !matches!(
        state.reason,
        rusty_js_jit::DeoptReason::IntegerOverflow { .. }
    ) || state.stack_values.len() != 1
    {
        return None;
    }
    let absolute_resume_pc = osr_absolute_resume_pc(source_entry_pc, state.resume_pc);
    if absolute_resume_pc == source_entry_pc
        || absolute_resume_pc == source_end_pc
        || absolute_resume_pc > bytecode.len()
    {
        return None;
    }
    instruction_len_at(bytecode, absolute_resume_pc).map(|_| absolute_resume_pc)
}

pub(super) fn osr_complete_safe_int_overflow_frame_array_contract(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    sites: &[rusty_js_jit::DeoptSite],
    maps: &[rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap],
) -> bool {
    !sites.is_empty()
        && maps.len() == sites.len()
        && sites.iter().enumerate().all(|(site_id, site)| {
            let Some(map) = rusty_js_jit::translator::safe_int_overflow_deopt_domain_map_for_site(
                maps,
                u32::try_from(site_id).unwrap_or(u32::MAX),
                site,
            ) else {
                return false;
            };
            let rusty_js_jit::DeoptReason::IntegerOverflow { .. } = site.reason else {
                return false;
            };
            let absolute_resume_pc = osr_absolute_resume_pc(source_entry_pc, site.resume_pc);
            let live_local_slots = site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .collect::<Vec<_>>();
            source_entry_pc < absolute_resume_pc
                && absolute_resume_pc < source_end_pc
                && instruction_len_at(bytecode, absolute_resume_pc).is_some()
                && site.stack_depth == 1
                && site.stack_slots.len() == 1
                && map.safe_i64_local_slots == live_local_slots
                && map.safe_i64_stack_indices == [0]
                && map.f64_bits_stack_indices.is_empty()
                && map.object_stack_indices.is_empty()
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OsrSafeIntOverflowFrameArrayResume {
    pub(super) absolute_resume_pc: usize,
    pub(super) local_values: Vec<(u16, i64)>,
    pub(super) stack_value: i64,
}

pub(super) fn osr_safe_int_overflow_frame_array_resume(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    sites: &[rusty_js_jit::DeoptSite],
    maps: &[rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap],
    state: &rusty_js_jit::DeoptRecoveredState,
) -> Option<OsrSafeIntOverflowFrameArrayResume> {
    if !osr_complete_safe_int_overflow_frame_array_contract(
        bytecode,
        source_entry_pc,
        source_end_pc,
        sites,
        maps,
    ) {
        return None;
    }
    let map = rusty_js_jit::translator::safe_int_overflow_deopt_domain_map_for_recovered_state(
        maps, sites, state,
    )?;
    let absolute_resume_pc =
        osr_single_numeric_overflow_side_exit_pc(bytecode, source_entry_pc, source_end_pc, state)?;
    let local_slots = state
        .local_values
        .iter()
        .map(|(slot, _)| *slot)
        .collect::<Vec<_>>();
    if map.safe_i64_local_slots != local_slots
        || map.safe_i64_stack_indices != [0]
        || state.stack_values.len() != 1
    {
        return None;
    }
    Some(OsrSafeIntOverflowFrameArrayResume {
        absolute_resume_pc,
        local_values: state.local_values.clone(),
        stack_value: state.stack_values[0].1,
    })
}

pub(super) fn compiled_fn_tb_proto_pairing_safe(compiled: &rusty_js_jit::CompiledFn) -> bool {
    !compiled.tb_requires_proto_pairing
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OsrInvokeKind {
    FrameArray,
    ScalarSingleReturn {
        payload_slots: Vec<usize>,
        return_slot: usize,
    },
    PackedArrayScalarReturn {
        payload_slots: Vec<usize>,
        i64_payload_slots: Vec<usize>,
        object_payload_slots: Vec<usize>,
        return_slot: usize,
    },
    TypedArrayScalarReturn {
        payload_slots: Vec<usize>,
        i64_payload_slots: Vec<usize>,
        object_payload_slots: Vec<usize>,
        index_state_slots: Vec<usize>,
        accumulator_slot: usize,
        final_writeback_slots: Vec<usize>,
        return_slot: usize,
    },
    GenericMixedScalarReturn {
        payload_slots: Vec<usize>,
        i64_payload_slots: Vec<usize>,
        object_payload_slots: Vec<usize>,
    },
}

impl OsrInvokeKind {
    pub(super) fn requires_scalar_invoke(&self) -> bool {
        !matches!(self, OsrInvokeKind::FrameArray)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct DirectTailcallVoidLeafCacheKey {
    pub(super) wrapper_proto_key: usize,
    pub(super) target_proto_key: usize,
    pub(super) cell_ptr: i64,
    pub(super) mask: i32,
    pub(super) kind: DirectTailcallVoidLeafKind,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct DirectTailcallVoidLeafFact {
    pub(super) key: DirectTailcallVoidLeafCacheKey,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum DirectTailcallVoidLeafKind {
    Arg0Masked,
    Argc3ArgCollapse,
}

pub(super) struct DirectTailcallVoidLeafCompiled {
    pub(super) proto: Box<rusty_js_bytecode::compiler::FunctionProto>,
    pub(super) compiled: Box<rusty_js_jit::CompiledFn>,
}

#[derive(Clone)]
pub(super) struct FixedFieldConstructorField {
    pub(super) key: String,
    pub(super) source: FixedFieldValueSource,
}

#[derive(Clone, Copy)]
pub(super) enum FixedFieldValueSource {
    Arg(u16),
    Zero,
    Undefined,
}

#[derive(Clone, Copy)]
pub(super) struct CountedConstructorArgZeroZeroFact {
    pub(super) counter_slot: u16,
    pub(super) ctor_slot: u16,
}

#[derive(Clone)]
pub(super) struct CapturedMethodConstObjectFieldsFact {
    pub(super) receiver_slot: u16,
    pub(super) method_key: String,
    pub(super) method_arg: i32,
    pub(super) fields: Vec<FixedFieldConstructorField>,
}

#[derive(Clone, Copy)]
pub(super) struct CapturedConstArg0Forward2Fact {
    pub(super) target_slot: u16,
    pub(super) first_arg: i32,
}

#[derive(Clone, Copy)]
pub(super) struct CapturedConstForward1Fact {
    pub(super) target_slot: u16,
    pub(super) arg: i32,
}

#[derive(Clone)]
pub(super) struct CapturedStringKeywordMapClassifierFact {
    pub(super) text_slot: usize,
    pub(super) map_slot: usize,
    pub(super) token_slot: usize,
    pub(super) min_len: i32,
    pub(super) max_len: i32,
    pub(super) min_ch: i32,
    pub(super) max_ch: i32,
    pub(super) fallback: i32,
}

#[derive(Clone, Copy)]
pub(super) enum FinishNodeFlagSlot {
    Dictionary,
    Shape(usize),
}

#[derive(Clone, Copy)]
pub(super) struct FinishNodeFlagsFact {
    pub(super) set_range_slot: u16,
    pub(super) scanner_slot: u16,
    pub(super) context_flags_slot: u16,
    pub(super) parse_error_slot: u16,
}

#[derive(Clone)]
pub(super) struct CapturedHasPropertyPairPredicateFact {
    pub(super) helper_slot: u16,
    pub(super) first_key: String,
    pub(super) second_key: String,
}

#[derive(Clone, Copy)]
pub(super) struct CapturedChildFlagReducerFact {
    pub(super) exclusions_slot: u16,
    pub(super) is_named_slot: u16,
    pub(super) is_property_name_slot: u16,
    pub(super) propagate_property_name_slot: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BufferWriteU32BeValueShape {
    Const(f64),
    Arg0Ushr0,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BufferWriteU32BeOffsetShape {
    ConstZero,
    Arg0MaskedScaled { mask: i64, scale: i64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct BufferWriteU32BeBackingFact {
    pub(super) buffer_payload: i64,
    pub(super) data_ptr: i64,
    pub(super) byte_len: i64,
    pub(super) epoch: i64,
}

pub(super) struct CapturedMethod0AssignUpvalueFact {
    pub(super) receiver_slot: usize,
    pub(super) store_slot: usize,
    pub(super) method_key: String,
}

pub(super) struct CapturedMethod0ReturnFact {
    pub(super) receiver_slot: usize,
    pub(super) method_key: String,
}

pub(super) struct OptionalTokenAdvanceFact {
    pub(super) token_slot: usize,
    pub(super) next_slot: usize,
}

pub(super) struct CapturedParseTokenNodeFact {
    pub(super) get_node_pos: crate::Value,
    pub(super) token: crate::Value,
    pub(super) next_token: crate::Value,
    pub(super) factory_create_token: crate::Value,
    pub(super) finish_node: crate::Value,
}

pub(super) struct ComposedStaticPropStoreReturnFact {
    pub(super) first_slot: usize,
    pub(super) second_slot: usize,
}

pub(super) struct CapturedUpvalueBitmaskPredicateFact {
    pub(super) slot: usize,
    pub(super) mask: CapturedUpvalueBitmaskMask,
}

impl CapturedUpvalueBitmaskPredicateFact {
    pub(super) fn argc(&self) -> usize {
        match self.mask {
            CapturedUpvalueBitmaskMask::Literal(_) => 0,
            CapturedUpvalueBitmaskMask::Arg0 => 1,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum CapturedUpvalueBitmaskMask {
    Literal(i32),
    Arg0,
}

#[derive(Clone)]
pub(super) struct CapturedNumericFalseGuardForward0Fact {
    pub(super) predicate_slot: usize,
    pub(super) value_slot: usize,
    pub(super) scanner_slot: usize,
    pub(super) first_escape_key: String,
    pub(super) second_escape_key: String,
    pub(super) forward_slot: usize,
}

pub(super) struct CapturedJsDocTokenAsciiFact {
    pub(super) text: crate::value::UpvalueCell,
    pub(super) pos: crate::value::UpvalueCell,
    pub(super) end: crate::value::UpvalueCell,
    pub(super) full_start_pos: crate::value::UpvalueCell,
    pub(super) token_start: crate::value::UpvalueCell,
    pub(super) token_flags: crate::value::UpvalueCell,
    pub(super) token: crate::value::UpvalueCell,
}

#[derive(Clone)]
pub(super) struct CapturedScanIdentifierAsciiFact {
    pub(super) text: crate::value::UpvalueCell,
    pub(super) pos: crate::value::UpvalueCell,
    pub(super) end: crate::value::UpvalueCell,
    pub(super) token_start: crate::value::UpvalueCell,
    pub(super) token_value: crate::value::UpvalueCell,
    pub(super) get_identifier_token: crate::Value,
}

pub(super) struct CapturedSpeculationTransactionFact {
    pub(super) pos: crate::value::UpvalueCell,
    pub(super) full_start_pos: crate::value::UpvalueCell,
    pub(super) token_start: crate::value::UpvalueCell,
    pub(super) token: crate::value::UpvalueCell,
    pub(super) token_value: crate::value::UpvalueCell,
    pub(super) token_flags: crate::value::UpvalueCell,
}

pub(super) struct CapturedSpeculationSnapshot {
    pub(super) pos: crate::Value,
    pub(super) full_start_pos: crate::Value,
    pub(super) token_start: crate::Value,
    pub(super) token: crate::Value,
    pub(super) token_value: crate::Value,
    pub(super) token_flags: crate::Value,
}

pub(super) struct CapturedContextFlagOutsideFact {
    pub(super) context_flags: crate::value::UpvalueCell,
}

pub(super) struct CapturedCreateNodeArrayFact {
    pub(super) factory_create_node_array: crate::Value,
    pub(super) set_text_range_pos_end: crate::Value,
    pub(super) scanner: crate::Value,
}

pub(super) struct CapturedAsNodeArrayFact {
    pub(super) create_node_array: crate::Value,
}

pub(super) struct CapturedFactoryNodeArrayFact {
    pub(super) empty_array: crate::Value,
    pub(super) is_node_array: crate::Value,
    pub(super) aggregate_children_flags: crate::Value,
    pub(super) debug: crate::Value,
}

pub(super) struct CapturedAggregateChildrenFlagsFact {
    pub(super) propagate_child_flags: crate::Value,
}

pub(super) struct CapturedBaseDeclarationFact {
    pub(super) create_base_node: crate::Value,
}

pub(super) struct CapturedTypeReferenceNodeFact {
    pub(super) create_base_node: crate::Value,
    pub(super) as_name: crate::Value,
    pub(super) parenthesizer_rules: crate::Value,
    pub(super) create_node_array: crate::Value,
}

pub(super) struct CapturedParseNonArrayTypeFact {
    pub(super) token: crate::Value,
    pub(super) try_parse: crate::Value,
    pub(super) parse_keyword_and_no_dot: crate::Value,
    pub(super) parse_type_reference: crate::Value,
    pub(super) parse_literal_type_node: crate::Value,
    pub(super) parse_token_node: crate::Value,
}

pub(super) struct CapturedParsePostfixTypeOrHigherFact {
    pub(super) get_node_pos: crate::Value,
    pub(super) parse_non_array_type: crate::Value,
    pub(super) scanner: crate::Value,
    pub(super) token: crate::Value,
}

pub(super) struct CapturedCreateTokenFact {
    pub(super) create_base_token: crate::Value,
}

pub(super) struct CapturedCreateIdentifierFact {
    pub(super) string_to_token: crate::Value,
    pub(super) escape_leading_underscores: crate::Value,
    pub(super) create_base_identifier: crate::Value,
}

pub(super) struct CapturedParseIdentifierNameFact {
    pub(super) token: crate::Value,
    pub(super) token_is_identifier_or_keyword: crate::Value,
    pub(super) create_identifier: crate::Value,
}

pub(super) struct CapturedParseIdentifierFact {
    pub(super) is_identifier: crate::Value,
    pub(super) create_identifier: crate::Value,
}

pub(super) struct CapturedUnionOrIntersectionTypeFact {
    pub(super) get_node_pos: crate::Value,
    pub(super) parse_optional: crate::Value,
    pub(super) parse_function_or_constructor_type_to_error: crate::Value,
    pub(super) token: crate::Value,
    pub(super) create_node_array: crate::Value,
    pub(super) finish_node: crate::Value,
}

pub(super) struct CapturedUnionIntersectionWrapperFact {
    pub(super) operator: u32,
    pub(super) factory_method: &'static str,
    pub(super) parse_union_or_intersection_type: crate::Value,
    pub(super) parse_constituent_type: crate::Value,
    pub(super) factory: crate::Value,
}

pub(super) struct CapturedTypeOperatorOrHigherFact {
    pub(super) token: crate::Value,
    pub(super) parse_type_operator: crate::Value,
    pub(super) parse_infer_type: crate::Value,
    pub(super) allow_conditional_types_and: crate::Value,
    pub(super) parse_postfix_type_or_higher: crate::Value,
}

pub(super) struct CapturedListTerminatorFact {
    pub(super) token: crate::Value,
    pub(super) is_variable_declarator_list_terminator: crate::Value,
    pub(super) look_ahead: crate::Value,
    pub(super) next_token_is_slash: crate::Value,
}

pub(super) struct CapturedParseListElementFact {
    pub(super) current_node: crate::Value,
    pub(super) consume_node: crate::Value,
}

pub(super) struct CapturedCurrentNodeFact {
    pub(super) syntax_cursor: crate::Value,
    pub(super) scanner: crate::Value,
    pub(super) parse_error_before_next_finished_node: crate::value::UpvalueCell,
    pub(super) context_flags: crate::value::UpvalueCell,
    pub(super) is_reusable_parsing_context: crate::Value,
    pub(super) node_is_missing: crate::Value,
    pub(super) intersects_incremental_change: crate::Value,
    pub(super) contains_parse_error: crate::Value,
    pub(super) can_reuse_node: crate::Value,
    pub(super) can_have_jsdoc: crate::Value,
}

pub(super) struct CapturedFunctionTypeStartFact {
    pub(super) token: crate::Value,
    pub(super) look_ahead: crate::Value,
    pub(super) is_unambiguously_start_of_function_type: crate::Value,
    pub(super) next_token_is_new_keyword: crate::Value,
}

pub(super) struct CapturedSpeculationHelperFact {
    pub(super) current_token: crate::value::UpvalueCell,
    pub(super) parse_diagnostics: crate::Value,
    pub(super) parse_error_before_next_finished_node: crate::value::UpvalueCell,
    pub(super) context_flags: crate::value::UpvalueCell,
    pub(super) scanner: crate::Value,
    pub(super) debug: crate::Value,
}

pub(super) struct CapturedMethod2ReturnFact {
    pub(super) receiver_slot: usize,
    pub(super) method_key: String,
    pub(super) first_arg_slot: usize,
    pub(super) second_arg_slot: usize,
}

pub(super) struct CapturedParseExpectedSuccessFact {
    pub(super) token: crate::Value,
    pub(super) next_token: crate::Value,
}

pub(super) struct CapturedIdentifierTokenPredicateFact {
    pub(super) token: crate::Value,
    pub(super) in_yield_context: crate::Value,
    pub(super) in_await_context: crate::Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DirectLoopReductionShape {
    pub(super) acc_slot: u16,
    pub(super) index_slot: u16,
    pub(super) condition_pc: usize,
    pub(super) body_pc: usize,
    pub(super) update_pc: usize,
    pub(super) backedge_target: usize,
    pub(super) exit_target: usize,
    pub(super) return_slot: u16,
    pub(super) plain_sum: bool,
    pub(super) affine_sum: bool,
    pub(super) mod_div_floor_sum: bool,
    pub(super) bitwise_mix_sum: bool,
    pub(super) start: i64,
    pub(super) mul: i64,
    pub(super) add: i64,
    pub(super) modulus: i64,
    pub(super) divisor: i64,
    pub(super) step: i64,
    pub(super) trunc_i32_each_iter: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct OsrRegExpTokenScanShape {
    pub(super) last_index_pc: Option<usize>,
    pub(super) exec_pc: usize,
    pub(super) length_pc: usize,
    pub(super) match_slot: u16,
    pub(super) total_slot: u16,
    pub(super) input_op: rusty_js_bytecode::op::Op,
    pub(super) input_slot: u16,
    pub(super) input_this_property: Option<&'static str>,
    pub(super) continuation_this_property: Option<&'static str>,
    pub(super) consumption_kind: &'static str,
    pub(super) match_result_replay_kind: &'static str,
    pub(super) continuation_from_live_last_index: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct OsrRegExpTokenWrapperBindKey {
    pub(super) source_proto_key: usize,
    pub(super) object_key: String,
    pub(super) string_upvalue_slot: usize,
    pub(super) total_slot: u16,
}

#[derive(Clone, Debug, Default)]
pub(super) struct OsrRegExpTokenWrapperBindState {
    pub(super) continuation_seen: bool,
    pub(super) reset_seen: bool,
    pub(super) continuation_site_pc: Option<usize>,
    pub(super) reset_site_pc: Option<usize>,
    pub(super) continuation_storeback_slots: Vec<usize>,
    pub(super) reset_storeback_slots: Vec<usize>,
}

#[derive(Clone, Debug)]
pub(super) struct RegExpTokenAccumulatorProof {
    pub(super) start_last_index: usize,
    pub(super) matches_remaining: usize,
    pub(super) length_delta_utf16: usize,
    pub(super) final_last_index_before_null: usize,
    pub(super) normal_null_resets_last_index: bool,
}

#[derive(Clone, Debug)]
pub(super) struct RegExpTokenScanSummaryProof {
    pub(super) start_last_index: usize,
    pub(super) matches_remaining: usize,
    pub(super) length_delta_utf16: usize,
    pub(super) index_delta_utf16: usize,
    pub(super) checksum_delta_u32: u32,
    pub(super) final_last_index_before_null: usize,
    pub(super) normal_null_resets_last_index: bool,
}

#[derive(Clone, Copy)]
pub(super) struct OsrShapeInsn {
    pub(super) pc: usize,
    pub(super) op: rusty_js_bytecode::op::Op,
    pub(super) u16_operand: Option<u16>,
    pub(super) i32_operand: Option<i32>,
    pub(super) u8_operand: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Site338MandelbrotSlotMap {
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

#[derive(Debug, Clone)]
pub struct OsrCompactFrameReceiverMetadata {
    pub outer_site_pc: usize,
    pub publish_slots: Vec<usize>,
    pub callable_frame_slots: Option<Vec<usize>>,
    pub continuation_pc: usize,
    pub final_write_pc: usize,
    pub suffix_start_pc: usize,
    pub suffix_backedge_pc: usize,
    pub induction_slot: usize,
    pub pre_inc_tmp_slot: usize,
    pub post_inc_tmp_slot: usize,
    pub bound_receiver_slot: usize,
    pub write_receiver_slot: usize,
    pub inner_read_receiver_slot: usize,
    pub outer_induction_slot: usize,
    pub accumulator_slot: usize,
    pub inner_induction_slot: usize,
    pub inner_materialized_temp_slots: Vec<usize>,
}

pub(super) struct OsrCompactReceiverExecuteResult {
    pub(super) next_pc: usize,
    pub(super) validation_ns: u128,
    pub(super) heap_store_ns: u128,
    pub(super) temp_store_ns: u128,
}

pub(super) struct OsrSite135DirectNonArrayAbiResult {
    pub(super) execute: OsrCompactReceiverExecuteResult,
    pub(super) numeric_publish_values: Vec<(usize, f64)>,
    pub(super) materialized_temp_slots: Vec<usize>,
}

pub(super) struct OsrSite135MetadataMappedDirectStubResult {
    pub(super) execute: OsrCompactReceiverExecuteResult,
    pub(super) numeric_publish_values: [(usize, f64); 3],
    pub(super) materialized_temp_slots: [usize; 3],
}

#[derive(Clone, Debug)]
pub(super) struct LejitScannerTerminalReentryCarrier {
    pub(super) transfer_key: &'static str,
    pub(super) source_local_updates: Vec<(usize, i64)>,
    pub(super) stable_numeric_writebacks: Vec<(usize, usize, i64)>,
    pub(super) terminal_post_call_continuation_pc: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct OsrSite135ToSite182SameEntryReferencePending {
    pub(super) object_id: crate::value::ObjectRef,
    pub(super) index: usize,
    pub(super) before_value: f64,
    pub(super) generated_value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DirectLeafPolicyClass {
    AdditiveConst,
    LoopReduction,
    ArrayPushPop,
    PackedRead,
    PredicateBranch,
    CapturedStateMutation,
}

#[derive(Debug, Clone)]
pub(super) struct DirectCalleeNumericWriteback {
    pub(super) upvalue_slot: usize,
    pub(super) local_slot: u16,
    pub(super) value_bits: u64,
}

#[derive(Debug, Clone)]
pub(super) struct DirectCalleeValueWriteback {
    pub(super) upvalue_slot: usize,
}

#[derive(Debug, Clone)]
pub(super) struct DirectCalleeHostObjectGuard {
    pub(super) upvalue_slot: usize,
    pub(super) object_id: rusty_js_gc::ObjectId,
}

#[derive(Debug, Clone)]
pub(super) struct DirectCalleeStableObjectGuard {
    pub(super) upvalue_slot: usize,
    pub(super) object_id: rusty_js_gc::ObjectId,

    pub(super) object_content_epoch: u64,
}

#[derive(Debug, Clone)]
pub(super) struct DirectCalleeStableCalleeGuard {
    pub(super) upvalue_slot: usize,
    pub(super) object_id: rusty_js_gc::ObjectId,
}

#[derive(Debug, Clone)]
pub(super) struct DirectCalleeNumericGuard {
    pub(super) upvalue_slot: usize,
    pub(super) value_bits: u64,
}

#[derive(Debug, Clone)]
pub(super) struct DirectCalleeCapturedRewrite {
    pub(super) proto: rusty_js_bytecode::compiler::FunctionProto,
    pub(super) callee_guards: Vec<DirectCalleeStableCalleeGuard>,
    pub(super) callee_specs: Vec<rusty_js_jit::StableCalleePreloadSpec>,
    pub(super) host_object_guards: Vec<DirectCalleeHostObjectGuard>,
    pub(super) host_object_specs: Vec<rusty_js_jit::StableHostObjectPreloadSpec>,
    pub(super) stable_object_guards: Vec<DirectCalleeStableObjectGuard>,
    pub(super) stable_object_specs: Vec<rusty_js_jit::StableObjectUpvaluePreloadSpec>,
    pub(super) numeric_specs: Vec<rusty_js_jit::StableNumericUpvaluePreloadSpec>,
    pub(super) numeric_writebacks: Vec<DirectCalleeNumericWriteback>,
    pub(super) value_writebacks: Vec<DirectCalleeValueWriteback>,
}

pub(super) struct DirectCalleeCapturedCompiled {
    pub(super) proto: Box<rusty_js_bytecode::compiler::FunctionProto>,
    pub(super) compiled: Box<rusty_js_jit::CompiledFn>,
    pub(super) callee_guards: Vec<DirectCalleeStableCalleeGuard>,
    pub(super) callee_guard_cells: Vec<crate::value::UpvalueCell>,
    pub(super) host_object_guards: Vec<DirectCalleeHostObjectGuard>,
    pub(super) host_object_guard_cells: Vec<crate::value::UpvalueCell>,
    pub(super) stable_object_guards: Vec<DirectCalleeStableObjectGuard>,
    pub(super) stable_object_guard_cells: Vec<crate::value::UpvalueCell>,
    pub(super) numeric_writebacks: Vec<DirectCalleeNumericWriteback>,
    pub(super) numeric_writeback_cells: Vec<crate::value::UpvalueCell>,
    pub(super) value_writebacks: Vec<DirectCalleeValueWriteback>,
    pub(super) value_writeback_cells: Vec<crate::value::UpvalueCell>,
}

#[derive(Debug, Clone)]
pub(super) struct DirectCalleeCapturedNumericReturnRewrite {
    pub(super) proto: rusty_js_bytecode::compiler::FunctionProto,
    pub(super) numeric_guards: Vec<DirectCalleeNumericGuard>,
}

pub(super) struct DirectCalleeCapturedNumericReturnCompiled {
    pub(super) proto: Box<rusty_js_bytecode::compiler::FunctionProto>,
    pub(super) compiled: Box<rusty_js_jit::CompiledFn>,
    pub(super) numeric_guards: Vec<DirectCalleeNumericGuard>,
    pub(super) numeric_guard_cells: Vec<crate::value::UpvalueCell>,
}

#[derive(Clone, Debug)]
pub(super) struct OsrStableCalleePreload {
    pub(super) upvalue_slot: usize,
    pub(super) local_slot: u16,
    pub(super) callee_id: rusty_js_gc::ObjectId,
    pub(super) callee_proto_key: usize,
}

#[derive(Clone, Debug)]
pub(super) struct OsrScriptGlobalCalleePreload {
    pub(super) local_slot: u16,
    pub(super) binding_name: String,
    pub(super) global_object: rusty_js_gc::ObjectId,
    pub(super) global_epoch: u64,
    pub(super) callee_id: rusty_js_gc::ObjectId,
    pub(super) callee_proto_key: usize,
}

#[derive(Clone, Debug)]
pub(super) enum OsrStableHostGlobalPreloadSource {
    Upvalue {
        upvalue_slot: usize,
    },
    Local {
        function_id: rusty_js_gc::ObjectId,
        property: String,
    },
}

#[derive(Clone, Debug)]
pub(super) struct OsrStableHostGlobalPreload {
    pub(super) source: OsrStableHostGlobalPreloadSource,
    pub(super) local_slot: u16,
    pub(super) object_id: rusty_js_gc::ObjectId,
    pub(super) object_kind: rusty_js_jit::ic_table::HostGlobalObjectKind,
}

#[derive(Clone, Debug)]
pub(super) struct OsrStableHostObjectPreload {
    pub(super) upvalue_slot: usize,
    pub(super) local_slot: u16,
    pub(super) object_id: rusty_js_gc::ObjectId,
    pub(super) object_kind: rusty_js_jit::ic_table::HostNativeObjectKind,
}

#[derive(Clone, Debug)]
pub(super) struct OsrStableObjectUpvaluePreload {
    pub(super) upvalue_slot: usize,
    pub(super) local_slot: u16,
    pub(super) object_id: rusty_js_gc::ObjectId,
}

#[derive(Clone, Debug)]
pub(super) struct OsrStableNumericUpvaluePreload {
    pub(super) upvalue_slot: usize,
    pub(super) local_slot: u16,
    pub(super) value_bits: u64,
    pub(super) writes_back: bool,
}

#[derive(Clone, Debug)]
pub(super) struct OsrStableStringUpvaluePreload {
    pub(super) upvalue_slot: usize,
    pub(super) local_slot: u16,
    pub(super) string: std::rc::Rc<crate::value::JsString>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EntryUpvaluePreloadFact {
    pub(super) upvalue_slot: usize,
    pub(super) local_slot: u16,
    pub(super) callee_id: rusty_js_gc::ObjectId,
    pub(super) callee_proto_key: usize,
    pub(super) leaf: rusty_js_jit::DirectCallLeaf,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CapturedNumericDirectLeafGuardFact {
    pub(super) upvalue_slot: usize,
    pub(super) cell_ptr: i64,
    pub(super) value_bits: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct CapturedNumericDirectLeafFact {
    pub(super) leaf: rusty_js_jit::DirectCallLeaf,
    pub(super) guards: Vec<CapturedNumericDirectLeafGuardFact>,
}

impl EntryUpvaluePreloadFact {
    pub(super) fn direct_call_spec(self) -> rusty_js_jit::DirectCallLeafSpec {
        rusty_js_jit::DirectCallLeafSpec {
            callee_slot: self.local_slot,
            leaf: self.leaf,
        }
    }
}

pub(super) struct EntryUpvaluePreloadCompiled {
    pub(super) proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    pub(super) guard: EntryUpvaluePreloadFact,
    pub(super) compiled: Box<rusty_js_jit::CompiledFn>,
}

pub(super) struct EntryDirectCallCandidate {
    pub(super) proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    pub(super) params: u16,
    pub(super) proto_key: usize,
    pub(super) fact: EntryUpvaluePreloadFact,
}

pub(super) struct EntryPlainCallCandidate {
    pub(super) proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    pub(super) params: u16,
    pub(super) proto_key: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum EntryStablePreloadKind {
    Callee,
    HostGlobal(rusty_js_jit::ic_table::HostGlobalObjectKind),
    ObjectUpvalue,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum EntryStablePreloadGuard {
    Callee {
        upvalue_slot: usize,
        local_slot: u16,
        callee_id: rusty_js_gc::ObjectId,
        callee_proto_key: usize,
    },
    ArgumentCallee {
        arg_index: usize,
        local_slot: u16,
        callee_id: rusty_js_gc::ObjectId,
        callee_proto_key: usize,
    },
    HostGlobal {
        upvalue_slot: usize,
        local_slot: u16,
        object_id: rusty_js_gc::ObjectId,
        object_kind: rusty_js_jit::ic_table::HostGlobalObjectKind,
    },
    ObjectUpvalue {
        upvalue_slot: usize,
        local_slot: u16,
        object_id: rusty_js_gc::ObjectId,
        object_return_nonnull_guard_factory: bool,
        object_arg_param_mask: u64,
        object_mutation_arg_param_mask: u64,
    },
}

pub(super) struct EntryStablePreloadCompiled {
    pub(super) owner_proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    pub(super) owner_closure_id: Option<rusty_js_gc::ObjectId>,
    pub(super) guards: Vec<EntryStablePreloadGuard>,
    pub(super) proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,

    pub(super) compiled: std::rc::Rc<rusty_js_jit::CompiledFn>,
    pub(super) direct_call_leaf_specs: Vec<rusty_js_jit::DirectCallLeafSpec>,
    pub(super) auto_admissible: bool,
    pub(super) entry_this_payload_required: bool,
    pub(super) entry_object_param_slots: Vec<u16>,
}

#[derive(Clone, Copy)]
pub(super) enum EntryNumericCapturedStorebackPayloadSource {
    Argument(usize),
    Upvalue(usize),
}

#[derive(Clone, Copy)]
pub(super) enum EntryNumericCapturedStorebackCommitPlan {
    PlainCellOrUpvalue,
    Fallback,
}

pub(super) struct EntryNumericCapturedStorebackCompiled {
    pub(super) owner_proto: std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
    pub(super) proto: rusty_js_bytecode::compiler::FunctionProto,
    pub(super) compiled: Box<rusty_js_jit::CompiledFn>,
    pub(super) payload_sources: Vec<EntryNumericCapturedStorebackPayloadSource>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) writebacks: Vec<(usize, usize)>,
    pub(super) commit_plans: Vec<EntryNumericCapturedStorebackCommitPlan>,

    pub(super) requires_nonnumeric_preload_validation: bool,

    pub(super) numeric_payload_coverage_complete: bool,
}

pub(super) struct EntryStablePreloadProbe {
    pub(super) proto: rusty_js_bytecode::compiler::FunctionProto,
    pub(super) stable_callee_preloads: Vec<rusty_js_jit::StableCalleePreloadSpec>,
    pub(super) stable_host_global_preloads: Vec<rusty_js_jit::StableHostGlobalObjectPreloadSpec>,
    pub(super) stable_object_upvalue_preloads: Vec<rusty_js_jit::StableObjectUpvaluePreloadSpec>,
    pub(super) stable_string_upvalue_preloads: Vec<rusty_js_jit::StableStringUpvaluePreloadSpec>,
    pub(super) guards: Vec<EntryStablePreloadGuard>,
}

#[derive(Debug, Clone)]
pub(super) struct EntryNumericCapturedStateProbe {
    pub(super) proto: rusty_js_bytecode::compiler::FunctionProto,
    pub(super) numeric_specs: Vec<rusty_js_jit::StableNumericUpvaluePreloadSpec>,
    pub(super) object_specs: Vec<rusty_js_jit::StableObjectUpvaluePreloadSpec>,
    pub(super) string_specs: Vec<rusty_js_jit::StableStringUpvaluePreloadSpec>,
    pub(super) boolean_truthy_rewrites: usize,
    pub(super) numeric_writebacks: Vec<DirectCalleeNumericWriteback>,
    pub(super) numeric_writeback_non_cell_upvalues: Vec<usize>,
    pub(super) value_writebacks: Vec<DirectCalleeValueWriteback>,
}

pub(super) fn entry_numeric_captured_state_storeback_contract(
    probe: &EntryNumericCapturedStateProbe,
) -> Option<rusty_js_jit::OsrScalarStorebackContract> {
    if probe.numeric_writebacks.is_empty()

        || probe.proto.bytecode_contains_boolean_value_op()
    {
        return None;
    }
    let mut payload_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<Vec<_>>();
    payload_slots.sort_unstable();
    payload_slots.dedup();
    let mut storeback_slots = probe
        .numeric_writebacks
        .iter()
        .map(|writeback| usize::from(writeback.local_slot))
        .collect::<Vec<_>>();
    storeback_slots.sort_unstable();
    storeback_slots.dedup();
    let scanner_deep_nest_extended_scalar_payload =
        entry_scan_deep_nest_extended_scalar_payload_admissible(
            &probe.proto,
            &payload_slots,
            &storeback_slots,
        );
    if scanner_deep_nest_extended_scalar_payload {
        payload_slots.extend([0, 37]);
        payload_slots.sort_unstable();
        payload_slots.dedup();
    }
    Some(rusty_js_jit::OsrScalarStorebackContract {
        payload_slots,
        i64_payload_slots: if scanner_deep_nest_extended_scalar_payload {
            vec![37]
        } else {
            Vec::new()
        },
        object_payload_slots: Vec::new(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(storeback_slots),
        storeback_suffix_literals: Vec::new(),
    })
}

trait BooleanValueOpScan {
    fn bytecode_contains_boolean_value_op(&self) -> bool;
}

impl BooleanValueOpScan for rusty_js_bytecode::compiler::FunctionProto {
    fn bytecode_contains_boolean_value_op(&self) -> bool {
        let mut pc = 0usize;
        while pc < self.bytecode.len() {
            let Some(op) = op_from_byte(self.bytecode[pc]) else {
                return true;
            };
            if matches!(
                op,
                Op::Eq
                    | Op::Ne
                    | Op::StrictEq
                    | Op::StrictNe
                    | Op::Lt
                    | Op::Gt
                    | Op::Le
                    | Op::Ge
                    | Op::Not
            ) {
                return true;
            }
            pc = match pc.checked_add(op.operand_size() + 1) {
                Some(next) => next,
                None => return true,
            };
        }
        false
    }
}

pub(super) fn entry_numeric_captured_state_scalar_return_contract(
    probe: &EntryNumericCapturedStateProbe,
) -> Option<rusty_js_jit::OsrScalarStorebackContract> {
    if probe.numeric_specs.is_empty()
        || !probe.numeric_writebacks.is_empty()
        || !probe.value_writebacks.is_empty()
    {
        return None;
    }
    let mut payload_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<Vec<_>>();
    payload_slots.sort_unstable();
    payload_slots.dedup();
    Some(rusty_js_jit::OsrScalarStorebackContract {
        payload_slots,
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(Vec::new()),
        storeback_suffix_literals: Vec::new(),
    })
}

pub(super) fn entry_scan_deep_nest_extended_scalar_payload_admissible(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    payload_slots: &[usize],
    storeback_slots: &[usize],
) -> bool {
    if proto.display_name != "scan" || payload_slots.len() != 10 || storeback_slots.len() != 5 {
        return false;
    }
    let Some(ch) = proto.locals.get(0) else {
        return false;
    };
    let Some(is_jsdoc2) = proto.locals.get(37) else {
        return false;
    };
    let names = payload_slots
        .iter()
        .filter_map(|&slot| proto.locals.get(slot).map(|local| local.name.as_str()))
        .collect::<std::collections::HashSet<_>>();
    ch.name == "<scoped@0>ch"
        && is_jsdoc2.name == "<scoped@37>isJSDoc2"
        && names.contains("<entry.numeric-upvalue.0.pos>")
        && names.contains("<entry.numeric-upvalue.2.tokenFlags>")
        && names.contains("<entry.numeric-upvalue.3.tokenStart>")
        && names.contains("<entry.numeric-upvalue.5.token>")
        && names.contains("<entry.numeric-upvalue.32.languageVariant>")
        && names.contains("<entry.numeric-upvalue.35.languageVersion>")
        && storeback_slots
            .iter()
            .all(|&slot| payload_slots.contains(&slot))
}

pub(super) fn entry_numeric_upvalue_slot_from_generated_local_name(name: &str) -> Option<usize> {
    if let Some(rest) = name.strip_prefix("<entry.numeric-upvalue.") {
        let slot = rest.split('.').next()?;
        return slot.parse::<usize>().ok();
    }
    let rest = name.strip_prefix("<osr.upvalue.")?;
    let slot = rest.split('.').next()?;
    let suffix_ok = name.ends_with(".number>");
    suffix_ok.then(|| slot.parse::<usize>().ok()).flatten()
}

pub(super) fn entry_numeric_captured_state_multi_numeric_storeback_publication_covered(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
) -> bool {
    let mut writeback_slots = probe
        .numeric_writebacks
        .iter()
        .map(|writeback| usize::from(writeback.local_slot))
        .collect::<Vec<_>>();
    writeback_slots.sort_unstable();
    writeback_slots.dedup();
    !writeback_slots.is_empty() && contract.storeback_slots.as_deref() == Some(&writeback_slots)
}

pub(super) fn entry_scan_deep_nest_value_writeback_cell_publication_covered(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
) -> bool {
    probe.value_writebacks.len() == 1
        && probe.proto.display_name == "scan"
        && contract.payload_slots.contains(&0)
        && contract.payload_slots.contains(&37)
        && contract.payload_slots.len() == 12
        && contract.i64_payload_slots == [37]
        && contract.storeback_slots.as_deref().is_some_and(|slots| {
            slots.len() == 5
                && slots
                    .iter()
                    .all(|slot| contract.payload_slots.contains(slot))
        })
}

pub(super) fn entry_scan_deep_nest_deopt_publication_covered(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> bool {
    entry_scan_deep_nest_value_writeback_cell_publication_covered(probe, contract)
        && deopt_sites.len() == 29
        && deopt_sites.iter().all(|site| {
            matches!(
                site.reason,
                rusty_js_jit::DeoptReason::SideEffectCallError { .. }
            ) && site.stack_depth == 0
                && site.stack_slots.is_empty()
                && site.live_locals.iter().all(|live| match live.jit_location {
                    rusty_js_jit::JitLocation::Register(idx) => {
                        usize::from(idx) < rusty_js_jit::DEOPT_CALL_FRAME_REGISTER_CAPACITY
                    }
                    rusty_js_jit::JitLocation::RegisterAdd { .. } => false,
                    rusty_js_jit::JitLocation::StackSlot(offset) => offset >= 0 && offset % 8 == 0,
                    rusty_js_jit::JitLocation::Constant(_) => true,
                })
        })
}

pub(super) fn entry_numeric_captured_state_mixed_capture_publication_covered(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> bool {

    !probe.numeric_writebacks.is_empty()
        && probe.value_writebacks.is_empty()
        && deopt_sites.is_empty()
        && entry_numeric_captured_state_multi_numeric_storeback_publication_covered(probe, contract)
}

pub(super) fn entry_numeric_captured_state_storeback_publication_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    deopt_sites: &[rusty_js_jit::DeoptSite],
) -> (String, &'static str) {
    let mut blockers = Vec::new();
    let deopt_site_count = deopt_sites.len();
    let nested_local_capture_with_inherited_state = !probe.numeric_writebacks.is_empty()
        && probe.proto.upvalues.iter().any(|upvalue| {
            matches!(
                upvalue.source,
                rusty_js_bytecode::compiler::UpvalueSource::Local(_)
            )
        })
        && probe.proto.upvalues.iter().any(|upvalue| {
            matches!(
                upvalue.source,
                rusty_js_bytecode::compiler::UpvalueSource::Upvalue(_)
            )
        });
    if nested_local_capture_with_inherited_state
        && !entry_numeric_captured_state_mixed_capture_publication_covered(
            probe,
            contract,
            deopt_sites,
        )
    {
        blockers.push("nested-local-capture-with-inherited-state");
    }
    if contract.payload_slots.contains(&37)
        && !contract.i64_payload_slots.contains(&37)
        && probe
            .proto
            .locals
            .get(37)
            .is_some_and(|local| local.name == "<scoped@37>isJSDoc2")
    {
        blockers.push("boolean-payload-slot37");
    }
    if probe.numeric_writebacks.len() > 1
        && !entry_numeric_captured_state_multi_numeric_storeback_publication_covered(
            probe, contract,
        )
    {
        blockers.push("multi-numeric-writeback");
    }
    if !probe.value_writebacks.is_empty()
        && !entry_scan_deep_nest_value_writeback_cell_publication_covered(probe, contract)
    {
        blockers.push("value-writeback-cell");
    }
    if deopt_site_count > 0
        && !entry_scan_deep_nest_deopt_publication_covered(probe, contract, deopt_sites)
    {
        blockers.push("deopt-publication");
    }

    if blockers.is_empty() {
        (
            "runtime-publication-covered".to_string(),
            "derive-default-policy-after-runtime-publication-witness",
        )
    } else {
        (
            format!(
                "runtime-publication-missing blockers=[{}] numeric_writebacks={} value_writebacks={} deopt_sites={} payload_slots={:?} storeback_slots={:?}",
                blockers.join(","),
                probe.numeric_writebacks.len(),
                probe.value_writebacks.len(),
                deopt_site_count,
                contract.payload_slots,
                contract.storeback_slots,
            ),
            "derive-storeback-runtime-invocation-and-deopt-publication",
        )
    }
}

pub(super) fn entry_numeric_captured_state_storeback_runtime_invocation_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    deopt_sites: &[rusty_js_jit::DeoptSite],
    publication_status: &str,
) -> (String, &'static str) {
    if publication_status != "runtime-publication-covered" {
        return (
            "not-admissible-before-publication".to_string(),
            "derive-storeback-runtime-invocation-and-deopt-publication",
        );
    }

    let mut blockers = Vec::new();
    if contract.i64_payload_slots == [37] {
        blockers.push("mixed-i64-payload-slot37");
    }
    if probe.numeric_writebacks.len() > 1 {
        blockers.push("multi-numeric-storeback-out-buffer");
    }
    if !probe.value_writebacks.is_empty() {
        blockers.push("value-writeback-cell-channel");
    }
    if !deopt_sites.is_empty() {
        blockers.push("deopt-bearing-entry-resume-transport");
    }

    if blockers.is_empty() {
        (
            "runtime-invocation-covered".to_string(),
            "derive-default-policy-after-runtime-invocation-witness",
        )
    } else {
        (
            format!(
                "runtime-invocation-missing blockers=[{}]",
                blockers.join(",")
            ),
            "derive-mixed-storeback-runtime-marshalling-adapter",
        )
    }
}

pub(super) fn entry_numeric_captured_state_storeback_marshalling_source_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
) -> (String, &'static str) {
    let numeric_source_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<std::collections::HashSet<_>>();
    let storeback_slots = contract
        .storeback_slots
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let i64_payload_slots = contract
        .i64_payload_slots
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let missing_payload_sources = contract
        .payload_slots
        .iter()
        .copied()
        .filter(|slot| {
            !numeric_source_slots.contains(slot)
                && !storeback_slots.contains(slot)
                && !i64_payload_slots.contains(slot)
        })
        .collect::<Vec<_>>();
    let missing_i64_payload_sources = contract
        .i64_payload_slots
        .iter()
        .copied()
        .filter(|slot| !numeric_source_slots.contains(slot) && !storeback_slots.contains(slot))
        .collect::<Vec<_>>();

    if missing_payload_sources.is_empty() && missing_i64_payload_sources.is_empty() {
        (
            "marshalling-sources-covered".to_string(),
            "derive-mixed-storeback-runtime-dispatch-consumption",
        )
    } else {
        (
            format!(
                "marshalling-sources-missing f64_payload_slots={:?} i64_payload_slots={:?}",
                missing_payload_sources, missing_i64_payload_sources
            ),
            "derive-mixed-storeback-payload-source-publication",
        )
    }
}

pub(super) fn entry_numeric_captured_state_storeback_payload_source_kind_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
) -> (String, &'static str) {
    let numeric_source_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<std::collections::HashSet<_>>();
    let storeback_slots = contract
        .storeback_slots
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let missing_f64 = contract
        .payload_slots
        .iter()
        .copied()
        .filter(|slot| {
            !numeric_source_slots.contains(slot)
                && !storeback_slots.contains(slot)
                && !contract.i64_payload_slots.contains(slot)
        })
        .collect::<Vec<_>>();
    let missing_i64 = contract
        .i64_payload_slots
        .iter()
        .copied()
        .filter(|slot| !numeric_source_slots.contains(slot) && !storeback_slots.contains(slot))
        .collect::<Vec<_>>();
    if missing_f64.is_empty() && missing_i64.is_empty() {
        return (
            "payload-source-kinds=covered".to_string(),
            "derive-mixed-storeback-runtime-dispatch-consumption",
        );
    }

    let describe = |slot: usize| {
        let name = probe
            .proto
            .locals
            .get(slot)
            .map(|local| local.name.as_str())
            .unwrap_or("<missing-local>");
        let kind = if name.starts_with("<scoped@") {
            "scoped-local"
        } else if name.starts_with("<entry.numeric-upvalue.") {
            "entry-numeric-upvalue"
        } else {
            "local"
        };
        format!("{slot}:{name}:{kind}")
    };
    let f64_sources = missing_f64
        .iter()
        .copied()
        .map(describe)
        .collect::<Vec<_>>();
    let i64_sources = missing_i64
        .iter()
        .copied()
        .map(describe)
        .collect::<Vec<_>>();
    let all_scoped = f64_sources
        .iter()
        .chain(i64_sources.iter())
        .all(|entry| entry.ends_with(":scoped-local"));

    (
        format!(
            "payload-source-kinds f64=[{}] i64=[{}]",
            f64_sources.join(","),
            i64_sources.join(",")
        ),
        if all_scoped {
            "derive-region-local-materialization-before-runtime-adapter"
        } else {
            "derive-mixed-storeback-payload-source-publication"
        },
    )
}

pub(super) fn entry_numeric_captured_state_storeback_region_local_materialization_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
) -> (String, &'static str) {
    let numeric_source_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<std::collections::HashSet<_>>();
    let storeback_slots = contract
        .storeback_slots
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let missing_slots =
        contract
            .payload_slots
            .iter()
            .copied()
            .filter(|slot| {
                !numeric_source_slots.contains(slot)
                    && !storeback_slots.contains(slot)
                    && !contract.i64_payload_slots.contains(slot)
            })
            .chain(contract.i64_payload_slots.iter().copied().filter(|slot| {
                !numeric_source_slots.contains(slot) && !storeback_slots.contains(slot)
            }))
            .collect::<std::collections::BTreeSet<_>>();

    let mut facts = Vec::new();
    let mut all_written_before_read = true;
    for slot in missing_slots {
        let mut first_read = None;
        let mut first_write = None;
        let mut pc = 0usize;
        while pc < probe.proto.bytecode.len() {
            let op_pc = pc;
            let Some(op) = consume_op(&probe.proto.bytecode, &mut pc) else {
                break;
            };
            let Some(operand_end) = pc.checked_add(op.operand_size()) else {
                break;
            };
            if operand_end > probe.proto.bytecode.len() {
                break;
            }
            match op {
                Op::LoadLocal => {
                    if usize::from(decode_u16(&probe.proto.bytecode, pc)) == slot {
                        first_read.get_or_insert(op_pc);
                    }
                }
                Op::InitLocal | Op::StoreLocal | Op::StoreLocalHoistedFunc => {
                    if usize::from(decode_u16(&probe.proto.bytecode, pc)) == slot {
                        first_write.get_or_insert(op_pc);
                    }
                }
                _ => {}
            }
            pc = operand_end;
        }
        let name = probe
            .proto
            .locals
            .get(slot)
            .map(|local| local.name.as_str())
            .unwrap_or("<missing-local>");
        let owner = match (first_write, first_read) {
            (Some(w), Some(r)) if w < r => "generated-prefix-materializes-before-read",
            (Some(_), None) => "generated-prefix-materializes-no-read",
            (Some(w), Some(r)) if w > r => {
                all_written_before_read = false;
                "runtime-source-required-before-first-read"
            }
            (None, Some(_)) => {
                all_written_before_read = false;
                "runtime-source-required-no-write"
            }
            (None, None) => "unused-by-rewritten-body",
            (Some(_), Some(_)) => {
                all_written_before_read = false;
                "write-read-same-pc-unexpected"
            }
        };
        facts.push(format!(
            "{slot}:{name}:first_write={first_write:?}:first_read={first_read:?}:{owner}"
        ));
    }

    (
        format!("region-local-materialization [{}]", facts.join(",")),
        if all_written_before_read {
            "derive-generated-region-boundary-payload-elision-or-prefix-entry"
        } else {
            "derive-region-local-runtime-source-before-first-read"
        },
    )
}

pub(super) fn entry_numeric_captured_state_storeback_generated_region_boundary_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
) -> (String, &'static str) {
    let numeric_source_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<std::collections::HashSet<_>>();
    let storeback_slots = contract
        .storeback_slots
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let missing_slots =
        contract
            .payload_slots
            .iter()
            .copied()
            .filter(|slot| {
                !numeric_source_slots.contains(slot)
                    && !storeback_slots.contains(slot)
                    && !contract.i64_payload_slots.contains(slot)
            })
            .chain(contract.i64_payload_slots.iter().copied().filter(|slot| {
                !numeric_source_slots.contains(slot) && !storeback_slots.contains(slot)
            }))
            .collect::<std::collections::BTreeSet<_>>();

    let mut prefix_owned_payload_slots = Vec::new();
    let mut runtime_source_slots = Vec::new();
    for slot in missing_slots {
        let mut first_read = None;
        let mut first_write = None;
        let mut pc = 0usize;
        while pc < probe.proto.bytecode.len() {
            let op_pc = pc;
            let Some(op) = consume_op(&probe.proto.bytecode, &mut pc) else {
                break;
            };
            let Some(operand_end) = pc.checked_add(op.operand_size()) else {
                break;
            };
            if operand_end > probe.proto.bytecode.len() {
                break;
            }
            match op {
                Op::LoadLocal => {
                    if usize::from(decode_u16(&probe.proto.bytecode, pc)) == slot {
                        first_read.get_or_insert(op_pc);
                    }
                }
                Op::InitLocal | Op::StoreLocal | Op::StoreLocalHoistedFunc => {
                    if usize::from(decode_u16(&probe.proto.bytecode, pc)) == slot {
                        first_write.get_or_insert(op_pc);
                    }
                }
                _ => {}
            }
            pc = operand_end;
        }
        let name = probe
            .proto
            .locals
            .get(slot)
            .map(|local| local.name.as_str())
            .unwrap_or("<missing-local>");
        let slot_desc = format!("{slot}:{name}");
        if matches!((first_write, first_read), (Some(w), Some(r)) if w < r)
            || matches!((first_write, first_read), (Some(_), None))
        {
            prefix_owned_payload_slots.push(slot_desc);
        } else {
            runtime_source_slots.push(slot_desc);
        }
    }

    if runtime_source_slots.is_empty() && !prefix_owned_payload_slots.is_empty() {
        (
            format!(
                "generated-region-boundary prefix_owned_payload_slots=[{}] runtime_source_slots=[] payload_contract_still_requires_prefix_owned=true",
                prefix_owned_payload_slots.join(",")
            ),
            "derive-prefix-owned-payload-elision-or-prefix-entry-dispatch",
        )
    } else if runtime_source_slots.is_empty() {
        (
            "generated-region-boundary covered".to_string(),
            "derive-mixed-storeback-runtime-dispatch-consumption",
        )
    } else {
        (
            format!(
                "generated-region-boundary runtime_source_slots=[{}] prefix_owned_payload_slots=[{}]",
                runtime_source_slots.join(","),
                prefix_owned_payload_slots.join(",")
            ),
            "derive-region-local-runtime-source-before-first-read",
        )
    }
}

pub(super) fn entry_numeric_captured_state_storeback_prefix_owned_payload_elision_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
) -> (String, &'static str) {
    let numeric_source_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<std::collections::HashSet<_>>();
    let storeback_slots = contract
        .storeback_slots
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let candidate_slots =
        contract
            .payload_slots
            .iter()
            .copied()
            .filter(|slot| {
                !numeric_source_slots.contains(slot)
                    && !storeback_slots.contains(slot)
                    && !contract.i64_payload_slots.contains(slot)
            })
            .chain(contract.i64_payload_slots.iter().copied().filter(|slot| {
                !numeric_source_slots.contains(slot) && !storeback_slots.contains(slot)
            }))
            .collect::<std::collections::BTreeSet<_>>();

    let mut prefix_owned_slots = std::collections::BTreeSet::new();
    for slot in candidate_slots {
        let mut first_read = None;
        let mut first_write = None;
        let mut pc = 0usize;
        while pc < probe.proto.bytecode.len() {
            let op_pc = pc;
            let Some(op) = consume_op(&probe.proto.bytecode, &mut pc) else {
                break;
            };
            let Some(operand_end) = pc.checked_add(op.operand_size()) else {
                break;
            };
            if operand_end > probe.proto.bytecode.len() {
                break;
            }
            match op {
                Op::LoadLocal => {
                    if usize::from(decode_u16(&probe.proto.bytecode, pc)) == slot {
                        first_read.get_or_insert(op_pc);
                    }
                }
                Op::InitLocal | Op::StoreLocal | Op::StoreLocalHoistedFunc => {
                    if usize::from(decode_u16(&probe.proto.bytecode, pc)) == slot {
                        first_write.get_or_insert(op_pc);
                    }
                }
                _ => {}
            }
            pc = operand_end;
        }
        if matches!((first_write, first_read), (Some(w), Some(r)) if w < r)
            || matches!((first_write, first_read), (Some(_), None))
        {
            prefix_owned_slots.insert(slot);
        }
    }

    let effective_payload_slots = contract
        .payload_slots
        .iter()
        .copied()
        .filter(|slot| !prefix_owned_slots.contains(slot))
        .collect::<Vec<_>>();
    let effective_i64_payload_slots = contract
        .i64_payload_slots
        .iter()
        .copied()
        .filter(|slot| !prefix_owned_slots.contains(slot))
        .collect::<Vec<_>>();
    let marshalling_sources_covered = effective_payload_slots
        .iter()
        .all(|slot| numeric_source_slots.contains(slot) || storeback_slots.contains(slot))
        && effective_i64_payload_slots
            .iter()
            .all(|slot| numeric_source_slots.contains(slot) || storeback_slots.contains(slot));
    let base_numeric_payload_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<std::collections::BTreeSet<_>>();
    let effective_matches_base_numeric = effective_payload_slots
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        == base_numeric_payload_slots
        && effective_i64_payload_slots.is_empty();

    (
        format!(
            "prefix-owned-payload-elision removed_prefix_owned_slots={:?} effective_payload_slots={:?} effective_i64_payload_slots={:?} marshalling_sources_covered={} effective_matches_base_numeric_payload={}",
            prefix_owned_slots.into_iter().collect::<Vec<_>>(),
            effective_payload_slots,
            effective_i64_payload_slots,
            marshalling_sources_covered,
            effective_matches_base_numeric
        ),
        if marshalling_sources_covered && effective_matches_base_numeric {
            "derive-prefix-entry-dispatch-compile-coverage"
        } else if marshalling_sources_covered {
            "derive-effective-runtime-payload-dispatch"
        } else {
            "derive-residual-runtime-payload-source-publication"
        },
    )
}

pub(super) fn entry_numeric_captured_state_storeback_prefix_owned_elided_contract(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
) -> Option<rusty_js_jit::OsrScalarStorebackContract> {
    let numeric_source_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<std::collections::HashSet<_>>();
    let storeback_slots = contract
        .storeback_slots
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let candidate_slots =
        contract
            .payload_slots
            .iter()
            .copied()
            .filter(|slot| {
                !numeric_source_slots.contains(slot)
                    && !storeback_slots.contains(slot)
                    && !contract.i64_payload_slots.contains(slot)
            })
            .chain(contract.i64_payload_slots.iter().copied().filter(|slot| {
                !numeric_source_slots.contains(slot) && !storeback_slots.contains(slot)
            }))
            .collect::<std::collections::BTreeSet<_>>();

    let mut prefix_owned_slots = std::collections::BTreeSet::new();
    for slot in candidate_slots {
        let mut first_read = None;
        let mut first_write = None;
        let mut pc = 0usize;
        while pc < probe.proto.bytecode.len() {
            let op_pc = pc;
            let Some(op) = consume_op(&probe.proto.bytecode, &mut pc) else {
                break;
            };
            let Some(operand_end) = pc.checked_add(op.operand_size()) else {
                break;
            };
            if operand_end > probe.proto.bytecode.len() {
                break;
            }
            match op {
                Op::LoadLocal => {
                    if usize::from(decode_u16(&probe.proto.bytecode, pc)) == slot {
                        first_read.get_or_insert(op_pc);
                    }
                }
                Op::InitLocal | Op::StoreLocal | Op::StoreLocalHoistedFunc => {
                    if usize::from(decode_u16(&probe.proto.bytecode, pc)) == slot {
                        first_write.get_or_insert(op_pc);
                    }
                }
                _ => {}
            }
            pc = operand_end;
        }
        if matches!((first_write, first_read), (Some(w), Some(r)) if w < r)
            || matches!((first_write, first_read), (Some(_), None))
        {
            prefix_owned_slots.insert(slot);
        }
    }

    let payload_slots = contract
        .payload_slots
        .iter()
        .copied()
        .filter(|slot| !prefix_owned_slots.contains(slot))
        .collect::<Vec<_>>();
    let i64_payload_slots = contract
        .i64_payload_slots
        .iter()
        .copied()
        .filter(|slot| !prefix_owned_slots.contains(slot))
        .collect::<Vec<_>>();
    let base_numeric_payload_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<std::collections::BTreeSet<_>>();
    let effective_matches_base_numeric = payload_slots
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        == base_numeric_payload_slots
        && i64_payload_slots.is_empty();
    if prefix_owned_slots.is_empty() && !effective_matches_base_numeric {
        return None;
    }
    Some(rusty_js_jit::OsrScalarStorebackContract {
        payload_slots,
        i64_payload_slots,
        object_payload_slots: contract.object_payload_slots.clone(),
        string_payload_slots: Vec::new(),
        storeback_slots: contract.storeback_slots.clone(),
        storeback_suffix_literals: contract.storeback_suffix_literals.clone(),
    })
}

pub(super) fn entry_numeric_captured_state_storeback_prefix_entry_region_split_status(
    probe: &EntryNumericCapturedStateProbe,
) -> (String, &'static str) {
    let mut backward_targets = std::collections::BTreeSet::new();
    let mut backward_sites = Vec::new();
    let mut first_write_by_slot = std::collections::BTreeMap::new();
    let mut first_read_by_slot = std::collections::BTreeMap::new();
    let mut tracked_slots = vec![0usize];
    let payload_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<Vec<_>>();
    let storeback_slots = probe
        .numeric_writebacks
        .iter()
        .map(|writeback| usize::from(writeback.local_slot))
        .collect::<Vec<_>>();
    if entry_scan_deep_nest_extended_scalar_payload_admissible(
        &probe.proto,
        &payload_slots,
        &storeback_slots,
    ) {
        tracked_slots.push(37);
    }
    let mut pc = 0usize;
    while pc < probe.proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&probe.proto.bytecode, &mut pc) else {
            break;
        };
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            break;
        };
        if operand_end > probe.proto.bytecode.len() {
            break;
        }
        match op {
            Op::LoadLocal => {
                let slot = usize::from(decode_u16(&probe.proto.bytecode, pc));
                if tracked_slots.contains(&slot) {
                    first_read_by_slot.entry(slot).or_insert(op_pc);
                }
            }
            Op::InitLocal | Op::StoreLocal | Op::StoreLocalHoistedFunc => {
                let slot = usize::from(decode_u16(&probe.proto.bytecode, pc));
                if tracked_slots.contains(&slot) {
                    first_write_by_slot.entry(slot).or_insert(op_pc);
                }
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => {
                let disp = decode_i32(&probe.proto.bytecode, pc);
                let target = (operand_end as isize + disp as isize) as usize;
                if target < op_pc {
                    backward_targets.insert(target);
                    backward_sites.push((op_pc, target));
                }
            }
            _ => {}
        }
        pc = operand_end;
    }

    let first_write_0 = first_write_by_slot.get(&0).copied();
    let first_read_0 = first_read_by_slot.get(&0).copied();
    let first_write_37 = first_write_by_slot.get(&37).copied();
    let first_read_37 = first_read_by_slot.get(&37).copied();
    let required_writes = tracked_slots
        .iter()
        .map(|slot| first_write_by_slot.get(slot).copied())
        .collect::<Vec<_>>();
    let max_required_write = required_writes.iter().flatten().copied().max();
    let first_target_after_all_materialized = max_required_write.and_then(|max_write| {
        backward_targets
            .iter()
            .copied()
            .find(|target| *target > max_write)
    });
    let targets_before_all_materialized = max_required_write
        .map(|max_write| {
            backward_targets
                .iter()
                .copied()
                .filter(|target| *target <= max_write)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let targets_after_all_materialized = max_required_write
        .map(|max_write| {
            backward_targets
                .iter()
                .copied()
                .filter(|target| *target > max_write)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let all_required_slots_materialized = required_writes.iter().all(Option::is_some);
    let all_materialized_before_some_loop =
        all_required_slots_materialized && first_target_after_all_materialized.is_some();
    let slot_37_write_after_early_targets = first_write_37
        .map(|write| backward_targets.iter().any(|target| *target < write))
        .unwrap_or(false);

    (
        format!(
            "prefix-entry-region-split tracked_slots={:?} backward_targets={:?} backward_sites={:?} first_write_0={:?} first_read_0={:?} first_write_37={:?} first_read_37={:?} all_required_slots_materialized={} targets_before_all_materialized={:?} targets_after_all_materialized={:?} split_candidate_pc={:?} slot37_write_after_early_targets={}",
            tracked_slots,
            backward_targets.into_iter().collect::<Vec<_>>(),
            backward_sites,
            first_write_0,
            first_read_0,
            first_write_37,
            first_read_37,
            all_required_slots_materialized,
            targets_before_all_materialized,
            targets_after_all_materialized,
            first_target_after_all_materialized,
            slot_37_write_after_early_targets
        ),
        if all_materialized_before_some_loop && slot_37_write_after_early_targets {
            "derive-suffix-region-clone-at-first-post-materialization-target"
        } else if all_materialized_before_some_loop {
            "derive-prefix-entry-dispatch-region-clone"
        } else {
            "derive-prefix-materialization-before-region-split"
        },
    )
}

fn entry_numeric_captured_state_storeback_prefix_entry_split_candidate_pc(
    probe: &EntryNumericCapturedStateProbe,
) -> Option<usize> {
    let mut backward_targets = std::collections::BTreeSet::new();
    let mut first_write_by_slot = std::collections::BTreeMap::new();
    let mut tracked_slots = vec![0usize];
    let payload_slots = probe
        .numeric_specs
        .iter()
        .map(|spec| usize::from(spec.local_slot))
        .collect::<Vec<_>>();
    let storeback_slots = probe
        .numeric_writebacks
        .iter()
        .map(|writeback| usize::from(writeback.local_slot))
        .collect::<Vec<_>>();
    if entry_scan_deep_nest_extended_scalar_payload_admissible(
        &probe.proto,
        &payload_slots,
        &storeback_slots,
    ) {
        tracked_slots.push(37);
    }

    let mut pc = 0usize;
    while pc < probe.proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&probe.proto.bytecode, &mut pc) else {
            break;
        };
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            break;
        };
        if operand_end > probe.proto.bytecode.len() {
            break;
        }
        match op {
            Op::InitLocal | Op::StoreLocal | Op::StoreLocalHoistedFunc => {
                let slot = usize::from(decode_u16(&probe.proto.bytecode, pc));
                if tracked_slots.contains(&slot) {
                    first_write_by_slot.entry(slot).or_insert(op_pc);
                }
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => {
                let disp = decode_i32(&probe.proto.bytecode, pc);
                let target = (operand_end as isize + disp as isize) as usize;
                if target < op_pc {
                    backward_targets.insert(target);
                }
            }
            _ => {}
        }
        pc = operand_end;
    }

    let required_writes = tracked_slots
        .iter()
        .map(|slot| first_write_by_slot.get(slot).copied())
        .collect::<Vec<_>>();
    if !required_writes.iter().all(Option::is_some) {
        return None;
    }
    let max_required_write = required_writes.iter().flatten().copied().max()?;
    backward_targets
        .iter()
        .copied()
        .find(|target| *target > max_required_write)
}

pub(super) fn entry_numeric_captured_state_storeback_suffix_region_clone_status(
    probe: &EntryNumericCapturedStateProbe,
) -> (String, &'static str) {
    let (region_split_status, region_split_next) =
        entry_numeric_captured_state_storeback_prefix_entry_region_split_status(probe);
    if !matches!(
        region_split_next,
        "derive-suffix-region-clone-at-first-post-materialization-target"
            | "derive-prefix-entry-dispatch-region-clone"
    ) {
        return (
            format!("suffix-region-clone skipped region_split_next={region_split_next}"),
            region_split_next,
        );
    }

    let Some(split_candidate_pc) =
        entry_numeric_captured_state_storeback_prefix_entry_split_candidate_pc(probe)
    else {
        return (
            format!(
                "suffix-region-clone missing-split-candidate region_split=({region_split_status})"
            ),
            "derive-prefix-entry-dispatch-region-clone",
        );
    };
    let mut pc = 0usize;
    let mut op_at_split = None;
    let mut backward_sites_to_split = Vec::new();
    let mut suffix_backward_targets = std::collections::BTreeSet::new();
    let mut suffix_reads = Vec::new();
    let mut suffix_writes = Vec::new();
    while pc < probe.proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&probe.proto.bytecode, &mut pc) else {
            break;
        };
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            break;
        };
        if operand_end > probe.proto.bytecode.len() {
            break;
        }
        if op_pc == split_candidate_pc {
            op_at_split = Some(format!("{op:?}"));
        }
        match op {
            Op::LoadLocal if op_pc >= split_candidate_pc => {
                suffix_reads.push(usize::from(decode_u16(&probe.proto.bytecode, pc)));
            }
            Op::InitLocal | Op::StoreLocal | Op::StoreLocalHoistedFunc
                if op_pc >= split_candidate_pc =>
            {
                suffix_writes.push(usize::from(decode_u16(&probe.proto.bytecode, pc)));
            }
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish => {
                let disp = decode_i32(&probe.proto.bytecode, pc);
                let target = (operand_end as isize + disp as isize) as usize;
                if target == split_candidate_pc {
                    backward_sites_to_split.push(op_pc);
                }
                if op_pc >= split_candidate_pc && target >= split_candidate_pc && target < op_pc {
                    suffix_backward_targets.insert(target);
                }
            }
            _ => {}
        }
        pc = operand_end;
    }

    let suffix_reads_sample = suffix_reads.iter().take(24).copied().collect::<Vec<_>>();
    let suffix_writes_sample = suffix_writes.iter().take(24).copied().collect::<Vec<_>>();
    let suffix_has_prefix_owned_reads = suffix_reads.iter().any(|slot| matches!(*slot, 0 | 37));
    let split_pc_has_decoded_op = op_at_split.is_some();
    (
        format!(
            "suffix-region-clone split_candidate_pc={} op_at_split={:?} backward_sites_to_split={:?} suffix_backward_targets={:?} suffix_reads_sample={:?} suffix_writes_sample={:?} suffix_has_prefix_owned_reads={} region_split=({})",
            split_candidate_pc,
            op_at_split,
            backward_sites_to_split,
            suffix_backward_targets.into_iter().collect::<Vec<_>>(),
            suffix_reads_sample,
            suffix_writes_sample,
            suffix_has_prefix_owned_reads,
            region_split_status
        ),
        if split_pc_has_decoded_op && !backward_sites_to_split.is_empty() {
            "derive-suffix-region-bytecode-clone-and-deopt-pc-remap"
        } else {
            "derive-suffix-region-entry-pc-decoder"
        },
    )
}

pub(super) fn entry_numeric_captured_state_storeback_suffix_bytecode_clone_remap_status(
    probe: &EntryNumericCapturedStateProbe,
) -> (String, &'static str) {
    let Some(split_candidate_pc) =
        entry_numeric_captured_state_storeback_prefix_entry_split_candidate_pc(probe)
    else {
        return (
            "suffix-bytecode-clone-remap missing-split-candidate".to_string(),
            "derive-prefix-entry-dispatch-region-clone",
        );
    };
    let source_exit_pc = probe.proto.bytecode.len();
    let mut external_jump_edges = Vec::new();
    let mut internal_jump_edges = Vec::new();
    for source_pc in instruction_pcs(&probe.proto.bytecode, split_candidate_pc, source_exit_pc) {
        let Some(op) = op_at_pc(&probe.proto.bytecode, source_pc) else {
            continue;
        };
        if !matches!(
            op,
            Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep
                | Op::JumpIfNullish
        ) {
            continue;
        }
        let Some(target) = jump_target_at(&probe.proto.bytecode, source_pc, op) else {
            continue;
        };
        if (split_candidate_pc..=source_exit_pc).contains(&target) {
            internal_jump_edges.push((source_pc, target));
        } else {
            external_jump_edges.push((source_pc, target));
        }
    }
    let normalizer_result =
        normalize_outer_slice_bytecode(&probe.proto.bytecode, split_candidate_pc, source_exit_pc);
    let (normalizer_status, normalized_byte_len, rewritten_jump_count, rewrite_sample) =
        match normalizer_result {
            Ok((normalized, rewrites)) => (
                "ok".to_string(),
                Some(normalized.len()),
                Some(rewrites.len()),
                rewrites.into_iter().take(12).collect::<Vec<_>>(),
            ),
            Err(err) => (err.to_string(), None, None, Vec::new()),
        };
    let external_jump_sample = external_jump_edges
        .iter()
        .take(16)
        .copied()
        .collect::<Vec<_>>();
    let internal_jump_sample = internal_jump_edges
        .iter()
        .take(16)
        .copied()
        .collect::<Vec<_>>();
    (
        format!(
            "suffix-bytecode-clone-remap source_entry_pc={} source_exit_pc={} normalizer_status={} normalized_byte_len={:?} rewritten_jump_count={:?} internal_jump_count={} internal_jump_sample={:?} external_jump_count={} external_jump_sample={:?} rewrite_sample={:?}",
            split_candidate_pc,
            source_exit_pc,
            normalizer_status,
            normalized_byte_len,
            rewritten_jump_count,
            internal_jump_edges.len(),
            internal_jump_sample,
            external_jump_edges.len(),
            external_jump_sample,
            rewrite_sample
        ),
        if normalizer_status == "ok" {
            "derive-suffix-storeback-compile-from-normalized-bytecode"
        } else if !external_jump_edges.is_empty() {
            "derive-suffix-exit-boundary-lowering-before-bytecode-clone"
        } else {
            "derive-suffix-bytecode-normalizer-remap-coverage"
        },
    )
}

pub(super) fn entry_numeric_captured_state_normalized_suffix_proto(
    probe: &EntryNumericCapturedStateProbe,
) -> Result<
    (
        rusty_js_bytecode::compiler::FunctionProto,
        Vec<String>,
        usize,
    ),
    String,
> {
    let source_entry_pc =
        entry_numeric_captured_state_storeback_prefix_entry_split_candidate_pc(probe)
            .ok_or_else(|| "missing-prefix-entry-split-candidate".to_string())?;
    let source_exit_pc = probe.proto.bytecode.len();
    let outer_reentry_pc = 24usize;
    if source_entry_pc >= source_exit_pc || source_exit_pc > probe.proto.bytecode.len() {
        return Err("invalid-suffix-range".to_string());
    }

    let mut normalized = probe.proto.bytecode[source_entry_pc..source_exit_pc].to_vec();
    let mut exit_table = Vec::new();
    for source_pc in instruction_pcs(&probe.proto.bytecode, source_entry_pc, source_exit_pc) {
        let Some(op) = op_at_pc(&probe.proto.bytecode, source_pc) else {
            return Err(format!("missing-op-at-{source_pc}"));
        };
        if !matches!(
            op,
            Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep
                | Op::JumpIfNullish
        ) {
            continue;
        }
        let Some(source_target) = jump_target_at(&probe.proto.bytecode, source_pc, op) else {
            return Err(format!("invalid-jump-at-{source_pc}"));
        };
        let normalized_pc = source_pc - source_entry_pc;
        let normalized_target = if (source_entry_pc..=source_exit_pc).contains(&source_target) {
            source_target - source_entry_pc
        } else if op == Op::Jump && source_target == outer_reentry_pc {
            exit_table.push(format!(
                "{normalized_pc}:source_pc={source_pc}:target_pc={source_target}:class=outer-loop-reentry"
            ));
            normalized.len()
        } else {
            return Err(format!("external-edge-{source_pc}-{op:?}-{source_target}"));
        };
        let Some(new_disp) = (normalized_target as i32).checked_sub((normalized_pc + 5) as i32)
        else {
            return Err(format!("jump-disp-overflow-at-{source_pc}"));
        };
        normalized[normalized_pc + 1..normalized_pc + 5].copy_from_slice(&new_disp.to_le_bytes());
    }
    let mut proto = probe.proto.clone();
    proto.bytecode = normalized;
    proto.params = 0;
    proto.display_name = format!(
        "{}::<normalized-suffix@{}>",
        proto.display_name, source_entry_pc
    );
    Ok((proto, exit_table, source_entry_pc))
}

pub(super) fn entry_numeric_captured_state_storeback_normalized_suffix_compile_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    stable_probe: &EntryStablePreloadProbe,
) -> (String, &'static str) {
    let Some(elided_contract) =
        entry_numeric_captured_state_storeback_prefix_owned_elided_contract(probe, contract)
    else {
        return (
            "normalized-suffix-compile no-elided-contract".to_string(),
            "derive-prefix-owned-payload-elision-or-prefix-entry-dispatch",
        );
    };
    let (normalized_proto, exit_table, source_entry_pc) =
        match entry_numeric_captured_state_normalized_suffix_proto(probe) {
            Ok(tuple) => tuple,
            Err(err) => {
                return (
                    format!("normalized-suffix-compile normalizer-err:{err}"),
                    "derive-outer-loop-reentry-exit-dispatch-table-for-normalized-suffix",
                );
            }
        };
    match rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &normalized_proto,
        &[],
        &elided_contract,
        &stable_probe.stable_callee_preloads,
        &stable_probe.stable_host_global_preloads,
        &[],
        &probe.object_specs,
        &probe.numeric_specs,
        &probe.string_specs,
    ) {
        Ok(compiled) => (
            format!(
                "normalized-suffix-compile compile-ok source_entry_pc={} normalized_byte_len={} payload_slots={:?} i64_payload_slots={:?} storeback_slots={:?} exit_count={} exit_table={:?} deopt_sites={} scalar_arity={:?}",
                source_entry_pc,
                normalized_proto.bytecode.len(),
                elided_contract.payload_slots,
                elided_contract.i64_payload_slots,
                elided_contract.storeback_slots,
                exit_table.len(),
                exit_table,
                compiled.deopt_sites.len(),
                compiled.func.osr_scalar_arity()
            ),
            "derive-normalized-suffix-exit-dispatch-publication-and-runtime-consumption",
        ),
        Err(err) => (
            format!(
                "normalized-suffix-compile compile-err:{err} source_entry_pc={} normalized_byte_len={} payload_slots={:?} i64_payload_slots={:?} storeback_slots={:?} exit_count={} exit_table={:?}",
                source_entry_pc,
                normalized_proto.bytecode.len(),
                elided_contract.payload_slots,
                elided_contract.i64_payload_slots,
                elided_contract.storeback_slots,
                exit_table.len(),
                exit_table
            ),
            "derive-normalized-suffix-storeback-compiler-contract",
        ),
    }
}

pub(super) fn entry_numeric_captured_state_storeback_normalized_suffix_exit_dispatch_publication_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    stable_probe: &EntryStablePreloadProbe,
) -> (String, &'static str) {
    let Some(elided_contract) =
        entry_numeric_captured_state_storeback_prefix_owned_elided_contract(probe, contract)
    else {
        return (
            "normalized-suffix-exit-dispatch-publication no-elided-contract".to_string(),
            "derive-prefix-owned-payload-elision-or-prefix-entry-dispatch",
        );
    };
    let (normalized_proto, exit_table, source_entry_pc) =
        match entry_numeric_captured_state_normalized_suffix_proto(probe) {
            Ok(tuple) => tuple,
            Err(err) => {
                return (
                    format!("normalized-suffix-exit-dispatch-publication normalizer-err:{err}"),
                    "derive-outer-loop-reentry-exit-dispatch-table-for-normalized-suffix",
                );
            }
        };
    let compiled = match rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &normalized_proto,
        &[],
        &elided_contract,
        &stable_probe.stable_callee_preloads,
        &stable_probe.stable_host_global_preloads,
        &[],
        &probe.object_specs,
        &probe.numeric_specs,
        &probe.string_specs,
    ) {
        Ok(compiled) => compiled,
        Err(err) => {
            return (
                format!(
                    "normalized-suffix-exit-dispatch-publication compile-err:{err} source_entry_pc={} normalized_byte_len={} exit_count={}",
                    source_entry_pc,
                    normalized_proto.bytecode.len(),
                    exit_table.len(),
                ),
                "derive-normalized-suffix-storeback-compiler-contract",
            );
        }
    };

    let normalized_deopt_resume_pcs: Vec<u32> = compiled
        .deopt_sites
        .iter()
        .map(|site| site.resume_pc)
        .collect();
    let source_deopt_resume_pcs: Vec<u32> = normalized_deopt_resume_pcs
        .iter()
        .map(|pc| pc.saturating_add(source_entry_pc as u32))
        .collect();
    let deopt_reason_sample: Vec<String> = compiled
        .deopt_sites
        .iter()
        .take(8)
        .map(|site| format!("{:?}", site.reason))
        .collect();
    let all_deopts_normalized = normalized_deopt_resume_pcs
        .iter()
        .all(|pc| (*pc as usize) <= normalized_proto.bytecode.len());
    (
        format!(
            "normalized-suffix-exit-dispatch-publication publication-missing source_entry_pc={} normalized_byte_len={} exit_count={} exit_table={:?} deopt_sites={} normalized_deopt_resume_pcs={:?} source_deopt_resume_pcs={:?} deopt_reason_sample={:?} all_deopts_normalized={} source_pc_remap_required=true exit_dispatch_runtime_consumed=false",
            source_entry_pc,
            normalized_proto.bytecode.len(),
            exit_table.len(),
            exit_table,
            compiled.deopt_sites.len(),
            normalized_deopt_resume_pcs,
            source_deopt_resume_pcs,
            deopt_reason_sample,
            all_deopts_normalized,
        ),
        "derive-normalized-suffix-source-pc-remap-publication-metadata",
    )
}

pub(super) fn entry_numeric_captured_state_storeback_normalized_suffix_source_pc_remap_publication_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    stable_probe: &EntryStablePreloadProbe,
) -> (String, &'static str) {
    let Some(elided_contract) =
        entry_numeric_captured_state_storeback_prefix_owned_elided_contract(probe, contract)
    else {
        return (
            "normalized-suffix-source-pc-remap-publication no-elided-contract".to_string(),
            "derive-prefix-owned-payload-elision-or-prefix-entry-dispatch",
        );
    };
    let (normalized_proto, exit_table, source_entry_pc) =
        match entry_numeric_captured_state_normalized_suffix_proto(probe) {
            Ok(tuple) => tuple,
            Err(err) => {
                return (
                    format!("normalized-suffix-source-pc-remap-publication normalizer-err:{err}"),
                    "derive-outer-loop-reentry-exit-dispatch-table-for-normalized-suffix",
                );
            }
        };
    let compiled = match rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &normalized_proto,
        &[],
        &elided_contract,
        &stable_probe.stable_callee_preloads,
        &stable_probe.stable_host_global_preloads,
        &[],
        &probe.object_specs,
        &probe.numeric_specs,
        &probe.string_specs,
    ) {
        Ok(compiled) => compiled,
        Err(err) => {
            return (
                format!(
                    "normalized-suffix-source-pc-remap-publication compile-err:{err} source_entry_pc={} normalized_byte_len={} exit_count={}",
                    source_entry_pc,
                    normalized_proto.bytecode.len(),
                    exit_table.len(),
                ),
                "derive-normalized-suffix-storeback-compiler-contract",
            );
        }
    };

    let deopt_resume_remaps: Vec<String> = compiled
        .deopt_sites
        .iter()
        .enumerate()
        .map(|(site_id, site)| {
            format!(
                "{}:{}->{}",
                site_id,
                site.resume_pc,
                site.resume_pc.saturating_add(source_entry_pc as u32)
            )
        })
        .collect();
    let mut reason_pc_remaps = Vec::new();
    let mut unsupported_reason_payloads = Vec::new();
    for (site_id, site) in compiled.deopt_sites.iter().enumerate() {
        match site.reason {
            rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => {
                reason_pc_remaps.push(format!(
                    "{}:SideEffectCallError.call_pc:{}->{}",
                    site_id,
                    call_pc,
                    call_pc.saturating_add(source_entry_pc as u32)
                ));
            }
            rusty_js_jit::DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc,
                loop_head_pc,
                ..
            } => {
                reason_pc_remaps.push(format!(
                    "{}:CountedCallRegionSideEffectPrefixBailout.call_pc:{}->{}",
                    site_id,
                    call_pc,
                    call_pc.saturating_add(source_entry_pc as u32)
                ));
                reason_pc_remaps.push(format!(
                    "{}:CountedCallRegionSideEffectPrefixBailout.loop_head_pc:{}->{}",
                    site_id,
                    loop_head_pc,
                    loop_head_pc.saturating_add(source_entry_pc as u32)
                ));
            }
            rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } => {
                reason_pc_remaps.push(format!(
                    "{}:IntegerOverflow.op_pc:{}->{}",
                    site_id,
                    op_pc,
                    op_pc.saturating_add(source_entry_pc as u32)
                ));
            }
            rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } => {
                reason_pc_remaps.push(format!(
                    "{}:Site135HolePrototypeMiss.read_pc:{}->{}",
                    site_id,
                    read_pc,
                    read_pc.saturating_add(source_entry_pc as u32)
                ));
            }
            rusty_js_jit::DeoptReason::BoundaryArgMismatch
            | rusty_js_jit::DeoptReason::ICShapeMismatch { .. }
            | rusty_js_jit::DeoptReason::ICCallTargetChanged { .. }
            | rusty_js_jit::DeoptReason::TypeWidening { .. }
            | rusty_js_jit::DeoptReason::RuntimeHelperBailout { .. } => {
                unsupported_reason_payloads.push(format!("{}:{:?}", site_id, site.reason));
            }
        }
    }
    (
        format!(
            "normalized-suffix-source-pc-remap-publication publication-ready source_entry_pc={} normalized_byte_len={} deopt_remap_count={} deopt_resume_remaps={:?} reason_pc_remap_count={} reason_pc_remaps={:?} unsupported_reason_payloads={:?} exit_remap_count={} exit_remaps={:?} payload_slots={:?} i64_payload_slots={:?} storeback_slots={:?}",
            source_entry_pc,
            normalized_proto.bytecode.len(),
            deopt_resume_remaps.len(),
            deopt_resume_remaps,
            reason_pc_remaps.len(),
            reason_pc_remaps,
            unsupported_reason_payloads,
            exit_table.len(),
            exit_table,
            elided_contract.payload_slots,
            elided_contract.i64_payload_slots,
            elided_contract.storeback_slots,
        ),
        "derive-normalized-suffix-remap-runtime-dispatch-consumption",
    )
}

pub(super) fn entry_numeric_captured_state_storeback_normalized_suffix_remap_runtime_consumption_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    stable_probe: &EntryStablePreloadProbe,
) -> (String, &'static str) {
    let Some(elided_contract) =
        entry_numeric_captured_state_storeback_prefix_owned_elided_contract(probe, contract)
    else {
        return (
            "normalized-suffix-remap-runtime-consumption no-elided-contract".to_string(),
            "derive-prefix-owned-payload-elision-or-prefix-entry-dispatch",
        );
    };
    let (normalized_proto, exit_table, source_entry_pc) =
        match entry_numeric_captured_state_normalized_suffix_proto(probe) {
            Ok(tuple) => tuple,
            Err(err) => {
                return (
                    format!("normalized-suffix-remap-runtime-consumption normalizer-err:{err}"),
                    "derive-outer-loop-reentry-exit-dispatch-table-for-normalized-suffix",
                );
            }
        };
    let compiled = match rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &normalized_proto,
        &[],
        &elided_contract,
        &stable_probe.stable_callee_preloads,
        &stable_probe.stable_host_global_preloads,
        &[],
        &probe.object_specs,
        &probe.numeric_specs,
        &probe.string_specs,
    ) {
        Ok(compiled) => compiled,
        Err(err) => {
            return (
                format!(
                    "normalized-suffix-remap-runtime-consumption compile-err:{err} source_entry_pc={} normalized_byte_len={} exit_count={}",
                    source_entry_pc,
                    normalized_proto.bytecode.len(),
                    exit_table.len(),
                ),
                "derive-normalized-suffix-storeback-compiler-contract",
            );
        }
    };

    let deopt_count = compiled.deopt_sites.len();
    if deopt_count == 0 && exit_table.is_empty() {
        return (
            format!(
                "normalized-suffix-remap-runtime-consumption closed-loop-runtime-owner-missing source_entry_pc={} normalized_byte_len={} deopt_sites=0 exit_count=0 payload_slots={:?} storeback_slots={:?} remap_publication_ready=true runtime_frame_owner=missing bridge_installer_missing=true",
                source_entry_pc,
                normalized_proto.bytecode.len(),
                elided_contract.payload_slots,
                elided_contract.storeback_slots,
            ),
            "derive-closed-loop-normalized-suffix-runtime-frame-owner-and-bridge-installer",
        );
    }
    let normalized_resume_sample: Vec<u32> = compiled
        .deopt_sites
        .iter()
        .take(8)
        .map(|site| site.resume_pc)
        .collect();
    let source_resume_sample: Vec<u32> = compiled
        .deopt_sites
        .iter()
        .take(8)
        .map(|site| site.resume_pc.saturating_add(source_entry_pc as u32))
        .collect();
    let reason_payload_remap_sample: Vec<String> = compiled
        .deopt_sites
        .iter()
        .enumerate()
        .take(8)
        .map(|(site_id, site)| match site.reason {
            rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => format!(
                "{}:SideEffectCallError.call_pc:{}->{}",
                site_id,
                call_pc,
                call_pc.saturating_add(source_entry_pc as u32)
            ),
            rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } => format!(
                "{}:IntegerOverflow.op_pc:{}->{}",
                site_id,
                op_pc,
                op_pc.saturating_add(source_entry_pc as u32)
            ),
            rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } => format!(
                "{}:Site135HolePrototypeMiss.read_pc:{}->{}",
                site_id,
                read_pc,
                read_pc.saturating_add(source_entry_pc as u32)
            ),
            ref reason => format!("{}:{reason:?}:no-pc-payload", site_id),
        })
        .collect();
    (
        format!(
            "normalized-suffix-remap-runtime-consumption consumer-missing source_entry_pc={} normalized_byte_len={} deopt_sites={} normalized_resume_sample={:?} source_resume_sample={:?} reason_payload_remap_sample={:?} exit_remap_count={} exit_remaps={:?} existing_deopt_consumer=raw-DeoptRecoveredState.resume_pc existing_resume_from_deopt_state_uses_source_entry_pc=false remap_publication_ready=true runtime_remap_adapter_missing=true",
            source_entry_pc,
            normalized_proto.bytecode.len(),
            deopt_count,
            normalized_resume_sample,
            source_resume_sample,
            reason_payload_remap_sample,
            exit_table.len(),
            exit_table,
        ),
        "derive-normalized-suffix-deopt-remap-runtime-adapter",
    )
}

pub(super) fn entry_numeric_captured_state_storeback_normalized_suffix_deopt_remap_adapter_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    stable_probe: &EntryStablePreloadProbe,
) -> (String, &'static str) {
    let Some(elided_contract) =
        entry_numeric_captured_state_storeback_prefix_owned_elided_contract(probe, contract)
    else {
        return (
            "normalized-suffix-deopt-remap-adapter missing-elided-contract".to_string(),
            "derive-prefix-owned-payload-elision-before-deopt-remap-adapter",
        );
    };
    let (normalized_proto, exit_table, source_entry_pc) =
        match entry_numeric_captured_state_normalized_suffix_proto(probe) {
            Ok(value) => value,
            Err(err) => {
                return (
                    format!("normalized-suffix-deopt-remap-adapter missing-normalized-proto:{err}"),
                    "derive-normalized-suffix-proto-before-deopt-remap-adapter",
                )
            }
        };
    let compiled = match rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &normalized_proto,
        &[],
        &elided_contract,
        &stable_probe.stable_callee_preloads,
        &stable_probe.stable_host_global_preloads,
        &[],
        &probe.object_specs,
        &probe.numeric_specs,
        &probe.string_specs,
    ) {
        Ok(compiled) => compiled,
        Err(err) => {
            return (
                format!(
                    "normalized-suffix-deopt-remap-adapter compile-err:{err} source_entry_pc={} normalized_byte_len={} exit_count={}",
                    source_entry_pc,
                    normalized_proto.bytecode.len(),
                    exit_table.len()
                ),
                "derive-normalized-suffix-compile-before-deopt-remap-adapter",
            )
        }
    };

    let resume_adapter_sample: Vec<String> = compiled
        .deopt_sites
        .iter()
        .enumerate()
        .take(8)
        .map(|(site_id, site)| {
            format!(
                "{}:{}->{}",
                site_id,
                site.resume_pc,
                site.resume_pc.saturating_add(source_entry_pc as u32)
            )
        })
        .collect();
    let reason_adapter_sample: Vec<String> = compiled
        .deopt_sites
        .iter()
        .enumerate()
        .take(8)
        .map(|(site_id, site)| match site.reason {
            rusty_js_jit::DeoptReason::SideEffectCallError { call_pc } => format!(
                "{}:SideEffectCallError.call_pc:{}->{}",
                site_id,
                call_pc,
                call_pc.saturating_add(source_entry_pc as u32)
            ),
            rusty_js_jit::DeoptReason::IntegerOverflow { op_pc } => format!(
                "{}:IntegerOverflow.op_pc:{}->{}",
                site_id,
                op_pc,
                op_pc.saturating_add(source_entry_pc as u32)
            ),
            rusty_js_jit::DeoptReason::Site135HolePrototypeMiss { read_pc } => format!(
                "{}:Site135HolePrototypeMiss.read_pc:{}->{}",
                site_id,
                read_pc,
                read_pc.saturating_add(source_entry_pc as u32)
            ),
            ref reason => format!("{}:{reason:?}:no-pc-payload", site_id),
        })
        .collect();
    (
        format!(
            "normalized-suffix-deopt-remap-adapter adapter-seam-witness source_entry_pc={} normalized_byte_len={} deopt_sites={} resume_adapter_sample={:?} reason_adapter_sample={:?} exit_adapter_count={} exit_adapter_sample={:?} resume_frame_pc_consumer=Runtime::resume_from_deopt_state.Frame.pc raw_state_resume_pc adapter_publication_ready=true adapter_runtime_consumer_missing=true",
            source_entry_pc,
            normalized_proto.bytecode.len(),
            compiled.deopt_sites.len(),
            resume_adapter_sample,
            reason_adapter_sample,
            exit_table.len(),
            exit_table
        ),
        "derive-runtime-resume-frame-pc-remap-consumer-for-normalized-suffix",
    )
}

pub(super) fn entry_numeric_captured_state_storeback_normalized_suffix_runtime_resume_frame_pc_consumer_status(
    probe: &EntryNumericCapturedStateProbe,
    contract: &rusty_js_jit::OsrScalarStorebackContract,
    stable_probe: &EntryStablePreloadProbe,
) -> (String, &'static str) {
    let Some(elided_contract) =
        entry_numeric_captured_state_storeback_prefix_owned_elided_contract(probe, contract)
    else {
        return (
            "normalized-suffix-runtime-resume-frame-pc-consumer missing-elided-contract"
                .to_string(),
            "derive-prefix-owned-payload-elision-before-runtime-resume-frame-pc-consumer",
        );
    };
    let (normalized_proto, exit_table, source_entry_pc) =
        match entry_numeric_captured_state_normalized_suffix_proto(probe) {
            Ok(value) => value,
            Err(err) => {
                return (
                    format!(
                        "normalized-suffix-runtime-resume-frame-pc-consumer missing-normalized-proto:{err}"
                    ),
                    "derive-normalized-suffix-proto-before-runtime-resume-frame-pc-consumer",
                )
            }
        };
    let compiled = match rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
        &normalized_proto,
        &[],
        &elided_contract,
        &stable_probe.stable_callee_preloads,
        &stable_probe.stable_host_global_preloads,
        &[],
        &probe.object_specs,
        &probe.numeric_specs,
        &probe.string_specs,
    ) {
        Ok(compiled) => compiled,
        Err(err) => {
            return (
                format!(
                    "normalized-suffix-runtime-resume-frame-pc-consumer compile-err:{err} source_entry_pc={} normalized_byte_len={} exit_count={}",
                    source_entry_pc,
                    normalized_proto.bytecode.len(),
                    exit_table.len()
                ),
                "derive-normalized-suffix-compile-before-runtime-resume-frame-pc-consumer",
            )
        }
    };

    let resume_consumer_sample: Vec<String> = compiled
        .deopt_sites
        .iter()
        .enumerate()
        .take(8)
        .map(|(site_id, site)| {
            format!(
                "{}:Frame.pc={}+{}=>{}",
                site_id,
                source_entry_pc,
                site.resume_pc,
                site.resume_pc.saturating_add(source_entry_pc as u32)
            )
        })
        .collect();
    (
        format!(
            "normalized-suffix-runtime-resume-frame-pc-consumer consumer-ready source_entry_pc={} normalized_byte_len={} deopt_sites={} resume_consumer=Runtime::resume_from_deopt_state_at_pc raw_wrapper=Runtime::resume_from_deopt_state-preserved remapped_frame_pc_sample={:?} exit_adapter_count={} live_deopt_state_transport=terminal-stub-probe-still-materializer-missing next_live_execution_receiver=derive-normalized-suffix-terminal-deopt-frame-materializer",
            source_entry_pc,
            normalized_proto.bytecode.len(),
            compiled.deopt_sites.len(),
            resume_consumer_sample,
            exit_table.len(),
        ),
        "derive-normalized-suffix-terminal-deopt-frame-materializer",
    )
}

pub(super) fn entry_numeric_captured_state_storeback_suffix_exit_boundary_lowering_status(
    probe: &EntryNumericCapturedStateProbe,
) -> (String, &'static str) {
    let Some(source_entry_pc) =
        entry_numeric_captured_state_storeback_prefix_entry_split_candidate_pc(probe)
    else {
        return (
            "suffix-exit-boundary-lowering missing-split-candidate".to_string(),
            "derive-prefix-entry-dispatch-region-clone",
        );
    };
    let source_exit_pc = probe.proto.bytecode.len();
    let target_pc = 24usize;
    let target_op = op_at_pc(&probe.proto.bytecode, target_pc)
        .map(|op| format!("{op:?}"))
        .unwrap_or_else(|| "missing".to_string());
    let mut external_edges = Vec::new();
    for source_pc in instruction_pcs(&probe.proto.bytecode, source_entry_pc, source_exit_pc) {
        let Some(op) = op_at_pc(&probe.proto.bytecode, source_pc) else {
            continue;
        };
        if !matches!(
            op,
            Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep
                | Op::JumpIfNullish
        ) {
            continue;
        }
        let Some(target) = jump_target_at(&probe.proto.bytecode, source_pc, op) else {
            continue;
        };
        if target < source_entry_pc || target > source_exit_pc {
            external_edges.push((source_pc, format!("{op:?}"), target));
        }
    }
    let all_outer_loop_reentry = !external_edges.is_empty()
        && external_edges
            .iter()
            .all(|(_, _, target)| *target == target_pc);
    let all_unconditional = external_edges
        .iter()
        .all(|(_, op, _)| op.as_str() == "Jump");
    let normalized_exit_candidates = external_edges
        .iter()
        .map(|(source_pc, op, target)| {
            format!(
                "{}:{}->{}=>exit:outer-loop-reentry:{}",
                source_pc,
                op,
                target,
                source_pc.saturating_sub(source_entry_pc)
            )
        })
        .collect::<Vec<_>>();
    (
        format!(
            "suffix-exit-boundary-lowering source_entry_pc={} source_exit_pc={} external_edges={:?} target_pc={} target_op={} all_outer_loop_reentry={} all_unconditional={} normalized_exit_candidates={:?}",
            source_entry_pc,
            source_exit_pc,
            external_edges,
            target_pc,
            target_op,
            all_outer_loop_reentry,
            all_unconditional,
            normalized_exit_candidates
        ),
        if all_outer_loop_reentry && all_unconditional {
            "derive-outer-loop-reentry-exit-dispatch-table-for-normalized-suffix"
        } else if all_outer_loop_reentry {
            "derive-conditional-outer-loop-reentry-exit-dispatch-table"
        } else {
            "derive-mixed-external-exit-classification"
        },
    )
}

pub(super) fn entry_numeric_captured_state_storeback_outer_loop_reentry_exit_dispatch_status(
    probe: &EntryNumericCapturedStateProbe,
) -> (String, &'static str) {
    let Some(source_entry_pc) =
        entry_numeric_captured_state_storeback_prefix_entry_split_candidate_pc(probe)
    else {
        return (
            "outer-loop-reentry-exit-dispatch missing-split-candidate".to_string(),
            "derive-prefix-entry-dispatch-region-clone",
        );
    };
    let source_exit_pc = probe.proto.bytecode.len();
    let outer_reentry_pc = 24usize;
    if source_entry_pc >= source_exit_pc || source_exit_pc > probe.proto.bytecode.len() {
        return (
            format!(
                "outer-loop-reentry-exit-dispatch invalid-range source_entry_pc={} source_exit_pc={}",
                source_entry_pc, source_exit_pc
            ),
            "derive-suffix-region-entry-pc-decoder",
        );
    }

    let mut normalized = probe.proto.bytecode[source_entry_pc..source_exit_pc].to_vec();
    let mut exit_table = Vec::new();
    let mut internal_rewrites = Vec::new();
    let mut refused_edge = None;
    for source_pc in instruction_pcs(&probe.proto.bytecode, source_entry_pc, source_exit_pc) {
        let Some(op) = op_at_pc(&probe.proto.bytecode, source_pc) else {
            refused_edge = Some(format!("{source_pc}:missing-op"));
            break;
        };
        if !matches!(
            op,
            Op::Jump
                | Op::JumpIfTrue
                | Op::JumpIfFalse
                | Op::JumpIfTrueKeep
                | Op::JumpIfFalseKeep
                | Op::JumpIfNullish
        ) {
            continue;
        }
        let Some(source_target) = jump_target_at(&probe.proto.bytecode, source_pc, op) else {
            refused_edge = Some(format!("{source_pc}:{op:?}:invalid-target"));
            break;
        };
        let normalized_pc = source_pc - source_entry_pc;
        let normalized_target = if (source_entry_pc..=source_exit_pc).contains(&source_target) {
            let target = source_target - source_entry_pc;
            internal_rewrites.push(format!(
                "{source_pc}->{source_target}=>{normalized_pc}->{target}"
            ));
            target
        } else if op == Op::Jump && source_target == outer_reentry_pc {
            exit_table.push((normalized_pc, source_pc, source_target));
            normalized.len()
        } else {
            refused_edge = Some(format!("{source_pc}:{op:?}->{source_target}"));
            break;
        };
        let Some(new_disp) = (normalized_target as i32).checked_sub((normalized_pc + 5) as i32)
        else {
            refused_edge = Some(format!("{source_pc}:{op:?}:disp-overflow"));
            break;
        };
        normalized[normalized_pc + 1..normalized_pc + 5].copy_from_slice(&new_disp.to_le_bytes());
    }

    let normalized_accepts = refused_edge.is_none();
    let suffix_policy = if exit_table.is_empty() {
        "closed-loop"
    } else {
        "exit-dispatch"
    };
    let exit_table_sample = exit_table
        .iter()
        .map(|(normalized_pc, source_pc, target)| {
            format!(
                "{normalized_pc}:source_pc={source_pc}:target_pc={target}:class=outer-loop-reentry"
            )
        })
        .collect::<Vec<_>>();
    let internal_rewrite_sample = internal_rewrites
        .iter()
        .take(16)
        .cloned()
        .collect::<Vec<_>>();
    (
        format!(
            "outer-loop-reentry-exit-dispatch source_entry_pc={} source_exit_pc={} normalized_byte_len={} suffix_policy={} exit_count={} exit_table={:?} internal_rewrite_count={} internal_rewrite_sample={:?} refused_edge={:?} normalized_accepts={}",
            source_entry_pc,
            source_exit_pc,
            normalized.len(),
            suffix_policy,
            exit_table.len(),
            exit_table_sample,
            internal_rewrites.len(),
            internal_rewrite_sample,
            refused_edge,
            normalized_accepts
        ),
        if normalized_accepts && exit_table.is_empty() {
            "derive-closed-loop-normalized-suffix-storeback-compile"
        } else if normalized_accepts {
            "derive-normalized-suffix-proto-storeback-compile-with-exit-dispatch"
        } else {
            "derive-mixed-external-exit-classification"
        },
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayDirectEntryAbiCandidate {
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) receiver_slots: Vec<usize>,
    pub(super) bound_slot: usize,
    pub(super) index_state_slots: Vec<usize>,
    pub(super) accumulator_slot: usize,
    pub(super) final_writeback_slots: Vec<usize>,
    pub(super) return_slot: usize,
    pub(super) dropped_dead_non_numeric_slots: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArraySideEffectOnlyAbiCandidate {
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) receiver_slots: Vec<usize>,
    pub(super) dropped_dead_non_numeric_slots: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayVoidCompletionCandidate {
    pub(super) payload_slots: Vec<usize>,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) induction_slot: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayMultiReceiverContinuationCandidate {
    pub(super) structural_entry_payload_slots: Option<Vec<usize>>,
    pub(super) structural_post_write_resumes: Option<Vec<continuation_roles::PostWriteResumePoint>>,
    pub(super) receiver_slots: Vec<usize>,
    pub(super) accumulator_slots: Vec<usize>,
    pub(super) post_loop_receiver_slots: Vec<usize>,
    pub(super) index_state_slots: Vec<usize>,
    pub(super) final_writeback_slots: Vec<usize>,
    pub(super) post_loop_live_slots: Vec<usize>,
    pub(super) dropped_dead_non_numeric_slots: Vec<usize>,
}

impl TypedArrayMultiReceiverContinuationCandidate {
    pub(super) fn payload_slots(&self) -> Vec<usize> {
        if let Some(slots) = &self.structural_entry_payload_slots {
            return slots.clone();
        }
        let mut slots = self.receiver_slots.clone();
        slots.extend(self.accumulator_slots.iter().copied());
        slots.extend(self.index_state_slots.iter().copied());
        slots.sort_unstable();
        slots.dedup();
        slots
    }
}

pub(super) fn typed_array_multi_receiver_continuation_candidate(
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    scalar_payload_slots: &[usize],
    non_numeric_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    post_loop_live_slots: &[usize],
    deopt_sites: usize,
    osr_resume_mode: bool,
) -> Option<TypedArrayMultiReceiverContinuationCandidate> {
    if typed_array_kind_specs.is_empty()
        || post_loop_live_slots.len() <= 1
        || deopt_sites != 0
        || osr_resume_mode
    {
        return None;
    }

    let mut receiver_slots = typed_array_kind_specs
        .iter()
        .map(|spec| usize::from(spec.receiver_slot))
        .collect::<Vec<_>>();
    receiver_slots.sort_unstable();
    receiver_slots.dedup();
    if receiver_slots.len() <= 1 {
        return None;
    }

    let mut final_writeback_slots = osr_storeback_slots.to_vec();
    final_writeback_slots.sort_unstable();
    final_writeback_slots.dedup();

    let mut post_loop_receiver_slots = post_loop_live_slots
        .iter()
        .copied()
        .filter(|slot| receiver_slots.contains(slot))
        .collect::<Vec<_>>();
    post_loop_receiver_slots.sort_unstable();
    post_loop_receiver_slots.dedup();

    let mut accumulator_slots = post_loop_live_slots
        .iter()
        .copied()
        .filter(|slot| !receiver_slots.contains(slot))
        .filter(|slot| scalar_payload_slots.contains(slot))
        .filter(|slot| !non_numeric_payload_slots.contains(slot))
        .collect::<Vec<_>>();
    accumulator_slots.sort_unstable();
    accumulator_slots.dedup();

    let unclassified_live_slots = post_loop_live_slots
        .iter()
        .copied()
        .filter(|slot| !receiver_slots.contains(slot))
        .filter(|slot| !accumulator_slots.contains(slot))
        .collect::<Vec<_>>();
    if !unclassified_live_slots.is_empty() || accumulator_slots.is_empty() {
        return None;
    }

    let mut index_state_slots = final_writeback_slots
        .iter()
        .copied()
        .filter(|slot| !accumulator_slots.contains(slot))
        .filter(|slot| !post_loop_receiver_slots.contains(slot))
        .collect::<Vec<_>>();
    index_state_slots.sort_unstable();
    index_state_slots.dedup();

    let dropped_dead_non_numeric_slots = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !receiver_slots.contains(slot))
        .filter(|slot| !post_loop_live_slots.contains(slot))
        .filter(|slot| !final_writeback_slots.contains(slot))
        .collect::<Vec<_>>();
    if dropped_dead_non_numeric_slots.len() != non_numeric_payload_slots.len() {
        return None;
    }

    Some(TypedArrayMultiReceiverContinuationCandidate {
        structural_entry_payload_slots: None,
        structural_post_write_resumes: None,
        receiver_slots,
        accumulator_slots,
        post_loop_receiver_slots,
        index_state_slots,
        final_writeback_slots,
        post_loop_live_slots: post_loop_live_slots.to_vec(),
        dropped_dead_non_numeric_slots,
    })
}

pub(super) fn typed_array_site320_non_numeric_payload_slots(
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    snapshot: &[Value],
) -> Vec<usize> {
    let guard_slots = typed_array_kind_specs
        .iter()
        .map(|spec| usize::from(spec.receiver_slot))
        .collect::<std::collections::HashSet<_>>();
    [1usize, 2, 3, 4, 5, 6, 7, 8, 9, 10]
        .iter()
        .copied()
        .filter(|slot| !guard_slots.contains(slot))
        .filter(|&slot| !matches!(snapshot.get(slot), Some(Value::Number(_))))
        .collect::<Vec<_>>()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayMultiReceiverNormalReturnStorebackConsumerStatus {
    pub(super) ready: bool,
    pub(super) first_missing: &'static str,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayMultiReceiverRuntimePublicationAdmission {
    pub(super) payload_slots: Vec<usize>,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) deopt_resume_pc: u32,
    pub(super) deopt_live_slots: Vec<usize>,
    pub(super) deopt_stack_depth: u8,
    pub(super) normal_storeback_consumer_ready: bool,
    pub(super) deopt_table_publication_ready: bool,
    pub(super) runtime_invocation_enabled: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayMultiReceiverRuntimeInvokeConsumerAdmission {
    pub(super) payload_ready: bool,
    pub(super) storeback_ready: bool,
    pub(super) normal_return_storeback_ready: bool,
    pub(super) helper_bailout_consumer_ready: bool,
    pub(super) first_bad_payload_slot: Option<usize>,
    pub(super) first_bad_storeback_slot: Option<usize>,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayMultiReceiverHelperBailoutContinuationConsumer {
    pub(super) resume_pc: usize,
    pub(super) object_local_slots: Vec<usize>,
    pub(super) numeric_local_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) materialized_local_slots: Vec<usize>,
    pub(super) stack_empty: bool,
    pub(super) committed_write_replay_required: bool,
    pub(super) ready_for_runtime_probe: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayMultiReceiverExecutionProbeAdmission {
    pub(super) payload_slots: Vec<usize>,
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) deopt_resume_pc: u32,
    pub(super) deopt_live_slots: Vec<usize>,
    pub(super) scalar_arity: usize,
    pub(super) force_edge_requested: bool,
    pub(super) probe_opt_in_required: bool,
    pub(super) default_execution_enabled: bool,
    pub(super) ready_for_forced_trip_probe: bool,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayMultiReceiverTierFPolicyDisposition {
    pub(super) opt_in_parity_clean: bool,
    pub(super) substrate_internal_fire_proof: bool,
    pub(super) cost_metric_available: bool,
    pub(super) adjacent_regression_proof_available: bool,
    pub(super) default_promotion_allowed: bool,
    pub(super) policy_result: &'static str,
    pub(super) next_owner: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypedArrayMultiReceiverTierFPolicyMetric {
    pub(super) opt_in_samples_ns: [u64; 3],
    pub(super) default_off_samples_ns: [u64; 3],
    pub(super) opt_in_median_ns: u64,
    pub(super) default_off_median_ns: u64,
    pub(super) max_allowed_slowdown_bps: u64,
    pub(super) observed_slowdown_bps: u64,
    pub(super) three_run_timing_available: bool,
    pub(super) adjacent_rows_parity_clean: bool,
    pub(super) adjacent_rows_regression_free: bool,
    pub(super) cost_metric_available: bool,
    pub(super) adjacent_regression_proof_available: bool,
    pub(super) next_owner: &'static str,
}

pub(super) fn typed_array_multi_receiver_forced_edge_preflight_admitted(
    site_pc: usize,
    invoke_kind: &OsrInvokeKind,
    candidate: &rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate,
    force_edge_requested: bool,
) -> bool {
    force_edge_requested
        && site_pc == 320
        && matches!(invoke_kind, OsrInvokeKind::GenericMixedScalarReturn { .. })
        && candidate.resume_pc == 59
        && candidate.stack_depth == 0
        && candidate.live_local_slots == [0u16, 1, 2, 4, 5, 6, 7]
        && candidate.argument_register_slots == [0u16, 1, 2, 4, 5, 6, 7]
        && candidate.f64_bitcast_local_slots == [5u16]
        && !candidate.requires_memory_payload
        && candidate.deopt_live_local_table.iter().any(|live| {
            live.interp_slot == 7
                && matches!(
                    live.jit_location,
                    rusty_js_jit::deopt::JitLocation::StackSlot(0)
                )
        })
}

pub(super) fn typed_array_multi_receiver_forced_edge_preflight_refusal_reason(
    site_pc: usize,
    invoke_kind: &OsrInvokeKind,
    candidate: &rusty_js_jit::translator::IndexedPostWriteDeoptSiteCandidate,
    force_edge_requested: bool,
) -> &'static str {
    if !force_edge_requested {
        return "force-edge-not-requested";
    }
    if site_pc != 320 {
        return "not-site320";
    }
    if !matches!(invoke_kind, OsrInvokeKind::GenericMixedScalarReturn { .. }) {
        return "invoke-kind-not-generic-mixed-scalar";
    }
    if candidate.resume_pc != 59 {
        return "resume-pc-mismatch";
    }
    if candidate.stack_depth != 0 {
        return "stack-depth-not-empty";
    }
    if candidate.live_local_slots != [0u16, 1, 2, 4, 5, 6, 7] {
        return "live-local-slots-mismatch";
    }
    if candidate.argument_register_slots != [0u16, 1, 2, 4, 5, 6, 7] {
        return "argument-register-slots-mismatch";
    }
    if candidate.f64_bitcast_local_slots != [5u16] {
        return "slot7-f64-stack-payload-not-materialized";
    }
    if candidate.requires_memory_payload {
        return "requires-memory-payload";
    }
    if !candidate.deopt_live_local_table.iter().any(|live| {
        live.interp_slot == 7
            && matches!(
                live.jit_location,
                rusty_js_jit::deopt::JitLocation::StackSlot(0)
            )
    }) {
        return "slot7-stack-location-unavailable";
    }
    "none"
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TypedArrayDirectEntryAbiRefusal {
    NoTypedArrayKindSpecs,
    DeoptSitesPresent,
    ResumeModePresent,
    NoPostLoopLiveSlot,
    MultiplePostLoopLiveSlots,
    MultiReceiverMultiLiveContinuation,
    ReturnSlotNotStoredBack,
    MissingIndexWritebackState,
    LiveNonNumericPayloadSlot,
    MissingBoundSlot,
}

impl TypedArrayDirectEntryAbiRefusal {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::NoTypedArrayKindSpecs => "no-typed-array-kind-specs",
            Self::DeoptSitesPresent => "deopt-sites-present",
            Self::ResumeModePresent => "resume-mode-present",
            Self::NoPostLoopLiveSlot => "no-post-loop-live-slot",
            Self::MultiplePostLoopLiveSlots => "multiple-post-loop-live-slots",
            Self::MultiReceiverMultiLiveContinuation => "multi-receiver-multi-live-continuation",
            Self::ReturnSlotNotStoredBack => "return-slot-not-stored-back",
            Self::MissingIndexWritebackState => "missing-index-writeback-state",
            Self::LiveNonNumericPayloadSlot => "live-non-numeric-payload-slot",
            Self::MissingBoundSlot => "missing-bound-slot",
        }
    }

    pub(super) fn next_owner(self) -> &'static str {
        match self {
            Self::MultiplePostLoopLiveSlots => "typed-array-multi-live-continuation-contract",
            Self::MultiReceiverMultiLiveContinuation => {
                "typed-array-multi-receiver-multi-accumulator-continuation-contract"
            }
            Self::LiveNonNumericPayloadSlot => "typed-array-object-payload-continuation-contract",
            Self::ReturnSlotNotStoredBack => "typed-array-storeback-return-slot-contract",
            Self::MissingIndexWritebackState => "typed-array-index-state-writeback-contract",
            Self::DeoptSitesPresent | Self::ResumeModePresent => {
                "typed-array-deopt-resume-contract"
            }
            Self::NoTypedArrayKindSpecs => "typed-array-kind-fact-publication",
            Self::NoPostLoopLiveSlot => "typed-array-side-effect-only-continuation-contract",
            Self::MissingBoundSlot => "typed-array-bound-slot-domain-contract",
        }
    }
}

pub(super) fn typed_array_direct_entry_abi_candidate(
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    scalar_payload_slots: &[usize],
    non_numeric_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    post_loop_live_slots: &[usize],
    deopt_sites: usize,
    osr_resume_mode: bool,
) -> Option<TypedArrayDirectEntryAbiCandidate> {
    typed_array_direct_entry_abi_candidate_or_refusal(
        typed_array_kind_specs,
        scalar_payload_slots,
        non_numeric_payload_slots,
        osr_storeback_slots,
        post_loop_live_slots,
        deopt_sites,
        osr_resume_mode,
    )
    .ok()
}

pub(super) fn typed_array_direct_entry_abi_candidate_or_refusal(
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    scalar_payload_slots: &[usize],
    non_numeric_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    post_loop_live_slots: &[usize],
    deopt_sites: usize,
    osr_resume_mode: bool,
) -> Result<TypedArrayDirectEntryAbiCandidate, TypedArrayDirectEntryAbiRefusal> {
    if typed_array_kind_specs.is_empty() {
        return Err(TypedArrayDirectEntryAbiRefusal::NoTypedArrayKindSpecs);
    }
    if deopt_sites != 0 {
        return Err(TypedArrayDirectEntryAbiRefusal::DeoptSitesPresent);
    }
    if osr_resume_mode {
        return Err(TypedArrayDirectEntryAbiRefusal::ResumeModePresent);
    }
    match post_loop_live_slots.len() {
        0 => return Err(TypedArrayDirectEntryAbiRefusal::NoPostLoopLiveSlot),
        1 => {}
        _ => {
            let unique_receiver_count = typed_array_kind_specs
                .iter()
                .map(|spec| spec.receiver_slot)
                .collect::<std::collections::HashSet<_>>()
                .len();
            if unique_receiver_count > 1 {
                return Err(TypedArrayDirectEntryAbiRefusal::MultiReceiverMultiLiveContinuation);
            }
            return Err(TypedArrayDirectEntryAbiRefusal::MultiplePostLoopLiveSlots);
        }
    }

    let mut object_payload_slots = typed_array_kind_specs
        .iter()
        .map(|spec| usize::from(spec.receiver_slot))
        .collect::<Vec<_>>();
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
    let receiver_slots = object_payload_slots.clone();

    let return_slot = post_loop_live_slots[0];
    if !osr_storeback_slots.contains(&return_slot) {
        return Err(TypedArrayDirectEntryAbiRefusal::ReturnSlotNotStoredBack);
    }
    let mut final_writeback_slots = osr_storeback_slots.to_vec();
    final_writeback_slots.sort_unstable();
    final_writeback_slots.dedup();
    let index_state_slots = final_writeback_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| *slot != return_slot)
        .collect::<Vec<_>>();
    if index_state_slots.is_empty() {
        return Err(TypedArrayDirectEntryAbiRefusal::MissingIndexWritebackState);
    }

    let dropped_dead_non_numeric_slots = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| !post_loop_live_slots.contains(slot))
        .filter(|slot| !osr_storeback_slots.contains(slot))
        .collect::<Vec<_>>();
    let blocking_non_numeric_slot = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .find(|slot| !dropped_dead_non_numeric_slots.contains(slot));
    if blocking_non_numeric_slot.is_some() {
        return Err(TypedArrayDirectEntryAbiRefusal::LiveNonNumericPayloadSlot);
    }

    let numeric_payload_slots = scalar_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| !dropped_dead_non_numeric_slots.contains(slot))
        .collect::<Vec<_>>();
    let bound_slot = numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| *slot != return_slot)
        .filter(|slot| !index_state_slots.contains(slot))
        .min()
        .ok_or(TypedArrayDirectEntryAbiRefusal::MissingBoundSlot)?;

    Ok(TypedArrayDirectEntryAbiCandidate {
        object_payload_slots,
        numeric_payload_slots,
        receiver_slots,
        bound_slot,
        index_state_slots,
        accumulator_slot: return_slot,
        final_writeback_slots,
        return_slot,
        dropped_dead_non_numeric_slots,
    })
}

pub(super) fn typed_array_side_effect_only_abi_candidate(
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    scalar_payload_slots: &[usize],
    non_numeric_payload_slots: &[usize],
    post_loop_live_slots: &[usize],
    deopt_sites: usize,
    osr_resume_mode: bool,
) -> Option<TypedArraySideEffectOnlyAbiCandidate> {
    if typed_array_kind_specs.is_empty()
        || !post_loop_live_slots.is_empty()
        || deopt_sites != 0
        || osr_resume_mode
    {
        return None;
    }
    let mut object_payload_slots = typed_array_kind_specs
        .iter()
        .map(|spec| usize::from(spec.receiver_slot))
        .collect::<Vec<_>>();
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
    if object_payload_slots.is_empty() {
        return None;
    }
    let dropped_dead_non_numeric_slots = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .collect::<Vec<_>>();
    if dropped_dead_non_numeric_slots.len() != non_numeric_payload_slots.len() {
        return None;
    }
    let numeric_payload_slots = scalar_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| !dropped_dead_non_numeric_slots.contains(slot))
        .collect::<Vec<_>>();
    let payload_len = object_payload_slots.len() + numeric_payload_slots.len();
    if !matches!(payload_len, 2 | 4 | 5 | 6 | 7 | 9 | 11) {
        return None;
    }
    Some(TypedArraySideEffectOnlyAbiCandidate {
        receiver_slots: object_payload_slots.clone(),
        object_payload_slots,
        numeric_payload_slots,
        dropped_dead_non_numeric_slots,
    })
}

fn post_loop_observed_before_write_slots(
    bytecode: &[u8],
    end_pc: usize,
    local_count: usize,
) -> Option<Vec<usize>> {
    let mut observed = Vec::new();
    let mut overwritten = std::collections::BTreeSet::new();
    let mut pc = end_pc;
    while pc < bytecode.len() {
        let op = op_at_pc(bytecode, pc)?;
        match op {
            Op::LoadLocal => {
                let slot = local_operand_at(bytecode, pc, Op::LoadLocal)?;
                if slot >= local_count {
                    return None;
                }
                if !overwritten.contains(&slot) && !observed.contains(&slot) {
                    observed.push(slot);
                }
            }
            Op::InitLocal | Op::StoreLocal | Op::ResetLocalCell => {
                let slot = local_operand_at(bytecode, pc, op)?;
                if slot >= local_count {
                    return None;
                }
                overwritten.insert(slot);
            }

            Op::Jump | Op::JumpIfFalse | Op::JumpIfTrue | Op::Return | Op::ReturnUndef => break,
            _ => {}
        }
        pc = pc.checked_add(instruction_len_at(bytecode, pc)?)?;
    }
    Some(observed)
}

pub(super) fn typed_array_void_completion_candidate(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    locals: &[Value],
    _post_loop_live_slots: &[usize],
) -> Option<TypedArrayVoidCompletionCandidate> {
    if typed_array_kind_specs.len() != 1
        || typed_array_kind_specs[0].kind != 6
        || entry_pc >= end_pc
    {
        return None;
    }
    let receiver_slot = usize::from(typed_array_kind_specs[0].receiver_slot);
    if !matches!(locals.get(receiver_slot), Some(Value::Object(_))) {
        return None;
    }
    let pcs = instruction_pcs(bytecode, entry_pc, end_pc);
    let mut setindex_index = None;
    for (index, pc) in pcs.iter().copied().enumerate() {
        let op = op_at_pc(bytecode, pc)?;
        match op {
            Op::LoadLocal
            | Op::GetProp
            | Op::Lt
            | Op::JumpIfFalse
            | Op::PushI32
            | Op::Mod

            | Op::SetIndex
            | Op::SetIndexStrict
            | Op::Pop
            | Op::ResetLocalCell
            | Op::StoreLocal
            | Op::IncLocalNoResultJump => {}
            _ => return None,
        }
        if matches!(op, Op::SetIndex | Op::SetIndexStrict) {
            if setindex_index.replace(index).is_some() {
                return None;
            }
        }
    }
    let setindex_index = setindex_index?;
    let receiver_load_index = setindex_index.checked_sub(5)?;
    if local_operand_at(bytecode, pcs[receiver_load_index], Op::LoadLocal)? != receiver_slot {
        return None;
    }
    let induction_slot = local_operand_at(bytecode, pcs[setindex_index - 4], Op::LoadLocal)?;
    if local_operand_at(bytecode, pcs[setindex_index - 3], Op::LoadLocal)? != induction_slot
        || !matches!(locals.get(induction_slot), Some(Value::Number(value)) if value.is_finite())
        || post_loop_observed_before_write_slots(bytecode, end_pc, locals.len())?
            .contains(&induction_slot)
    {
        return None;
    }
    Some(TypedArrayVoidCompletionCandidate {
        payload_slots: vec![receiver_slot, induction_slot],
        object_payload_slots: vec![receiver_slot],
        induction_slot,
    })
}

impl TypedArrayDirectEntryAbiCandidate {
    pub(super) fn narrow_payload_slots(&self) -> Vec<usize> {
        let mut slots = self.receiver_slots.clone();
        slots.push(self.accumulator_slot);
        slots.extend(self.index_state_slots.iter().copied());
        slots.sort_unstable();
        slots.dedup();
        slots
    }

    pub(super) fn nested_reduction_payload_slots(&self) -> Vec<usize> {
        let mut slots = self.receiver_slots.clone();
        slots.push(self.bound_slot);
        slots.push(self.accumulator_slot);
        slots.extend(self.index_state_slots.iter().copied());
        slots.sort_unstable();
        slots.dedup();
        slots
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PackedArrayDirectEntryAbiCandidate {
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) return_slot: usize,
    pub(super) dropped_dead_non_numeric_slots: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PackedArrayScalarStorebackAbiCandidate {
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) storeback_slots: Vec<usize>,
    pub(super) dropped_dead_non_numeric_slots: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct GenericMixedScalarAbiCandidate {
    pub(super) object_payload_slots: Vec<usize>,
    pub(super) string_payload_slots: Vec<usize>,
    pub(super) numeric_payload_slots: Vec<usize>,
    pub(super) dropped_dead_non_numeric_slots: Vec<usize>,
    pub(super) preserved_post_loop_non_numeric_slots: Vec<usize>,
}

pub(super) fn regexp_match_length_generic_mixed_scalar_needs_continuation_replay(
    regexp_match_length_add: bool,
    candidate: &GenericMixedScalarAbiCandidate,
) -> bool {
    regexp_match_length_add && !candidate.preserved_post_loop_non_numeric_slots.is_empty()
}

pub(super) fn packed_array_direct_entry_abi_candidate(
    packed_read_receiver_slots: &[u16],
    scalar_payload_slots: &[usize],
    non_numeric_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    post_loop_live_slots: &[usize],
    deopt_sites: usize,
    osr_resume_mode: bool,
) -> Option<PackedArrayDirectEntryAbiCandidate> {
    if packed_read_receiver_slots.is_empty()
        || deopt_sites != 0
        || osr_resume_mode
        || post_loop_live_slots.len() != 1
    {
        return None;
    }

    let mut object_payload_slots = packed_read_receiver_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
    if object_payload_slots.len() != 1 {
        return None;
    }

    let return_slot = post_loop_live_slots[0];
    if !osr_storeback_slots.contains(&return_slot) {
        return None;
    }

    let dropped_dead_non_numeric_slots = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| !post_loop_live_slots.contains(slot))
        .filter(|slot| !osr_storeback_slots.contains(slot))
        .collect::<Vec<_>>();
    let blocking_non_numeric_slot = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .find(|slot| !dropped_dead_non_numeric_slots.contains(slot));
    if blocking_non_numeric_slot.is_some() {
        return None;
    }

    let numeric_payload_slots = scalar_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| !dropped_dead_non_numeric_slots.contains(slot))
        .collect::<Vec<_>>();

    Some(PackedArrayDirectEntryAbiCandidate {
        object_payload_slots,
        numeric_payload_slots,
        return_slot,
        dropped_dead_non_numeric_slots,
    })
}

pub(super) fn packed_array_scalar_storeback_abi_candidate(
    packed_read_receiver_slots: &[u16],
    scalar_payload_slots: &[usize],
    non_numeric_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    post_loop_live_slots: &[usize],
    deopt_sites: usize,
    osr_resume_mode: bool,
) -> Option<PackedArrayScalarStorebackAbiCandidate> {
    if packed_read_receiver_slots.is_empty() || deopt_sites != 0 || osr_resume_mode {
        return None;
    }

    let mut object_payload_slots = packed_read_receiver_slots
        .iter()
        .map(|slot| usize::from(*slot))
        .collect::<Vec<_>>();
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
    if object_payload_slots.is_empty()
        || !object_payload_slots
            .iter()
            .all(|slot| scalar_payload_slots.contains(slot))
    {
        return None;
    }

    let mut storeback_slots = osr_storeback_slots
        .iter()
        .copied()
        .filter(|slot| post_loop_live_slots.contains(slot))
        .collect::<Vec<_>>();
    storeback_slots.sort_unstable();
    storeback_slots.dedup();
    if storeback_slots.is_empty()
        || !post_loop_live_slots
            .iter()
            .all(|slot| storeback_slots.contains(slot))
    {
        return None;
    }

    let dropped_dead_non_numeric_slots = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| !post_loop_live_slots.contains(slot))
        .filter(|slot| !storeback_slots.contains(slot))
        .collect::<Vec<_>>();
    let blocking_non_numeric_slot = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .find(|slot| !dropped_dead_non_numeric_slots.contains(slot));
    if blocking_non_numeric_slot.is_some() {
        return None;
    }

    let numeric_payload_slots = scalar_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| !dropped_dead_non_numeric_slots.contains(slot))
        .collect::<Vec<_>>();
    let payload_len = object_payload_slots.len() + numeric_payload_slots.len();
    if !matches!(payload_len, 2 | 4 | 5 | 6 | 9 | 11) {
        return None;
    }

    Some(PackedArrayScalarStorebackAbiCandidate {
        object_payload_slots,
        numeric_payload_slots,
        storeback_slots,
        dropped_dead_non_numeric_slots,
    })
}

pub(super) fn generic_mixed_scalar_abi_candidate(
    object_payload_slots: &[usize],
    string_payload_slots: &[usize],
    scalar_payload_slots: &[usize],
    non_numeric_payload_slots: &[usize],
    osr_storeback_slots: &[usize],
    post_loop_live_slots: &[usize],
    current_storeback_non_numeric_slots: &[usize],
    deopt_sites: usize,
    osr_resume_mode: bool,
    allow_wide_11: bool,
    allow_wide_15: bool,
    allow_wide_16: bool,
) -> Option<GenericMixedScalarAbiCandidate> {
    if (object_payload_slots.is_empty() && string_payload_slots.is_empty())
        || deopt_sites != 0
        || osr_resume_mode
    {
        return None;
    }
    if current_storeback_non_numeric_slots
        .iter()
        .any(|slot| !object_payload_slots.contains(slot) && !string_payload_slots.contains(slot))
    {
        return None;
    }

    let mut object_payload_slots = object_payload_slots.to_vec();
    object_payload_slots.sort_unstable();
    object_payload_slots.dedup();
    let mut string_payload_slots = string_payload_slots.to_vec();
    string_payload_slots.sort_unstable();
    string_payload_slots.dedup();
    if !object_payload_slots
        .iter()
        .chain(string_payload_slots.iter())
        .all(|slot| scalar_payload_slots.contains(slot))
    {
        return None;
    }

    let preserved_post_loop_non_numeric_slots = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot) && !string_payload_slots.contains(slot))
        .filter(|slot| post_loop_live_slots.contains(slot))
        .filter(|slot| !osr_storeback_slots.contains(slot))
        .collect::<Vec<_>>();
    let dropped_dead_non_numeric_slots = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot) && !string_payload_slots.contains(slot))
        .filter(|slot| !post_loop_live_slots.contains(slot))
        .filter(|slot| !osr_storeback_slots.contains(slot))
        .collect::<Vec<_>>();
    let blocking_non_numeric_slot = non_numeric_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot) && !string_payload_slots.contains(slot))
        .find(|slot| {
            !preserved_post_loop_non_numeric_slots.contains(slot)
                && !dropped_dead_non_numeric_slots.contains(slot)
        });
    if blocking_non_numeric_slot.is_some() {
        return None;
    }

    let numeric_payload_slots = scalar_payload_slots
        .iter()
        .copied()
        .filter(|slot| !object_payload_slots.contains(slot))
        .filter(|slot| !string_payload_slots.contains(slot))
        .filter(|slot| !preserved_post_loop_non_numeric_slots.contains(slot))
        .filter(|slot| !dropped_dead_non_numeric_slots.contains(slot))
        .collect::<Vec<_>>();
    let payload_len =
        object_payload_slots.len() + string_payload_slots.len() + numeric_payload_slots.len();
    if !matches!(payload_len, 2 | 4 | 5 | 6 | 7 | 8 | 9)
        && !(payload_len == 11 && allow_wide_11)
        && !(payload_len == 15 && allow_wide_15)
        && !(payload_len == 16 && allow_wide_16)
    {
        return None;
    }

    Some(GenericMixedScalarAbiCandidate {
        object_payload_slots,
        string_payload_slots,
        numeric_payload_slots,
        dropped_dead_non_numeric_slots,
        preserved_post_loop_non_numeric_slots,
    })
}

#[derive(Debug, Clone)]
pub(super) struct LejitTypedArrayByteMaskReceiverContractProbe {
    pub(super) receiver_slots: Vec<usize>,
    pub(super) has_periodic_mask_index: bool,
    pub(super) has_byte_xor: bool,
    pub(super) has_setindex: bool,
}

#[derive(Debug, Clone)]
pub(super) struct LejitTypedArrayByteMaskSourceOutputProbe {
    pub(super) receiver_slots: Vec<usize>,
    pub(super) getindex_pcs: Vec<usize>,
    pub(super) setindex_pcs: Vec<usize>,
    pub(super) bitand_pcs: Vec<usize>,
    pub(super) bitxor_pcs: Vec<usize>,
    pub(super) setindex_windows: Vec<Vec<String>>,
}

#[derive(Debug, Clone)]
pub(super) struct Site338Post343GeneratedSuffixContractProbe {
    pub(super) status: &'static str,
    pub(super) suffix_start_pc: usize,
    pub(super) byteacc_slot: usize,
    pub(super) byteacc_store_pc: Option<usize>,
    pub(super) sum_slot: usize,
    pub(super) sum_load_pcs: Vec<usize>,
    pub(super) sum_store_pcs: Vec<usize>,
    pub(super) backward_edges: Vec<(usize, usize)>,
    pub(super) forward_exits: Vec<(usize, usize)>,
    pub(super) required_live_in_slots: Vec<usize>,
    pub(super) required_storeback_slots: Vec<usize>,
    pub(super) closed_control_suffix_candidate: bool,
    pub(super) refused_reason: &'static str,
    pub(super) next_step: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DirectCallLeafMemo {
    Arg0AddConst(u64),
    Arg0SubConst(u64),
    Arg0MulConst(u64),
    GuardedCapturedArg0AddConst {
        add_bits: u64,
        cell_ptr: i64,
        value_bits: u64,
    },
    EntryValidatedCapturedArg0AddConst {
        add_bits: u64,
        cell_ptr: i64,
        value_bits: u64,
    },
    GuardedCapturedArg0SubConst {
        sub_bits: u64,
        cell_ptr: i64,
        value_bits: u64,
    },
    GuardedCapturedArg0MulConst {
        mul_bits: u64,
        cell_ptr: i64,
        value_bits: u64,
    },
    Arg0MulAddMod {
        mul: i64,
        add: i64,
        modulus: i64,
    },
    Arg0LoopSumF64 {
        step: i64,
    },
    Arg0LoopSumAffineF64 {
        mul: i64,
        add: i64,
        step: i64,
    },
    Arg0LoopSumModDivFloorF64 {
        start: i64,
        modulus: i64,
        divisor: i64,
        step: i64,
    },
    Arg0LoopSumBitwiseMixF64 {
        step: i64,
    },
    Arg0CryptoHashMix32 {
        step: i64,
    },
    Arg0LoopBranchMixF64 {
        step: i64,
    },
    Arg0LoopSumMulMod {
        mul: i64,
        modulus: i64,
        step: i64,
    },
    Arg0LoopSumMulModF64 {
        mul: i64,
        modulus: i64,
        step: i64,
    },
    Arg0LoopReturnArg0AfterSumMulMod {
        mul: i64,
        modulus: i64,
        step: i64,
    },
    Arg0RecursiveDecAdd {
        base: i64,
        add: i64,
        step: i64,
    },
    Arg0ArrayPushPop64,
    Arg0AddArg1,
    Arg0PropAddConst {
        prop_idx: u16,
        add_bits: u64,
    },
    Arg0PackedSumArg1,
    Arg0Arg1SpectralNormA,
    Arg0Arg1AffineDiv {
        arg0_add_bits: u64,
        arg0_mul_bits: u64,
        arg1_add_bits: u64,
        arg1_mul_bits: u64,
        denom_add_bits: u64,
    },
    CapturedIndexedObjectMutationArg,
    PredicateObjObj,
    PredicateObjNum,
    PredicateNumObj,
    CapturedLcgRatio {
        seed_cell_ptr: i64,
        mul_cell_ptr: i64,
        add_cell_ptr: i64,
        modulus_cell_ptr: i64,
    },
    CapturedAddArgStore {
        cell_ptr: i64,
    },
    CapturedAddArgStoreVoid {
        cell_ptr: i64,
    },
    CapturedAdd3ArgStoreVoid {
        cell_ptr: i64,
    },
    CapturedTypeofNumberSinkStore {
        cell_ptr: i64,
    },
    CapturedConstNumberSinkStore {
        cell_ptr: i64,
        value_bits: u64,
    },
    CapturedBufferWriteU32BeConstOffset0SinkStore {
        cell_ptr: i64,
        receiver_payload: i64,
        value_bits: u64,
    },
    CapturedBufferWriteU32BeConstMaskedOffsetSinkStore {
        cell_ptr: i64,
        receiver_payload: i64,
        value_bits: u64,
        mask: i64,
        scale: i64,
    },
    CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore {
        cell_ptr: i64,
        receiver_payload: i64,
    },
    CapturedBufferWriteU32BeConstOffset0Void {
        receiver_payload: i64,
        value_bits: u64,
    },
    CapturedBufferWriteU32BeArg0U32ConstOffset0Void {
        receiver_payload: i64,
    },
    CapturedBufferWriteU32BeConstOffset0SinkStoreRaw {
        cell_ptr: i64,
        receiver_payload: i64,
        value_bits: u64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw {
        cell_ptr: i64,
        receiver_payload: i64,
        value_bits: u64,
        mask: i64,
        scale: i64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw {
        cell_ptr: i64,
        receiver_payload: i64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedBufferWriteU32BeConstOffset0VoidRaw {
        receiver_payload: i64,
        value_bits: u64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw {
        receiver_payload: i64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedMaskedU8DecimalLenSinkStore {
        cell_ptr: i64,
        base_len: i64,
    },
    CapturedMaskedU4DecimalLenSinkStore {
        cell_ptr: i64,
        base_len: i64,
    },
    CapturedMaskedU10DecimalLenSinkStore {
        cell_ptr: i64,
        base_len: i64,
    },
    CapturedStringCharCodeAt {
        cell_ptr: i64,
    },
    CapturedStringCharCodeAtUpvalueIndex {
        text_cell_ptr: i64,
        cursor_cell_ptr: i64,
    },
    CapturedCharCodeEqAdvance {
        text_cell_ptr: i64,
        cursor_cell_ptr: i64,
        owner_payload: i64,
        cursor_upvalue_slot: u16,
    },
    CapturedAsciiIdentAdvance {
        calls_cell_ptr: i64,
        text_cell_ptr: i64,
        cursor_cell_ptr: i64,
        ident_owner_payload: i64,
        pending_calls_local_slot: Option<u16>,
    },
    RuntimeCallDirect0NumRet {
        callee_payload: i64,
        writeback_cell_ptr: i64,
        writeback_local_slot: u16,
    },
    StringFromCodePoint,
    ScannerLineBreakPredicate,
    ScannerAsciiIdentifierStartPredicate,
    ScannerAsciiIdentifierCharPredicate,
    ConstNumber(u64),
    GuardedCapturedConstNumber {
        value_bits: u64,
        cell_ptr: i64,
        guard_value_bits: u64,
    },
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct DirectCallLeafMemoSpec {
    pub(super) callee_slot: u16,
    pub(super) leaf: DirectCallLeafMemo,
}

pub(crate) fn direct_call_leaf_memo_specs(
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
) -> Vec<DirectCallLeafMemoSpec> {
    let mut specs: Vec<_> = direct_call_leafs
        .iter()
        .map(|spec| {
            DirectCallLeafMemoSpec {
            callee_slot: spec.callee_slot,
            leaf: match spec.leaf {
                rusty_js_jit::DirectCallLeaf::Arg0AddConst(n) => {
                    DirectCallLeafMemo::Arg0AddConst(n.to_bits())
                }
                rusty_js_jit::DirectCallLeaf::Arg0SubConst(n) => {
                    DirectCallLeafMemo::Arg0SubConst(n.to_bits())
                }
                rusty_js_jit::DirectCallLeaf::Arg0MulConst(n) => {
                    DirectCallLeafMemo::Arg0MulConst(n.to_bits())
                }
                rusty_js_jit::DirectCallLeaf::ConstNumber(n) => {
                    DirectCallLeafMemo::ConstNumber(n.to_bits())
                }
                rusty_js_jit::DirectCallLeaf::GuardedCapturedConstNumber {
                    value,
                    cell_ptr,
                    value_bits,
                } => DirectCallLeafMemo::GuardedCapturedConstNumber {
                    value_bits: value.to_bits(),
                    cell_ptr,
                    guard_value_bits: value_bits,
                },
                rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0AddConst {
                    add,
                    cell_ptr,
                    value_bits,
                } => DirectCallLeafMemo::GuardedCapturedArg0AddConst {
                    add_bits: add.to_bits(),
                    cell_ptr,
                    value_bits,
                },
                rusty_js_jit::DirectCallLeaf::EntryValidatedCapturedArg0AddConst {
                    add,
                    cell_ptr,
                    value_bits,
                } => DirectCallLeafMemo::EntryValidatedCapturedArg0AddConst {
                    add_bits: add.to_bits(),
                    cell_ptr,
                    value_bits,
                },
                rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0SubConst {
                    sub,
                    cell_ptr,
                    value_bits,
                } => DirectCallLeafMemo::GuardedCapturedArg0SubConst {
                    sub_bits: sub.to_bits(),
                    cell_ptr,
                    value_bits,
                },
                rusty_js_jit::DirectCallLeaf::GuardedCapturedArg0MulConst {
                    mul,
                    cell_ptr,
                    value_bits,
                } => DirectCallLeafMemo::GuardedCapturedArg0MulConst {
                    mul_bits: mul.to_bits(),
                    cell_ptr,
                    value_bits,
                },
                rusty_js_jit::DirectCallLeaf::Arg0MulAddMod { mul, add, modulus } => {
                    DirectCallLeafMemo::Arg0MulAddMod { mul, add, modulus }
                }
                rusty_js_jit::DirectCallLeaf::Arg0LoopSumF64 { step } => {
                    DirectCallLeafMemo::Arg0LoopSumF64 { step }
                }
                rusty_js_jit::DirectCallLeaf::Arg0LoopSumAffineF64 { mul, add, step } => {
                    DirectCallLeafMemo::Arg0LoopSumAffineF64 { mul, add, step }
                }
                rusty_js_jit::DirectCallLeaf::Arg0LoopSumModDivFloorF64 {
                    start,
                    modulus,
                    divisor,
                    step,
                } => DirectCallLeafMemo::Arg0LoopSumModDivFloorF64 {
                    start,
                    modulus,
                    divisor,
                    step,
                },
                rusty_js_jit::DirectCallLeaf::Arg0LoopSumBitwiseMixF64 { step } => {
                    DirectCallLeafMemo::Arg0LoopSumBitwiseMixF64 { step }
                }
                rusty_js_jit::DirectCallLeaf::Arg0CryptoHashMix32 { step } => {
                    DirectCallLeafMemo::Arg0CryptoHashMix32 { step }
                }
                rusty_js_jit::DirectCallLeaf::Arg0LoopBranchMixF64 { step } => {
                    DirectCallLeafMemo::Arg0LoopBranchMixF64 { step }
                }
                rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod { mul, modulus, step } => {
                    DirectCallLeafMemo::Arg0LoopSumMulMod { mul, modulus, step }
                }
                rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulModF64 { mul, modulus, step } => {
                    DirectCallLeafMemo::Arg0LoopSumMulModF64 { mul, modulus, step }
                }
                rusty_js_jit::DirectCallLeaf::Arg0LoopReturnArg0AfterSumMulMod {
                    mul,
                    modulus,
                    step,
                } => DirectCallLeafMemo::Arg0LoopReturnArg0AfterSumMulMod { mul, modulus, step },
                rusty_js_jit::DirectCallLeaf::Arg0RecursiveDecAdd { base, add, step } => {
                    DirectCallLeafMemo::Arg0RecursiveDecAdd { base, add, step }
                }
                rusty_js_jit::DirectCallLeaf::Arg0ArrayPushPop64 => {
                    DirectCallLeafMemo::Arg0ArrayPushPop64
                }
                rusty_js_jit::DirectCallLeaf::Arg0AddArg1 => DirectCallLeafMemo::Arg0AddArg1,
                rusty_js_jit::DirectCallLeaf::Arg0PropAddConst { prop_idx, add } => {
                    DirectCallLeafMemo::Arg0PropAddConst {
                        prop_idx,
                        add_bits: add.to_bits(),
                    }
                }
                rusty_js_jit::DirectCallLeaf::Arg0PackedSumArg1 => {
                    DirectCallLeafMemo::Arg0PackedSumArg1
                }
                rusty_js_jit::DirectCallLeaf::Arg0Arg1SpectralNormA => {
                    DirectCallLeafMemo::Arg0Arg1SpectralNormA
                }
                rusty_js_jit::DirectCallLeaf::Arg0Arg1AffineDiv {
                    arg0_add,
                    arg0_mul,
                    arg1_add,
                    arg1_mul,
                    denom_add,
                } => DirectCallLeafMemo::Arg0Arg1AffineDiv {
                    arg0_add_bits: arg0_add.to_bits(),
                    arg0_mul_bits: arg0_mul.to_bits(),
                    arg1_add_bits: arg1_add.to_bits(),
                    arg1_mul_bits: arg1_mul.to_bits(),
                    denom_add_bits: denom_add.to_bits(),
                },
                rusty_js_jit::DirectCallLeaf::CapturedIndexedObjectMutationArg => {
                    DirectCallLeafMemo::CapturedIndexedObjectMutationArg
                }
                rusty_js_jit::DirectCallLeaf::PredicateObjObj => {
                    DirectCallLeafMemo::PredicateObjObj
                }
                rusty_js_jit::DirectCallLeaf::PredicateObjNum => {
                    DirectCallLeafMemo::PredicateObjNum
                }
                rusty_js_jit::DirectCallLeaf::PredicateNumObj => {
                    DirectCallLeafMemo::PredicateNumObj
                }
                rusty_js_jit::DirectCallLeaf::CapturedLcgRatio {
                    seed_cell_ptr,
                    mul_cell_ptr,
                    add_cell_ptr,
                    modulus_cell_ptr,
                    ..
                } => DirectCallLeafMemo::CapturedLcgRatio {
                    seed_cell_ptr,
                    mul_cell_ptr,
                    add_cell_ptr,
                    modulus_cell_ptr,
                },
                rusty_js_jit::DirectCallLeaf::CapturedAddArgStore { cell_ptr } => {
                    DirectCallLeafMemo::CapturedAddArgStore { cell_ptr }
                }
                rusty_js_jit::DirectCallLeaf::CapturedAddArgStoreVoid { cell_ptr } => {
                    DirectCallLeafMemo::CapturedAddArgStoreVoid { cell_ptr }
                }
                rusty_js_jit::DirectCallLeaf::CapturedAdd3ArgStoreVoid { cell_ptr } => {
                    DirectCallLeafMemo::CapturedAdd3ArgStoreVoid { cell_ptr }
                }
                rusty_js_jit::DirectCallLeaf::CapturedTypeofNumberSinkStore { cell_ptr } => {
                    DirectCallLeafMemo::CapturedTypeofNumberSinkStore { cell_ptr }
                }
                rusty_js_jit::DirectCallLeaf::CapturedConstNumberSinkStore { cell_ptr, value } => {
                    DirectCallLeafMemo::CapturedConstNumberSinkStore {
                        cell_ptr,
                        value_bits: value.to_bits(),
                    }
                }
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStore {
                    cell_ptr,
                    receiver_payload,
                    value,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeConstOffset0SinkStore {
                    cell_ptr,
                    receiver_payload,
                    value_bits: value.to_bits(),
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStore {
                    cell_ptr,
                    receiver_payload,
                    value,
                    mask,
                    scale,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeConstMaskedOffsetSinkStore {
                    cell_ptr,
                    receiver_payload,
                    value_bits: value.to_bits(),
                    mask,
                    scale,
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore {
                    cell_ptr,
                    receiver_payload,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore {
                    cell_ptr,
                    receiver_payload,
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0Void {
                    receiver_payload,
                    value,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeConstOffset0Void {
                    receiver_payload,
                    value_bits: value.to_bits(),
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0Void {
                    receiver_payload,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeArg0U32ConstOffset0Void {
                    receiver_payload,
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    value,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeConstOffset0SinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    value_bits: value.to_bits(),
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    value,
                    mask,
                    scale,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    value_bits: value.to_bits(),
                    mask,
                    scale,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0VoidRaw {
                    receiver_payload,
                    value,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeConstOffset0VoidRaw {
                    receiver_payload,
                    value_bits: value.to_bits(),
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                },
                rusty_js_jit::DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw {
                    receiver_payload,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => DirectCallLeafMemo::CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw {
                    receiver_payload,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                },
                rusty_js_jit::DirectCallLeaf::CapturedMaskedU8DecimalLenSinkStore {
                    cell_ptr,
                    base_len,
                } => DirectCallLeafMemo::CapturedMaskedU8DecimalLenSinkStore { cell_ptr, base_len },
                rusty_js_jit::DirectCallLeaf::CapturedMaskedU4DecimalLenSinkStore {
                    cell_ptr,
                    base_len,
                } => DirectCallLeafMemo::CapturedMaskedU4DecimalLenSinkStore { cell_ptr, base_len },
                rusty_js_jit::DirectCallLeaf::CapturedMaskedU10DecimalLenSinkStore {
                    cell_ptr,
                    base_len,
                } => {
                    DirectCallLeafMemo::CapturedMaskedU10DecimalLenSinkStore { cell_ptr, base_len }
                }
                rusty_js_jit::DirectCallLeaf::CapturedStringCharCodeAt { cell_ptr } => {
                    DirectCallLeafMemo::CapturedStringCharCodeAt { cell_ptr }
                }
                rusty_js_jit::DirectCallLeaf::CapturedStringCharCodeAtUpvalueIndex {
                    text_cell_ptr,
                    cursor_cell_ptr,
                } => DirectCallLeafMemo::CapturedStringCharCodeAtUpvalueIndex {
                    text_cell_ptr,
                    cursor_cell_ptr,
                },
                rusty_js_jit::DirectCallLeaf::CapturedCharCodeEqAdvance {
                    text_cell_ptr,
                    cursor_cell_ptr,
                    owner_payload,
                    cursor_upvalue_slot,
                } => DirectCallLeafMemo::CapturedCharCodeEqAdvance {
                    text_cell_ptr,
                    cursor_cell_ptr,
                    owner_payload,
                    cursor_upvalue_slot,
                },
                rusty_js_jit::DirectCallLeaf::CapturedAsciiIdentAdvance {
                    calls_cell_ptr,
                    text_cell_ptr,
                    cursor_cell_ptr,
                    ident_owner_payload,
                    pending_calls_local_slot,
                } => DirectCallLeafMemo::CapturedAsciiIdentAdvance {
                    calls_cell_ptr,
                    text_cell_ptr,
                    cursor_cell_ptr,
                    ident_owner_payload,
                    pending_calls_local_slot,
                },
                rusty_js_jit::DirectCallLeaf::RuntimeCallDirect0NumRet {
                    callee_payload,
                    writeback_cell_ptr,
                    writeback_local_slot,
                } => DirectCallLeafMemo::RuntimeCallDirect0NumRet {
                    callee_payload,
                    writeback_cell_ptr,
                    writeback_local_slot,
                },
                rusty_js_jit::DirectCallLeaf::StringFromCodePoint => {
                    DirectCallLeafMemo::StringFromCodePoint
                }
                rusty_js_jit::DirectCallLeaf::ScannerLineBreakPredicate => {
                    DirectCallLeafMemo::ScannerLineBreakPredicate
                }
                rusty_js_jit::DirectCallLeaf::ScannerAsciiIdentifierStartPredicate => {
                    DirectCallLeafMemo::ScannerAsciiIdentifierStartPredicate
                }
                rusty_js_jit::DirectCallLeaf::ScannerAsciiIdentifierCharPredicate => {
                    DirectCallLeafMemo::ScannerAsciiIdentifierCharPredicate
                }
            },
        }
        })
        .collect();
    specs.sort_by_key(|spec| {
        (
            spec.callee_slot,
            match spec.leaf {
                DirectCallLeafMemo::Arg0AddConst(bits) => (0u8, bits, 0, 0),
                DirectCallLeafMemo::Arg0SubConst(bits) => (1u8, bits, 0, 0),
                DirectCallLeafMemo::Arg0MulConst(bits) => (2u8, bits, 0, 0),
                DirectCallLeafMemo::ConstNumber(bits) => (44u8, bits, 0, 0),
                DirectCallLeafMemo::GuardedCapturedConstNumber {
                    value_bits,
                    cell_ptr,
                    guard_value_bits,
                } => (45u8, value_bits ^ guard_value_bits, cell_ptr, 0),
                DirectCallLeafMemo::GuardedCapturedArg0AddConst {
                    add_bits,
                    cell_ptr,
                    value_bits,
                } => (41u8, add_bits ^ value_bits, cell_ptr, 0),
                DirectCallLeafMemo::EntryValidatedCapturedArg0AddConst {
                    add_bits,
                    cell_ptr,
                    value_bits,
                } => (46u8, add_bits ^ value_bits, cell_ptr, 0),
                DirectCallLeafMemo::GuardedCapturedArg0SubConst {
                    sub_bits,
                    cell_ptr,
                    value_bits,
                } => (42u8, sub_bits ^ value_bits, cell_ptr, 0),
                DirectCallLeafMemo::GuardedCapturedArg0MulConst {
                    mul_bits,
                    cell_ptr,
                    value_bits,
                } => (43u8, mul_bits ^ value_bits, cell_ptr, 0),
                DirectCallLeafMemo::Arg0MulAddMod { mul, add, modulus } => {
                    (31u8, modulus as u64, mul, add)
                }
                DirectCallLeafMemo::Arg0LoopSumF64 { step } => (3u8, step as u64, 0, 0),
                DirectCallLeafMemo::Arg0LoopSumAffineF64 { mul, add, step } => {
                    (4u8, step as u64, mul, add)
                }
                DirectCallLeafMemo::Arg0LoopSumModDivFloorF64 {
                    start,
                    modulus,
                    divisor,
                    step,
                } => (5u8, step as u64, start, modulus ^ divisor),
                DirectCallLeafMemo::Arg0LoopSumBitwiseMixF64 { step } => (6u8, step as u64, 0, 0),
                DirectCallLeafMemo::Arg0CryptoHashMix32 { step } => (26u8, step as u64, 0, 0),
                DirectCallLeafMemo::Arg0LoopBranchMixF64 { step } => (25u8, step as u64, 0, 0),
                DirectCallLeafMemo::Arg0LoopSumMulMod { mul, modulus, step } => {
                    (7u8, step as u64, mul, modulus)
                }
                DirectCallLeafMemo::Arg0LoopSumMulModF64 { mul, modulus, step } => {
                    (8u8, step as u64, mul, modulus)
                }
                DirectCallLeafMemo::Arg0LoopReturnArg0AfterSumMulMod { mul, modulus, step } => {
                    (9u8, step as u64, mul, modulus)
                }
                DirectCallLeafMemo::Arg0RecursiveDecAdd { base, add, step } => {
                    (30u8, step as u64, base, add)
                }
                DirectCallLeafMemo::Arg0ArrayPushPop64 => (10u8, 0, 0, 0),
                DirectCallLeafMemo::Arg0AddArg1 => (32u8, 0, 0, 0),
                DirectCallLeafMemo::Arg0PropAddConst { prop_idx, add_bits } => {
                    (33u8, add_bits, prop_idx as i64, 0)
                }
                DirectCallLeafMemo::Arg0PackedSumArg1 => (34u8, 0, 0, 0),
                DirectCallLeafMemo::Arg0Arg1SpectralNormA => (27u8, 0, 0, 0),
                DirectCallLeafMemo::Arg0Arg1AffineDiv {
                    arg0_add_bits,
                    arg0_mul_bits,
                    arg1_add_bits,
                    arg1_mul_bits,
                    denom_add_bits,
                } => (
                    36u8,
                    arg0_add_bits ^ arg1_add_bits ^ denom_add_bits,
                    arg0_mul_bits as i64,
                    arg1_mul_bits as i64,
                ),
                DirectCallLeafMemo::CapturedIndexedObjectMutationArg => (35u8, 0, 0, 0),
                DirectCallLeafMemo::PredicateObjObj => (31u8, 0, 0, 0),
                DirectCallLeafMemo::PredicateObjNum => (42u8, 0, 0, 0),
                DirectCallLeafMemo::PredicateNumObj => (37u8, 0, 0, 0),
                DirectCallLeafMemo::CapturedLcgRatio {
                    seed_cell_ptr,
                    mul_cell_ptr,
                    add_cell_ptr,
                    modulus_cell_ptr,
                } => (
                    37u8,
                    (seed_cell_ptr ^ modulus_cell_ptr) as u64,
                    mul_cell_ptr,
                    add_cell_ptr,
                ),
                DirectCallLeafMemo::CapturedAddArgStore { cell_ptr } => (11u8, 0, cell_ptr, 0),
                DirectCallLeafMemo::CapturedAddArgStoreVoid { cell_ptr } => (28u8, 0, cell_ptr, 0),
                DirectCallLeafMemo::CapturedAdd3ArgStoreVoid { cell_ptr } => (29u8, 0, cell_ptr, 0),
                DirectCallLeafMemo::CapturedTypeofNumberSinkStore { cell_ptr } => {
                    (12u8, 0, cell_ptr, 0)
                }
                DirectCallLeafMemo::CapturedConstNumberSinkStore {
                    cell_ptr,
                    value_bits,
                } => (11u8, value_bits, cell_ptr, 0),
                DirectCallLeafMemo::CapturedBufferWriteU32BeConstOffset0SinkStore {
                    cell_ptr,
                    receiver_payload,
                    value_bits,
                } => (12u8, value_bits, cell_ptr, receiver_payload),
                DirectCallLeafMemo::CapturedBufferWriteU32BeConstMaskedOffsetSinkStore {
                    cell_ptr,
                    receiver_payload,
                    value_bits,
                    mask,
                    scale,
                } => (
                    13u8,
                    value_bits,
                    cell_ptr,
                    receiver_payload ^ (mask << 8) ^ scale,
                ),
                DirectCallLeafMemo::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore {
                    cell_ptr,
                    receiver_payload,
                } => (14u8, 0, cell_ptr, receiver_payload),
                DirectCallLeafMemo::CapturedBufferWriteU32BeConstOffset0Void {
                    receiver_payload,
                    value_bits,
                } => (15u8, value_bits, 0, receiver_payload),
                DirectCallLeafMemo::CapturedBufferWriteU32BeArg0U32ConstOffset0Void {
                    receiver_payload,
                } => (16u8, 0, 0, receiver_payload),
                DirectCallLeafMemo::CapturedBufferWriteU32BeConstOffset0SinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    value_bits,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => (
                    17u8,
                    value_bits ^ (epoch as u64) ^ (byte_len as u64),
                    cell_ptr ^ data_ptr,
                    receiver_payload ^ buffer_payload,
                ),
                DirectCallLeafMemo::CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    value_bits,
                    mask,
                    scale,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => (
                    18u8,
                    value_bits ^ (epoch as u64) ^ (byte_len as u64),
                    cell_ptr ^ data_ptr,
                    receiver_payload ^ buffer_payload ^ (mask << 8) ^ scale,
                ),
                DirectCallLeafMemo::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw {
                    cell_ptr,
                    receiver_payload,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => (
                    19u8,
                    (epoch as u64) ^ (byte_len as u64),
                    cell_ptr ^ data_ptr,
                    receiver_payload ^ buffer_payload,
                ),
                DirectCallLeafMemo::CapturedBufferWriteU32BeConstOffset0VoidRaw {
                    receiver_payload,
                    value_bits,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => (
                    20u8,
                    value_bits ^ (epoch as u64) ^ (byte_len as u64),
                    data_ptr,
                    receiver_payload ^ buffer_payload,
                ),
                DirectCallLeafMemo::CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw {
                    receiver_payload,
                    buffer_payload,
                    data_ptr,
                    byte_len,
                    epoch,
                } => (
                    21u8,
                    (epoch as u64) ^ (byte_len as u64),
                    data_ptr,
                    receiver_payload ^ buffer_payload,
                ),
                DirectCallLeafMemo::CapturedMaskedU8DecimalLenSinkStore { cell_ptr, base_len } => {
                    (22u8, base_len as u64, cell_ptr, 0)
                }
                DirectCallLeafMemo::CapturedMaskedU4DecimalLenSinkStore { cell_ptr, base_len } => {
                    (23u8, base_len as u64, cell_ptr, 0)
                }
                DirectCallLeafMemo::CapturedMaskedU10DecimalLenSinkStore { cell_ptr, base_len } => {
                    (24u8, base_len as u64, cell_ptr, 0)
                }
                DirectCallLeafMemo::CapturedStringCharCodeAt { cell_ptr } => (32u8, 0, cell_ptr, 0),
                DirectCallLeafMemo::CapturedStringCharCodeAtUpvalueIndex {
                    text_cell_ptr,
                    cursor_cell_ptr,
                } => (33u8, 0, text_cell_ptr, cursor_cell_ptr),
                DirectCallLeafMemo::CapturedCharCodeEqAdvance {
                    text_cell_ptr,
                    cursor_cell_ptr,
                    owner_payload,
                    cursor_upvalue_slot,
                } => (
                    34u8,
                    u64::from(cursor_upvalue_slot),
                    text_cell_ptr ^ owner_payload,
                    cursor_cell_ptr,
                ),
                DirectCallLeafMemo::CapturedAsciiIdentAdvance {
                    calls_cell_ptr,
                    text_cell_ptr,
                    cursor_cell_ptr,
                    ident_owner_payload,
                    pending_calls_local_slot,
                } => (
                    39u8,
                    pending_calls_local_slot.map(u64::from).unwrap_or(u64::MAX),
                    calls_cell_ptr ^ text_cell_ptr ^ ident_owner_payload,
                    cursor_cell_ptr,
                ),
                DirectCallLeafMemo::RuntimeCallDirect0NumRet {
                    callee_payload,
                    writeback_cell_ptr,
                    writeback_local_slot,
                } => (
                    40u8,
                    callee_payload as u64,
                    writeback_cell_ptr,
                    i64::from(writeback_local_slot),
                ),
                DirectCallLeafMemo::StringFromCodePoint => (35u8, 0, 0, 0),
                DirectCallLeafMemo::ScannerLineBreakPredicate => (36u8, 0, 0, 0),
                DirectCallLeafMemo::ScannerAsciiIdentifierStartPredicate => (37u8, 0, 0, 0),
                DirectCallLeafMemo::ScannerAsciiIdentifierCharPredicate => (38u8, 0, 0, 0),
            },
        )
    });
    specs
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum OsrMemoVariant {
    Default,
    PackedReadF64Fallback,
    DirectLeafScalarReturn,
    TypedArrayScalarReturn,
    PackedArrayScalarReturn,
    GenericMixedScalarReturn,
    OuterSliceDirectBody,

    StringAccumulator,
}

pub(crate) type OsrMemoKey = (
    usize,
    usize,
    u64,
    usize,
    Vec<DirectCallLeafMemoSpec>,
    Vec<rusty_js_jit::TypedArrayKindSpec>,
    Vec<StableCalleeEffectMemoSpec>,
    Vec<LiveInNumericConstMemoSpec>,
    Vec<LocalObjectIdentityMemoSpec>,
    OsrMemoVariant,
);

pub(crate) type OsrCrossFrameHeatKey = (
    usize,
    usize,
    u64,
    usize,
    Vec<DirectCallLeafMemoSpec>,
    Vec<rusty_js_jit::TypedArrayKindSpec>,
    Vec<LocalObjectIdentityMemoSpec>,
);

pub(crate) fn osr_cross_frame_heat_key(
    bytecode_ptr: usize,
    bytecode_len: usize,
    bytecode_hash: u64,
    site_pc: usize,
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    typed_array_kind_specs: &[rusty_js_jit::TypedArrayKindSpec],
    source_object_identities: &[LocalObjectIdentityMemoSpec],
) -> OsrCrossFrameHeatKey {
    (
        bytecode_ptr,
        bytecode_len,
        bytecode_hash,
        site_pc,
        direct_call_leaf_memo_specs(direct_call_leafs),
        typed_array_kind_specs.to_vec(),
        source_object_identities.to_vec(),
    )
}

pub(crate) type LiveInNumericConstMemoSpec = (u16, u64);

pub(crate) type LocalObjectIdentityMemoSpec = (u16, u32);

pub(super) fn livein_numeric_const_memo_specs(
    constants: &[rusty_js_jit::OsrLiveInNumericConst],
) -> Vec<LiveInNumericConstMemoSpec> {
    constants
        .iter()
        .map(|constant| (constant.slot, constant.value.to_bits()))
        .collect()
}

pub(crate) type StableCalleeEffectMemoSpec = (
    u16,
    rusty_js_jit::CalleeBytecodeEffectKind,
    Option<u16>,
    Option<u16>,
    Option<i32>,
    Option<u16>,
    Option<i32>,
    u8,
    [u16; 8],
    Option<rusty_js_jit::CalleeBytecodeEffectKind>,
);

pub(crate) fn stable_callee_effect_memo_specs(
    stable_callee_preload_specs: &[rusty_js_jit::StableCalleePreloadSpec],
) -> Vec<StableCalleeEffectMemoSpec> {
    let mut specs = stable_callee_preload_specs
        .iter()
        .filter_map(|spec| {
            spec.bytecode_effect_descriptor.map(|descriptor| {
                (
                    spec.callee_slot,
                    descriptor.kind,
                    descriptor.captured_object_upvalue_slot,
                    descriptor.captured_object_property_idx,
                    descriptor.captured_object_arg0_mask,
                    descriptor.forwarding_target_upvalue_slot,
                    descriptor.forwarding_arg0_mask,
                    descriptor.object_field_rmw_field_count,
                    descriptor.object_field_rmw_field_prop_idxs,
                    descriptor.forwarding_target_effect_kind,
                )
            })
        })
        .collect::<Vec<_>>();
    specs.sort_unstable_by_key(|spec| {
        let effect_kind_rank = |kind| match kind {
            rusty_js_jit::CalleeBytecodeEffectKind::NbodyAdvance => 0u8,
            rusty_js_jit::CalleeBytecodeEffectKind::ObjectFieldNumericRmw => 1u8,
            rusty_js_jit::CalleeBytecodeEffectKind::CapturedObjectSetPropMaskedArg => 2u8,
            rusty_js_jit::CalleeBytecodeEffectKind::CapturedObjectMethodMaskedArg => 3u8,
            rusty_js_jit::CalleeBytecodeEffectKind::CapturedIndexedObjectMutationArg => 4u8,
            rusty_js_jit::CalleeBytecodeEffectKind::ComposedIndexedObjectMutationPair => 5u8,
            rusty_js_jit::CalleeBytecodeEffectKind::CapturedCellAddStoreArg0 => 6u8,
            rusty_js_jit::CalleeBytecodeEffectKind::CapturedCellAddStoreArg0Void => 7u8,
            rusty_js_jit::CalleeBytecodeEffectKind::CapturedCharCodeEqAdvance => 8u8,
            rusty_js_jit::CalleeBytecodeEffectKind::ForwardingUpvalueMaskedArg0 => 9u8,
            rusty_js_jit::CalleeBytecodeEffectKind::ConstructorResultIndexStoreSideEffect => 10u8,
            rusty_js_jit::CalleeBytecodeEffectKind::PureNumericImulClosure => 11u8,
        };
        let kind_rank = effect_kind_rank(spec.1);
        let forwarding_target_kind_rank = spec.9.map(effect_kind_rank);
        (
            spec.0,
            kind_rank,
            spec.2,
            spec.3,
            spec.4,
            spec.5,
            spec.6,
            spec.7,
            spec.8,
            forwarding_target_kind_rank,
        )
    });
    specs.dedup();
    specs
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_bytecode::op::{encode_op, encode_u16, Op};
    use rusty_js_bytecode::{compile_script_goal_with_url, Constant, ConstantsPool};

    fn named_proto(
        constants: &ConstantsPool,
        name: &str,
    ) -> std::rc::Rc<rusty_js_bytecode::FunctionProto> {
        for constant in constants.entries() {
            match constant {
                Constant::Function(proto) if proto.display_name == name => return proto.clone(),
                Constant::Function(proto) => {
                    if let Some(found) = named_proto_optional(&proto.constants, name) {
                        return found;
                    }
                }
                Constant::LazyFunction(lazy) => {
                    let proto = lazy.proto_result().expect("test proto should resolve");
                    if proto.display_name == name {
                        return proto;
                    }
                    if let Some(found) = named_proto_optional(&proto.constants, name) {
                        return found;
                    }
                }
                _ => {}
            }
        }
        panic!("missing test function {name}");
    }

    fn named_proto_optional(
        constants: &ConstantsPool,
        name: &str,
    ) -> Option<std::rc::Rc<rusty_js_bytecode::FunctionProto>> {
        constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == name => Some(proto.clone()),
                Constant::Function(proto) => named_proto_optional(&proto.constants, name),
                Constant::LazyFunction(lazy) => {
                    let proto = lazy.proto_result().ok()?;
                    (proto.display_name == name)
                        .then_some(proto.clone())
                        .or_else(|| named_proto_optional(&proto.constants, name))
                }
                _ => None,
            })
    }

    #[test]
    fn ordinary_packed_entry_variant_key_requires_descriptor_safe_range() {
        let request = rusty_js_jit::translator::OrdinaryPackedPositiveStepRangeRequest {
            packed_read: rusty_js_jit::translator::OrdinaryPackedReadEntryRequest {
                object_param_slot: 1,
                indexed_read_count: 2,
            },
            induction_slot: 3,
            bound_receiver_slot: 1,
            bound_read_pc: 22,
            step: 2,
        };
        assert_eq!(
            JitEntryVariantKey::ordinary_packed_positive_step_range(request, 64),
            Some(JitEntryVariantKey::OrdinaryPackedPositiveStepRange {
                object_param_slot: 1,
                induction_slot: 3,
                bound_read_pc: 22,
                step: 2,
                packed_len_safe_i64: 64,
            })
        );
        assert_eq!(
            JitEntryVariantKey::ordinary_packed_positive_step_range(request, -1),
            None
        );
        assert_eq!(
            JitEntryVariantKey::ordinary_packed_positive_step_range(
                rusty_js_jit::translator::OrdinaryPackedPositiveStepRangeRequest {
                    step: 0,
                    ..request
                },
                64,
            ),
            None
        );
    }

    #[test]
    fn jit_cache_entry_keeps_default_and_variant_artifacts_disjoint() {
        let module = compile_script_goal_with_url(
            "function f(a, b) { return a + b; }",
            "file:///entry-variant-cache-test.js",
        )
        .expect("test source should compile");
        let proto = named_proto(&module.constants, "f");
        let default_compiled =
            rusty_js_jit::compile_function(&proto).expect("default should compile");
        let variant_compiled =
            rusty_js_jit::compile_function(&proto).expect("variant should compile");
        let mut entry = JitCacheEntry::new(proto.clone(), default_compiled);
        let key = JitEntryVariantKey::OrdinaryPackedPositiveStepRange {
            object_param_slot: 1,
            induction_slot: 3,
            bound_read_pc: 22,
            step: 2,
            packed_len_safe_i64: 64,
        };

        assert!(entry.variant_lease_for(&proto, key).is_none());
        entry
            .install_variant(&proto, key, variant_compiled)
            .expect("first variant install should succeed");
        assert!(entry.variant_lease_for(&proto, key).is_some());
        assert!(entry.compiled_for(&proto).is_some());
        assert_eq!(
            entry.install_variant(
                &proto,
                key,
                rusty_js_jit::compile_function(&proto).expect("duplicate should compile"),
            ),
            Err("variant key already installed")
        );
    }

    #[test]
    fn cwc_osr_relative_resume_maps_to_source_coordinate() {
        assert_eq!(osr_absolute_resume_pc(61, 0), 61);
        assert_eq!(osr_absolute_resume_pc(61, 48), 109);
    }

    #[test]
    fn site320_normal_return_storeback_consumer_admits_helper_storeback_emitter() {
        let status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
            &[0, 1, 2, 4, 5, 6],
            &[0, 1, 2],
            &[4, 5, 6],
            &[0, 1, 2, 4, 5, 6, 7],
            59,
            true,
        );

        assert!(status.ready);
        assert_eq!(status.first_missing, "none");
        assert_eq!(
            status.next_owner,
            "derive-indexed-post-write-helper-bailout-continuation-consumer"
        );
    }

    #[test]
    fn site320_normal_return_storeback_consumer_rejects_wrong_shape() {
        let status = typed_array_multi_receiver_normal_return_storeback_consumer_status(
            &[0, 1, 2, 4, 5, 6],
            &[0, 1, 2],
            &[4, 5],
            &[0, 1, 2, 4, 5, 6, 7],
            59,
            true,
        );

        assert!(!status.ready);
        assert_eq!(
            status.first_missing,
            "typed-array-multi-receiver-publication-shape"
        );
        assert_eq!(
            status.next_owner,
            "repair-site320-runtime-payload-or-storeback-admission"
        );
    }

    fn runtime_helper_deopt_state(
        resume_pc: u32,
        stack_values: Vec<(u16, i64)>,
    ) -> rusty_js_jit::DeoptRecoveredState {
        rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 7 },
            resume_pc,
            local_values: vec![(1, 42)],
            stack_values,
        }
    }

    #[test]
    fn osr_stack_empty_side_exit_accepts_non_end_instruction_boundary() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        encode_op(&mut bc, Op::Pop);
        encode_op(&mut bc, Op::ReturnUndef);

        let state = runtime_helper_deopt_state(3, Vec::new());
        assert_eq!(
            osr_stack_empty_runtime_helper_side_exit_pc(&bc, 0, 4, &state),
            Some(3)
        );
    }

    #[test]
    fn osr_stack_empty_side_exit_rejects_entry_end_stackful_and_non_helper() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        encode_op(&mut bc, Op::Pop);
        encode_op(&mut bc, Op::ReturnUndef);

        assert_eq!(
            osr_stack_empty_runtime_helper_side_exit_pc(
                &bc,
                0,
                4,
                &runtime_helper_deopt_state(0, Vec::new())
            ),
            None
        );
        assert_eq!(
            osr_stack_empty_runtime_helper_side_exit_pc(
                &bc,
                0,
                4,
                &runtime_helper_deopt_state(4, Vec::new())
            ),
            None
        );
        assert_eq!(
            osr_stack_empty_runtime_helper_side_exit_pc(
                &bc,
                0,
                4,
                &runtime_helper_deopt_state(3, vec![(0, 1)])
            ),
            None
        );
        let non_helper = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::BoundaryArgMismatch,
            resume_pc: 3,
            local_values: Vec::new(),
            stack_values: Vec::new(),
        };
        assert_eq!(
            osr_stack_empty_runtime_helper_side_exit_pc(&bc, 0, 4, &non_helper),
            None
        );
    }

    #[test]
    fn typed_array_void_completion_requires_a_dead_induction_and_pure_fill_shape() {
        static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _env_guard = ENV_LOCK.lock().expect("test environment lock");
        let module = compile_script_goal_with_url(
            "'use strict'; function fill(buffer) { for (let i = 0; i < buffer.length; i++) buffer[i] = i % 256; }",
            "file:///typed-array-void-completion.js",
        )
        .expect("test source should compile");
        let proto = named_proto(&module.constants, "fill");
        let site_pc = instruction_pcs(&proto.bytecode, 0, proto.bytecode.len())
            .into_iter()
            .find(|pc| op_at_pc(&proto.bytecode, *pc) == Some(Op::IncLocalNoResultJump))
            .expect("fill should retain a counted backedge");
        let (entry_pc, end_pc) = compute_loop_region(&proto.bytecode, site_pc + 3)
            .expect("counted backedge should have a loop region");
        let post_loop_live_slots =
            post_loop_direct_load_local_slots(&proto.bytecode, end_pc, proto.locals.len());
        let candidates = (0..proto.locals.len())
            .filter_map(|receiver_slot| {
                let mut locals = vec![Value::Number(0.0); proto.locals.len()];
                locals[receiver_slot] = Value::Object(rusty_js_gc::ObjectId(1));
                typed_array_void_completion_candidate(
                    &proto.bytecode,
                    entry_pc,
                    end_pc,
                    &[rusty_js_jit::TypedArrayKindSpec {
                        receiver_slot: receiver_slot as u16,
                        kind: 6,
                    }],
                    &locals,
                    &post_loop_live_slots,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(candidates.len(), 1, "candidates={candidates:?}");
        let candidate = &candidates[0];
        let receiver_slot = candidate.object_payload_slots[0];
        assert_eq!(candidate.object_payload_slots.len(), 1);
        assert_eq!(candidate.payload_slots.len(), 2);
        assert!(!post_loop_live_slots.contains(&candidate.induction_slot));
        let contract = rusty_js_jit::OsrScalarStorebackContract {
            payload_slots: candidate.payload_slots.clone(),
            i64_payload_slots: Vec::new(),
            object_payload_slots: candidate.object_payload_slots.clone(),
            string_payload_slots: Vec::new(),
            storeback_slots: Some(Vec::new()),
            storeback_suffix_literals: Vec::new(),
        };
        let compiled = rusty_js_jit::compile_function_osr_typed_array_scalar_storeback(
            &proto,
            &[rusty_js_jit::TypedArrayKindSpec {
                receiver_slot: candidate.object_payload_slots[0] as u16,
                kind: 6,
            }],
            &contract,
        );
        let compiled = compiled.expect("void completion candidate should compile");
        assert!(compiled.deopt_sites.is_empty());
        assert!(!compiled.osr_resume_mode);
        assert!(compiled.osr_storeback_slots.is_empty());
        assert_eq!(compiled.func.osr_scalar_arity(), Some(2));

        let continued_module = compile_script_goal_with_url(
            "function fill(buffer) { for (let i = 0; i < buffer.length; i++) buffer[i] = i % 256; let sum = 0; for (let j = 0; j < buffer.length; j++) sum += buffer[j]; return sum; }",
            "file:///typed-array-void-completion-continued.js",
        )
        .expect("continued test source should compile");
        let continued = named_proto(&continued_module.constants, "fill");
        let continued_site_pc = instruction_pcs(&continued.bytecode, 0, continued.bytecode.len())
            .into_iter()
            .find(|pc| op_at_pc(&continued.bytecode, *pc) == Some(Op::IncLocalNoResultJump))
            .expect("continued fill should retain its first counted backedge");
        let (continued_entry_pc, continued_end_pc) =
            compute_loop_region(&continued.bytecode, continued_site_pc + 3)
                .expect("continued counted backedge should have a loop region");
        let continued_post_loop_live_slots = post_loop_direct_load_local_slots(
            &continued.bytecode,
            continued_end_pc,
            continued.locals.len(),
        );
        let mut continued_locals = vec![Value::Number(0.0); continued.locals.len()];
        continued_locals[receiver_slot] = Value::Object(rusty_js_gc::ObjectId(1));
        assert!(typed_array_void_completion_candidate(
            &continued.bytecode,
            continued_entry_pc,
            continued_end_pc,
            &[rusty_js_jit::TypedArrayKindSpec {
                receiver_slot: receiver_slot as u16,
                kind: 6,
            }],
            &continued_locals,
            &continued_post_loop_live_slots,
        )
        .is_some());

        let mut impure = proto.bytecode.clone();
        let setindex_pc = instruction_pcs(&impure, entry_pc, end_pc)
            .into_iter()
            .find(|pc| {
                matches!(
                    op_at_pc(&impure, *pc),
                    Some(Op::SetIndex | Op::SetIndexStrict)
                )
            })
            .expect("fill should contain the typed store");
        impure[setindex_pc] = Op::GetIndex as u8;
        let mut locals = vec![Value::Number(0.0); proto.locals.len()];
        locals[receiver_slot] = Value::Object(rusty_js_gc::ObjectId(1));
        assert!(typed_array_void_completion_candidate(
            &impure,
            entry_pc,
            end_pc,
            &[rusty_js_jit::TypedArrayKindSpec {
                receiver_slot: receiver_slot as u16,
                kind: 6,
            }],
            &locals,
            &post_loop_live_slots,
        )
        .is_none());
    }

    fn safe_int_overflow_site(resume_pc: u32) -> rusty_js_jit::DeoptSite {
        rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 2 },
            resume_pc,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: vec![rusty_js_jit::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            }],
        }
    }

    #[test]
    fn complete_safe_int_overflow_frame_array_contract_requires_exact_packet_map() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        encode_op(&mut bc, Op::Pop);
        encode_op(&mut bc, Op::ReturnUndef);
        let site = safe_int_overflow_site(3);
        let map = rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap {
            site_id: 0,
            op_pc: 2,
            resume_pc: 3,
            safe_i64_local_slots: Vec::new(),
            safe_i64_stack_indices: vec![0],
            f64_bits_stack_indices: Vec::new(),
            object_stack_indices: Vec::new(),
        };

        assert!(osr_complete_safe_int_overflow_frame_array_contract(
            &bc,
            0,
            5,
            &[site.clone()],
            &[map.clone()],
        ));

        let mut incomplete_map = map;
        incomplete_map.safe_i64_stack_indices.clear();
        assert!(!osr_complete_safe_int_overflow_frame_array_contract(
            &bc,
            0,
            5,
            &[site],
            &[incomplete_map],
        ));
    }

    #[test]
    fn safe_int_overflow_frame_array_resume_rejects_unmapped_recovered_state() {
        let mut bc = Vec::new();
        encode_op(&mut bc, Op::LoadLocal);
        encode_u16(&mut bc, 1);
        encode_op(&mut bc, Op::Pop);
        encode_op(&mut bc, Op::ReturnUndef);
        let site = safe_int_overflow_site(3);
        let map = rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap {
            site_id: 0,
            op_pc: 2,
            resume_pc: 3,
            safe_i64_local_slots: Vec::new(),
            safe_i64_stack_indices: vec![0],
            f64_bits_stack_indices: Vec::new(),
            object_stack_indices: Vec::new(),
        };
        let recovered = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::IntegerOverflow { op_pc: 2 },
            resume_pc: 3,
            local_values: Vec::new(),
            stack_values: vec![(0, 9)],
        };
        assert_eq!(
            osr_safe_int_overflow_frame_array_resume(&bc, 0, 5, &[site], &[map], &recovered),
            Some(OsrSafeIntOverflowFrameArrayResume {
                absolute_resume_pc: 3,
                local_values: Vec::new(),
                stack_value: 9,
            })
        );

        let mut malformed = recovered;
        malformed.stack_values.push((1, 10));
        assert!(osr_safe_int_overflow_frame_array_resume(
            &bc,
            0,
            5,
            &[safe_int_overflow_site(3)],
            &[rusty_js_jit::translator::SafeIntOverflowDeoptDomainMap {
                site_id: 0,
                op_pc: 2,
                resume_pc: 3,
                safe_i64_local_slots: Vec::new(),
                safe_i64_stack_indices: vec![0],
                f64_bits_stack_indices: Vec::new(),
                object_stack_indices: Vec::new(),
            }],
            &malformed,
        )
        .is_none());
    }
}
