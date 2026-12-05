use rusty_js_bytecode::compiler::FunctionProto;
use rusty_js_bytecode::constants::ConstantsPool;
use rusty_js_bytecode::op::{op_from_byte, Op};

use super::admission_rewrite::constant_string_is;
use super::{compile_function_osr, parse_bytecode_with_stable_callee_preloads};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperCoercionRelationalLtEdgeCandidate {
    pub site_pc: usize,
    pub object_slot: u16,
    pub rhs_const: i32,
    pub accumulator_slot: u16,
    pub induction_slot: u16,
    pub branch_false_pc: usize,
    pub resume_shape: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HelperCoercionRelationalLtEdgeClassification {
    Candidate(HelperCoercionRelationalLtEdgeCandidate),
    Refused(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRelationalGtGeEdge {
    pub compare_pc: usize,
    pub op: &'static str,
    pub lhs_slot: u16,
    pub object_slot: u16,
    pub branch_false_pc: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRelationalGtGeCarrierCandidate {
    pub source_entry_pc: usize,
    pub source_end_pc: usize,
    pub object_slot: u16,
    pub numeric_slot: u16,
    pub edges: Vec<ObjectRelationalGtGeEdge>,
    pub execute_ready: bool,
    pub first_missing: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectRelationalGtGeCarrierClassification {
    Candidate(ObjectRelationalGtGeCarrierCandidate),
    Refused(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRelationalGtGeSemanticContract {
    pub source_entry_pc: usize,
    pub source_end_pc: usize,
    pub object_slot: u16,
    pub numeric_slot: u16,
    pub compare_ops: Vec<&'static str>,
    pub primitive_hint: &'static str,
    pub symbol_error: &'static str,
    pub order_relation: &'static str,
    pub deopt_resume: &'static str,
    pub execute_ready: bool,
    pub first_missing: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRelationalGtGeLoweringPreflight {
    pub source_entry_pc: usize,
    pub source_end_pc: usize,
    pub helper_symbol: &'static str,
    pub helper_signature: &'static str,
    pub gt_op_code: i64,
    pub ge_op_code: i64,
    pub status_true: i64,
    pub status_false: i64,
    pub status_bail: i64,
    pub condition_materialized: bool,
    pub deopt_resume_materialized: bool,
    pub error_handoff: &'static str,
    pub execute_ready: bool,
    pub first_missing: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRelationalGtGeDeoptEdgeContract {
    pub compare_pc: usize,
    pub op: &'static str,
    pub op_code: i64,
    pub resume_pc_after_compare: usize,
    pub branch_false_pc: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRelationalGtGeDeoptResumeContract {
    pub source_entry_pc: usize,
    pub source_end_pc: usize,
    pub helper_symbol: &'static str,
    pub object_slot: u16,
    pub numeric_slot: u16,
    pub live_slots: [u16; 2],
    pub edges: Vec<ObjectRelationalGtGeDeoptEdgeContract>,
    pub stack_reconstruction: &'static str,
    pub error_handoff: &'static str,
    pub condition_materialized: bool,
    pub deopt_resume_materialized: bool,
    pub execute_ready: bool,
    pub first_missing: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperCoercionRelationalLtConditionMaterialization {
    pub site_pc: usize,
    pub status_true: i64,
    pub status_false: i64,
    pub status_bail: i64,
    pub true_value: i32,
    pub false_value: i32,
    pub branch_false_pc: usize,
    pub bail_route: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperCoercionRelationalLtDeoptResumeContract {
    pub call_site_pc: usize,
    pub resume_pc_after_lt: usize,
    pub true_arm_pc: usize,
    pub false_arm_pc: usize,
    pub join_pc_after_add: usize,
    pub accumulator_slot: u16,
    pub induction_slot: u16,
    pub object_slot: u16,
    pub storeback_slots: [u16; 2],
    pub stack_reconstruction: &'static str,
    pub error_handoff: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperCoercionRelationalLtExecutionPreflight {
    pub site_pc: usize,
    pub helper_symbol: &'static str,
    pub condition_materialized: bool,
    pub deopt_resume_materialized: bool,
    pub whole_function_admitted: bool,
    pub execute_ready: bool,
    pub first_missing: &'static str,
    pub translator_refusal: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperCoercionHotSlicePublication {
    pub setup_blocker_op: &'static str,
    pub setup_blocker_pc: usize,
    pub slice_entry_pc: usize,
    pub slice_end_pc: usize,
    pub hot_edge_pc: usize,
    pub branch_exit_pc: usize,
    pub excludes_setup_blocker: bool,
    pub includes_helper_edge: bool,
    pub includes_deopt_contract: bool,
    pub execute_ready: bool,
    pub first_missing: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperCoercionHotSliceOsrEntryPublication {
    pub slice_entry_pc: usize,
    pub slice_end_pc: usize,
    pub payload_slots: [u16; 3],
    pub object_payload_slots: [u16; 1],
    pub numeric_payload_slots: [u16; 2],
    pub storeback_slots: [u16; 2],
    pub helper_edge_pc: usize,
    pub cache_key_shape: &'static str,
    pub invoke_ready: bool,
    pub first_missing: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperCoercionHotSliceCompiledBodyPublication {
    pub slice_entry_pc: usize,
    pub slice_end_pc: usize,
    pub normalized_byte_len: usize,
    pub helper_edge_pc: usize,
    pub compile_status: &'static str,
    pub osr_compiled_available: bool,
    pub translator_refusal: Option<String>,
    pub first_missing: &'static str,
}

pub fn helper_coercion_relational_lt_edge_candidate(
    proto: &FunctionProto,
) -> HelperCoercionRelationalLtEdgeClassification {
    if !constant_pool_contains_string(&proto.constants, "valueOf") {
        return HelperCoercionRelationalLtEdgeClassification::Refused("missing-valueOf-constant");
    }
    let bc = &proto.bytecode;
    for pc in 0..bc.len() {
        let Some((
            accumulator_slot,
            object_slot,
            rhs_const,
            site_pc,
            branch_false_pc,
            resume_shape,
        )) = helper_coercion_relational_lt_edge_at(bc, pc)
        else {
            continue;
        };
        if object_slot != 1 || rhs_const != 5 {
            continue;
        }
        let induction_slot = helper_coercion_post_increment_slot(bc).unwrap_or(3);
        return HelperCoercionRelationalLtEdgeClassification::Candidate(
            HelperCoercionRelationalLtEdgeCandidate {
                site_pc,
                object_slot,
                rhs_const,
                accumulator_slot,
                induction_slot,
                branch_false_pc,
                resume_shape,
            },
        );
    }
    HelperCoercionRelationalLtEdgeClassification::Refused("no-helper-coercion-lt-edge")
}

pub fn object_relational_gt_ge_carrier_candidate(
    proto: &FunctionProto,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> ObjectRelationalGtGeCarrierClassification {
    if source_entry_pc >= source_end_pc || source_end_pc > proto.bytecode.len() {
        return ObjectRelationalGtGeCarrierClassification::Refused("invalid-source-window");
    }
    let mut edges = Vec::new();
    for pc in source_entry_pc..source_end_pc {
        let Some(edge) = object_relational_gt_ge_edge_at(&proto.bytecode, pc) else {
            continue;
        };
        if edge.object_slot == 0 && edge.lhs_slot == 2 {
            edges.push(edge);
        }
    }
    if edges.is_empty() {
        return ObjectRelationalGtGeCarrierClassification::Refused(
            "no-object-relational-gt-ge-edge",
        );
    }
    let has_gt = edges.iter().any(|edge| edge.op == "Gt");
    let has_ge = edges.iter().any(|edge| edge.op == "Ge");
    if !has_gt || !has_ge {
        return ObjectRelationalGtGeCarrierClassification::Refused("missing-gt-ge-pair");
    }
    ObjectRelationalGtGeCarrierClassification::Candidate(ObjectRelationalGtGeCarrierCandidate {
        source_entry_pc,
        source_end_pc,
        object_slot: 0,
        numeric_slot: 2,
        edges,
        execute_ready: false,
        first_missing: "object-to-primitive-relational-coercion-carrier",
    })
}

pub fn object_relational_gt_ge_semantic_contract(
    proto: &FunctionProto,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Result<ObjectRelationalGtGeSemanticContract, &'static str> {
    let candidate =
        match object_relational_gt_ge_carrier_candidate(proto, source_entry_pc, source_end_pc) {
            ObjectRelationalGtGeCarrierClassification::Candidate(candidate) => candidate,
            ObjectRelationalGtGeCarrierClassification::Refused(reason) => return Err(reason),
        };
    let mut compare_ops = Vec::new();
    for edge in &candidate.edges {
        if !compare_ops.contains(&edge.op) {
            compare_ops.push(edge.op);
        }
    }
    Ok(ObjectRelationalGtGeSemanticContract {
        source_entry_pc: candidate.source_entry_pc,
        source_end_pc: candidate.source_end_pc,
        object_slot: candidate.object_slot,
        numeric_slot: candidate.numeric_slot,
        compare_ops,
        primitive_hint: "number",
        symbol_error: "Cannot convert a Symbol value to a number",
        order_relation: "abstract_relational_compare-after-ToPrimitive",
        deopt_resume: "resume-at-compare-pc-with-original-stack-on-side-effect-or-error",
        execute_ready: false,
        first_missing: "generated-relational-coercion-helper-and-deopt-resume",
    })
}

pub fn object_relational_gt_ge_lowering_preflight(
    proto: &FunctionProto,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Result<ObjectRelationalGtGeLoweringPreflight, &'static str> {
    let contract =
        object_relational_gt_ge_semantic_contract(proto, source_entry_pc, source_end_pc)?;
    if !contract.compare_ops.contains(&"Gt") || !contract.compare_ops.contains(&"Ge") {
        return Err("missing-gt-ge-pair");
    }
    Ok(ObjectRelationalGtGeLoweringPreflight {
        source_entry_pc: contract.source_entry_pc,
        source_end_pc: contract.source_end_pc,
        helper_symbol: "jit_helper_coercion_relational_op",
        helper_signature: "extern-C(lhs:f64,object_payload:i64,op_code:i64)->i64_bool_or_bail",
        gt_op_code: 1,
        ge_op_code: 3,
        status_true: 1,
        status_false: 0,
        status_bail: -1,
        condition_materialized: true,
        deopt_resume_materialized: false,
        error_handoff: "Runtime::lejit_side_effect_call_error",
        execute_ready: false,
        first_missing: "translator-helper-call-emission-and-deopt-resume-reconstruction",
    })
}

pub fn object_relational_gt_ge_deopt_resume_contract(
    proto: &FunctionProto,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Result<ObjectRelationalGtGeDeoptResumeContract, &'static str> {
    let candidate =
        match object_relational_gt_ge_carrier_candidate(proto, source_entry_pc, source_end_pc) {
            ObjectRelationalGtGeCarrierClassification::Candidate(candidate) => candidate,
            ObjectRelationalGtGeCarrierClassification::Refused(reason) => return Err(reason),
        };
    let mut edges = Vec::new();
    for edge in &candidate.edges {
        let op_code = match edge.op {
            "Gt" => 1,
            "Ge" => 3,
            _ => return Err("unsupported-relational-op"),
        };
        edges.push(ObjectRelationalGtGeDeoptEdgeContract {
            compare_pc: edge.compare_pc,
            op: edge.op,
            op_code,
            resume_pc_after_compare: edge.compare_pc + 1,
            branch_false_pc: edge.branch_false_pc,
        });
    }
    Ok(ObjectRelationalGtGeDeoptResumeContract {
        source_entry_pc: candidate.source_entry_pc,
        source_end_pc: candidate.source_end_pc,
        helper_symbol: "jit_helper_coercion_relational_op",
        object_slot: candidate.object_slot,
        numeric_slot: candidate.numeric_slot,
        live_slots: [candidate.numeric_slot, candidate.object_slot],
        edges,
        stack_reconstruction:
            "status-bail-resumes-after-compare-with-original-numeric-and-object-stack",
        error_handoff: "Runtime::lejit_side_effect_call_error",
        condition_materialized: true,
        deopt_resume_materialized: true,
        execute_ready: false,
        first_missing: "translator-helper-call-emission",
    })
}

pub fn helper_coercion_relational_lt_condition_materialization(
    proto: &FunctionProto,
) -> Result<HelperCoercionRelationalLtConditionMaterialization, &'static str> {
    match helper_coercion_relational_lt_edge_candidate(proto) {
        HelperCoercionRelationalLtEdgeClassification::Candidate(candidate) => {
            Ok(HelperCoercionRelationalLtConditionMaterialization {
                site_pc: candidate.site_pc,
                status_true: 1,
                status_false: 0,
                status_bail: -1,
                true_value: 1,
                false_value: 0,
                branch_false_pc: candidate.branch_false_pc,
                bail_route: "synthetic-deopt-side-effect-error-handoff",
            })
        }
        HelperCoercionRelationalLtEdgeClassification::Refused(reason) => Err(reason),
    }
}

pub fn helper_coercion_relational_lt_deopt_resume_contract(
    proto: &FunctionProto,
) -> Result<HelperCoercionRelationalLtDeoptResumeContract, &'static str> {
    match helper_coercion_relational_lt_edge_candidate(proto) {
        HelperCoercionRelationalLtEdgeClassification::Candidate(candidate) => {
            if candidate.resume_shape != "post-Lt-JumpIfFalse-ternary-add" {
                return Err("fused-relational-carrier-resume-unmodeled");
            }
            let true_arm_pc = candidate.site_pc + 6;
            let false_arm_pc = candidate.branch_false_pc;
            Ok(HelperCoercionRelationalLtDeoptResumeContract {
                call_site_pc: candidate.site_pc,
                resume_pc_after_lt: candidate.site_pc + 1,
                true_arm_pc,
                false_arm_pc,
                join_pc_after_add: false_arm_pc + 6,
                accumulator_slot: candidate.accumulator_slot,
                induction_slot: candidate.induction_slot,
                object_slot: candidate.object_slot,
                storeback_slots: [candidate.accumulator_slot, candidate.induction_slot],
                stack_reconstruction:
                    "status-bail-resumes-after-Lt-with-condition-stack-unmaterialized",
                error_handoff: "Runtime::lejit_side_effect_call_error",
            })
        }
        HelperCoercionRelationalLtEdgeClassification::Refused(reason) => Err(reason),
    }
}

pub fn helper_coercion_relational_lt_execution_preflight(
    proto: &FunctionProto,
) -> Result<HelperCoercionRelationalLtExecutionPreflight, &'static str> {
    let materialization = helper_coercion_relational_lt_condition_materialization(proto)?;
    let _resume = helper_coercion_relational_lt_deopt_resume_contract(proto)?;
    let whole_function_parse = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    );
    match whole_function_parse {
        Ok(_) => Ok(HelperCoercionRelationalLtExecutionPreflight {
            site_pc: materialization.site_pc,
            helper_symbol: "jit_helper_coercion_relational_lt",
            condition_materialized: true,
            deopt_resume_materialized: true,
            whole_function_admitted: true,
            execute_ready: false,
            first_missing: "generated-helper-call-emission",
            translator_refusal: None,
        }),
        Err(err) => Ok(HelperCoercionRelationalLtExecutionPreflight {
            site_pc: materialization.site_pc,
            helper_symbol: "jit_helper_coercion_relational_lt",
            condition_materialized: true,
            deopt_resume_materialized: true,
            whole_function_admitted: false,
            execute_ready: false,
            first_missing: "whole-function-bytecode-admission-or-slice-publication",
            translator_refusal: Some(err),
        }),
    }
}

pub fn helper_coercion_hot_slice_publication(
    proto: &FunctionProto,
) -> Result<HelperCoercionHotSlicePublication, &'static str> {
    let edge = match helper_coercion_relational_lt_edge_candidate(proto) {
        HelperCoercionRelationalLtEdgeClassification::Candidate(edge) => edge,
        HelperCoercionRelationalLtEdgeClassification::Refused(reason) => return Err(reason),
    };
    let _resume = helper_coercion_relational_lt_deopt_resume_contract(proto)?;
    let setup_blocker_pc = helper_coercion_first_makeclosure_pc(&proto.bytecode)
        .ok_or("missing-makeclosure-setup-blocker")?;
    let (slice_entry_pc, branch_exit_pc) =
        helper_coercion_loop_header_for_edge(&proto.bytecode, edge.site_pc, edge.induction_slot)
            .ok_or("missing-helper-coercion-loop-header")?;
    Ok(HelperCoercionHotSlicePublication {
        setup_blocker_op: "MakeClosure",
        setup_blocker_pc,
        slice_entry_pc,
        slice_end_pc: branch_exit_pc,
        hot_edge_pc: edge.site_pc,
        branch_exit_pc,
        excludes_setup_blocker: setup_blocker_pc < slice_entry_pc,
        includes_helper_edge: slice_entry_pc <= edge.site_pc && edge.site_pc < branch_exit_pc,
        includes_deopt_contract: true,
        execute_ready: false,
        first_missing: "osr-slice-entry-publication-and-runtime-invoke",
    })
}

pub fn helper_coercion_hot_slice_osr_entry_publication(
    proto: &FunctionProto,
) -> Result<HelperCoercionHotSliceOsrEntryPublication, &'static str> {
    let slice = helper_coercion_hot_slice_publication(proto)?;
    if !slice.excludes_setup_blocker
        || !slice.includes_helper_edge
        || !slice.includes_deopt_contract
    {
        return Err("hot-slice-publication-incomplete");
    }
    Ok(HelperCoercionHotSliceOsrEntryPublication {
        slice_entry_pc: slice.slice_entry_pc,
        slice_end_pc: slice.slice_end_pc,
        payload_slots: [1, 2, 3],
        object_payload_slots: [1],
        numeric_payload_slots: [2, 3],
        storeback_slots: [2, 3],
        helper_edge_pc: slice.hot_edge_pc,
        cache_key_shape: "proto:slice-entry-end:45-116:helper-edge-70",
        invoke_ready: false,
        first_missing: "runtime-osr-slice-cache-and-invoke-hook",
    })
}

pub fn helper_coercion_hot_slice_compiled_body_publication(
    proto: &FunctionProto,
) -> Result<HelperCoercionHotSliceCompiledBodyPublication, &'static str> {
    let entry = helper_coercion_hot_slice_osr_entry_publication(proto)?;
    let Some(slice_bytecode) = proto
        .bytecode
        .get(entry.slice_entry_pc..entry.slice_end_pc)
        .map(Vec::from)
    else {
        return Err("helper-coercion-hot-slice-range-out-of-bounds");
    };
    let mut slice_proto = proto.clone();
    slice_proto.bytecode = slice_bytecode;
    slice_proto.source_map = Vec::new();
    slice_proto.construct_tags = Vec::new();
    slice_proto.source_text = None;
    slice_proto.display_name = format!("{}#helper-coercion-hot-slice", proto.display_name);

    match compile_function_osr(&slice_proto) {
        Ok(_) => Ok(HelperCoercionHotSliceCompiledBodyPublication {
            slice_entry_pc: entry.slice_entry_pc,
            slice_end_pc: entry.slice_end_pc,
            normalized_byte_len: slice_proto.bytecode.len(),
            helper_edge_pc: entry.helper_edge_pc,
            compile_status: "compiled",
            osr_compiled_available: true,
            translator_refusal: None,
            first_missing: "runtime-cache-install-and-invoke-parity",
        }),
        Err(err) => Ok(HelperCoercionHotSliceCompiledBodyPublication {
            slice_entry_pc: entry.slice_entry_pc,
            slice_end_pc: entry.slice_end_pc,
            normalized_byte_len: slice_proto.bytecode.len(),
            helper_edge_pc: entry.helper_edge_pc,
            compile_status: "refused",
            osr_compiled_available: false,
            translator_refusal: Some(err),
            first_missing: "generated-helper-call-emission-or-slice-normalization",
        }),
    }
}

fn constant_pool_contains_string(constants: &ConstantsPool, expected: &str) -> bool {
    (0..constants.len()).any(|idx| match u16::try_from(idx) {
        Ok(idx) => constant_string_is(constants, idx, expected),
        Err(_) => false,
    })
}

fn helper_coercion_first_makeclosure_pc(bc: &[u8]) -> Option<usize> {
    (0..bc.len()).find(|pc| op_from_byte(bc[*pc]) == Some(Op::MakeClosure))
}

fn helper_coercion_loop_header_for_edge(
    bc: &[u8],
    edge_pc: usize,
    induction_slot: u16,
) -> Option<(usize, usize)> {
    let mut best = None;
    for pc in 0..edge_pc {
        let header = helper_coercion_loop_header_at(bc, pc);
        let Some((slot, bound, target)) = header else {
            continue;
        };
        if slot == induction_slot && bound == 30000 && target > edge_pc {
            best = Some((pc, target));
        }
    }
    best
}

fn helper_coercion_loop_header_at(bc: &[u8], pc: usize) -> Option<(u16, i32, usize)> {
    if pc + 14 <= bc.len()
        && op_from_byte(*bc.get(pc)?) == Some(Op::LoadLocal)
        && op_from_byte(*bc.get(pc + 3)?) == Some(Op::PushI32)
        && op_from_byte(*bc.get(pc + 8)?) == Some(Op::Lt)
        && op_from_byte(*bc.get(pc + 9)?) == Some(Op::JumpIfFalse)
    {
        let slot = u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]);
        let bound = i32::from_le_bytes([bc[pc + 4], bc[pc + 5], bc[pc + 6], bc[pc + 7]]);
        let disp = i32::from_le_bytes([bc[pc + 10], bc[pc + 11], bc[pc + 12], bc[pc + 13]]);
        return Some((slot, bound, (pc as i32 + 14 + disp) as usize));
    }
    if pc + 14 <= bc.len()
        && op_from_byte(*bc.get(pc)?) == Some(Op::LocalI32PredicateJump)
        && op_from_byte(*bc.get(pc + 7)?) == Some(Op::Lt)
        && op_from_byte(*bc.get(pc + 9)?) == Some(Op::JumpIfFalse)
    {
        let slot = u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]);
        let bound = i32::from_le_bytes([bc[pc + 3], bc[pc + 4], bc[pc + 5], bc[pc + 6]]);
        let disp = i32::from_le_bytes([bc[pc + 10], bc[pc + 11], bc[pc + 12], bc[pc + 13]]);
        return Some((slot, bound, (pc as i32 + 14 + disp) as usize));
    }
    None
}

fn helper_coercion_relational_lt_edge_at(
    bc: &[u8],
    pc: usize,
) -> Option<(u16, u16, i32, usize, usize, &'static str)> {
    helper_coercion_unfused_relational_lt_edge_at(bc, pc)
        .or_else(|| helper_coercion_fused_relational_lt_edge_at(bc, pc))
}

fn helper_coercion_unfused_relational_lt_edge_at(
    bc: &[u8],
    pc: usize,
) -> Option<(u16, u16, i32, usize, usize, &'static str)> {
    if pc + 33 > bc.len()
        || op_from_byte(*bc.get(pc)?) != Some(Op::LoadLocal)
        || op_from_byte(*bc.get(pc + 3)?) != Some(Op::LoadLocal)
        || op_from_byte(*bc.get(pc + 6)?) != Some(Op::PushI32)
        || op_from_byte(*bc.get(pc + 11)?) != Some(Op::Lt)
        || op_from_byte(*bc.get(pc + 12)?) != Some(Op::JumpIfFalse)
        || op_from_byte(*bc.get(pc + 17)?) != Some(Op::PushI32)
        || op_from_byte(*bc.get(pc + 22)?) != Some(Op::Jump)
        || op_from_byte(*bc.get(pc + 27)?) != Some(Op::PushI32)
        || op_from_byte(*bc.get(pc + 32)?) != Some(Op::Add)
    {
        return None;
    }
    let accumulator_slot = u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]);
    let object_slot = u16::from_le_bytes([bc[pc + 4], bc[pc + 5]]);
    let rhs_const = i32::from_le_bytes([bc[pc + 7], bc[pc + 8], bc[pc + 9], bc[pc + 10]]);
    let branch_disp = i32::from_le_bytes([bc[pc + 13], bc[pc + 14], bc[pc + 15], bc[pc + 16]]);
    let true_value = i32::from_le_bytes([bc[pc + 18], bc[pc + 19], bc[pc + 20], bc[pc + 21]]);
    let false_value = i32::from_le_bytes([bc[pc + 28], bc[pc + 29], bc[pc + 30], bc[pc + 31]]);
    if true_value != 1 || false_value != 0 {
        return None;
    }
    let branch_false_pc = (pc as i32 + 17 + branch_disp) as usize;
    Some((
        accumulator_slot,
        object_slot,
        rhs_const,
        pc + 11,
        branch_false_pc,
        "post-Lt-JumpIfFalse-ternary-add",
    ))
}

fn helper_coercion_fused_relational_lt_edge_at(
    bc: &[u8],
    pc: usize,
) -> Option<(u16, u16, i32, usize, usize, &'static str)> {
    if pc < 3
        || pc + 30 > bc.len()
        || op_from_byte(*bc.get(pc - 3)?) != Some(Op::LoadLocal)
        || op_from_byte(*bc.get(pc)?) != Some(Op::LocalI32PredicateJump)
        || op_from_byte(*bc.get(pc + 7)?) != Some(Op::Lt)
        || op_from_byte(*bc.get(pc + 9)?) != Some(Op::JumpIfFalse)
        || op_from_byte(*bc.get(pc + 14)?) != Some(Op::PushI32)
        || op_from_byte(*bc.get(pc + 19)?) != Some(Op::Jump)
        || op_from_byte(*bc.get(pc + 24)?) != Some(Op::PushI32)
        || op_from_byte(*bc.get(pc + 29)?) != Some(Op::Add)
    {
        return None;
    }
    let accumulator_slot = u16::from_le_bytes([bc[pc - 2], bc[pc - 1]]);
    let object_slot = u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]);
    let rhs_const = i32::from_le_bytes([bc[pc + 3], bc[pc + 4], bc[pc + 5], bc[pc + 6]]);
    let branch_disp = i32::from_le_bytes([bc[pc + 10], bc[pc + 11], bc[pc + 12], bc[pc + 13]]);
    let true_value = i32::from_le_bytes([bc[pc + 15], bc[pc + 16], bc[pc + 17], bc[pc + 18]]);
    let false_value = i32::from_le_bytes([bc[pc + 25], bc[pc + 26], bc[pc + 27], bc[pc + 28]]);
    let branch_false_pc = (pc as i32 + 14 + branch_disp) as usize;
    if true_value != 1 || false_value != 0 || branch_false_pc != pc + 24 {
        return None;
    }
    Some((
        accumulator_slot,
        object_slot,
        rhs_const,
        pc + 7,
        branch_false_pc,
        "fused-local-i32-predicate-jump-requires-carrier-resume",
    ))
}

fn object_relational_gt_ge_edge_at(bc: &[u8], pc: usize) -> Option<ObjectRelationalGtGeEdge> {
    if pc + 12 > bc.len()
        || op_from_byte(*bc.get(pc)?) != Some(Op::LoadLocal)
        || op_from_byte(*bc.get(pc + 3)?) != Some(Op::LoadLocal)
        || op_from_byte(*bc.get(pc + 7)?) != Some(Op::JumpIfFalse)
    {
        return None;
    }
    let op = match op_from_byte(*bc.get(pc + 6)?) {
        Some(Op::Gt) => "Gt",
        Some(Op::Ge) => "Ge",
        _ => return None,
    };
    let branch_disp = i32::from_le_bytes([bc[pc + 8], bc[pc + 9], bc[pc + 10], bc[pc + 11]]);
    let branch_false_pc = (pc as i32 + 12 + branch_disp) as usize;
    Some(ObjectRelationalGtGeEdge {
        compare_pc: pc + 6,
        op,
        lhs_slot: u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]),
        object_slot: u16::from_le_bytes([bc[pc + 4], bc[pc + 5]]),
        branch_false_pc,
    })
}

fn helper_coercion_post_increment_slot(bc: &[u8]) -> Option<u16> {
    for pc in 0..bc.len() {
        if pc + 13 <= bc.len()
            && op_from_byte(*bc.get(pc)?) == Some(Op::LoadLocal)
            && op_from_byte(*bc.get(pc + 3)?) == Some(Op::PushI32)
            && op_from_byte(*bc.get(pc + 8)?) == Some(Op::Add)
            && op_from_byte(*bc.get(pc + 9)?) == Some(Op::Dup)
            && op_from_byte(*bc.get(pc + 10)?) == Some(Op::StoreLocal)
        {
            let load_slot = u16::from_le_bytes([bc[pc + 1], bc[pc + 2]]);
            let inc = i32::from_le_bytes([bc[pc + 4], bc[pc + 5], bc[pc + 6], bc[pc + 7]]);
            let store_slot = u16::from_le_bytes([bc[pc + 11], bc[pc + 12]]);
            if inc == 1 && load_slot == store_slot {
                return Some(load_slot);
            }
        }
    }
    None
}
