
use super::{parse_bytecode_with_stable_callee_preloads, JitFnTaggedCallableEntry, ParsedOp};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{I32, I64};
use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlags};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module};
use rusty_js_bytecode::compiler::FunctionProto;
use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};
use std::collections::{HashMap, HashSet};

pub struct TaggedCallableEntryWitness {
    pub entry: JitFnTaggedCallableEntry,
    publication: Option<TaggedCallableEntryPublicationFacts>,
    _module: &'static mut JITModule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaggedCallableEntryPublicationFacts {
    bytecode: Box<[u8]>,
    kind: TaggedCallableEntryKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaggedCallableEntryKind {
    Identity,
    Call1,
    PercentHexString,
}

impl TaggedCallableEntryPublicationFacts {
    pub fn matches(&self, proto: &FunctionProto) -> bool {
        (match self.kind {
            TaggedCallableEntryKind::Identity => tagged_callable_identity_bytecode_candidate(proto),
            TaggedCallableEntryKind::Call1 => tagged_callable_call1_bytecode_candidate(proto),
            TaggedCallableEntryKind::PercentHexString => {
                tagged_callable_unary_percent_hex_string_body_plan(proto).is_some()
            }
        }) && self.bytecode.as_ref() == proto.bytecode.as_slice()
    }
}

impl TaggedCallableEntryWitness {

    pub fn matches_proto(&self, proto: &FunctionProto) -> bool {
        self.publication
            .as_ref()
            .is_some_and(|facts| facts.matches(proto))
    }
}

pub fn tagged_callable_identity_bytecode_candidate(proto: &FunctionProto) -> bool {
    if proto.params != 1
        || proto.locals.len() != 1
        || !proto.upvalues.is_empty()
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return false;
    }
    let Ok(parsed) = parse_bytecode_with_stable_callee_preloads(
        &proto.bytecode,
        &proto.constants,
        &proto.locals,
        &HashSet::new(),
        &HashMap::new(),
        &HashMap::new(),
        &HashSet::new(),
        &HashSet::new(),
        &HashSet::new(),
    ) else {
        return false;
    };
    matches!(
        parsed.as_slice(),
        [
            (_, ParsedOp::LoadArg(0) | ParsedOp::LoadLocal(0)),
            (_, ParsedOp::Return)
        ] | [
            (_, ParsedOp::LoadArg(0) | ParsedOp::LoadLocal(0)),
            (_, ParsedOp::Return),
            (_, ParsedOp::ReturnUndef)
        ]
    )
}

pub fn compile_tagged_callable_identity_entry_for_proto(
    proto: &FunctionProto,
) -> Result<TaggedCallableEntryWitness, String> {
    if !tagged_callable_identity_bytecode_candidate(proto) {
        return Err("tagged callable identity ABI requires exact one-argument LoadArg/LoadLocal Return bytecode without captures or special parameter surfaces".to_string());
    }
    let mut witness = compile_tagged_callable_identity_entry_witness()?;
    witness.publication = Some(TaggedCallableEntryPublicationFacts {
        bytecode: proto.bytecode.clone().into_boxed_slice(),
        kind: TaggedCallableEntryKind::Identity,
    });
    Ok(witness)
}

pub fn tagged_callable_call1_bytecode_candidate(proto: &FunctionProto) -> bool {
    if proto.params != 2
        || proto.locals.len() != 2
        || !proto.upvalues.is_empty()
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return false;
    }
    let parse = || -> Option<()> {
        let mut pc = 0;
        for expected_slot in [0, 1] {
            if op_from_byte(*proto.bytecode.get(pc)?)? != Op::LoadLocal
                || decode_u16(&proto.bytecode, pc + 1) != expected_slot
            {
                return None;
            }
            pc = pc.checked_add(instruction_len_at(&proto.bytecode, pc)?)?;
        }
        if op_from_byte(*proto.bytecode.get(pc)?)? != Op::Call || *proto.bytecode.get(pc + 1)? != 1
        {
            return None;
        }
        pc = pc.checked_add(instruction_len_at(&proto.bytecode, pc)?)?;
        if op_from_byte(*proto.bytecode.get(pc)?)? != Op::Return {
            return None;
        }
        pc = pc.checked_add(instruction_len_at(&proto.bytecode, pc)?)?;
        if pc == proto.bytecode.len() {
            return Some(());
        }
        if op_from_byte(*proto.bytecode.get(pc)?)? != Op::ReturnUndef {
            return None;
        }
        pc = pc.checked_add(instruction_len_at(&proto.bytecode, pc)?)?;
        (pc == proto.bytecode.len()).then_some(())
    };
    parse().is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaggedCallableValueLocation {
    Local(u16),
    Upvalue(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableUnaryCallPlan {
    pub call_pc: usize,
    pub resume_pc: usize,
    pub callee: TaggedCallableValueLocation,
    pub argument: TaggedCallableValueLocation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableNullishPredicateBodyPlan {
    pub input_local: u16,
    pub return_pc: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableUpvalueBranchReturnPlan {
    pub lhs_local: u16,
    pub rhs_local: u16,
    pub true_upvalue: u16,
    pub false_upvalue: u16,

    pub strict_eq_pc: usize,
    pub false_branch_pc: usize,
    pub return_pc: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableStrictEqualityUndefReturnPlan {
    pub equal_return_pc: usize,
}

pub fn tagged_callable_strict_equality_undef_return_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallableStrictEqualityUndefReturnPlan> {
    if proto.params != 2
        || proto.locals.len() != 2
        || !proto.upvalues.is_empty()
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0;
    for expected_slot in [0, 1] {
        (op_from_byte(*bc.get(pc)?)? == Op::LoadLocal).then_some(())?;
        (decode_u16(bc, pc + 1) == expected_slot).then_some(())?;
        pc = pc.checked_add(instruction_len_at(bc, pc)?)?;
    }
    (op_from_byte(*bc.get(pc)?)? == Op::StrictNe).then_some(())?;
    pc = pc.checked_add(instruction_len_at(bc, pc)?)?;
    let branch_pc = pc;
    (op_from_byte(*bc.get(pc)?)? == Op::JumpIfFalse).then_some(())?;
    let equal_return_pc = pc
        .checked_add(instruction_len_at(bc, pc)?)?
        .checked_add_signed(decode_i32(bc, branch_pc + 1) as isize)?;
    (op_from_byte(*bc.get(equal_return_pc)?)? == Op::ReturnUndef).then_some(())?;
    (equal_return_pc.checked_add(instruction_len_at(bc, equal_return_pc)?)? == bc.len())
        .then_some(TaggedCallableStrictEqualityUndefReturnPlan { equal_return_pc })
}

pub fn tagged_callable_upvalue_branch_return_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallableUpvalueBranchReturnPlan> {
    if proto.params != 2
        || proto.locals.len() != 2
        || proto.upvalues.len() != 2
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0;
    let load_local = |pc: &mut usize| -> Option<u16> {
        (op_from_byte(*bc.get(*pc)?)? == Op::LoadLocal).then_some(())?;
        let slot = decode_u16(bc, *pc + 1);
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(slot)
    };
    let load_upvalue = |pc: &mut usize| -> Option<u16> {
        (op_from_byte(*bc.get(*pc)?)? == Op::LoadUpvalue).then_some(())?;
        let slot = decode_u16(bc, *pc + 1);
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(slot)
    };
    let op = |pc: &mut usize, expected: Op| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };

    let lhs_local = load_local(&mut pc)?;
    let rhs_local = load_local(&mut pc)?;
    let strict_eq_pc = pc;
    op(&mut pc, Op::StrictEq)?;
    let false_branch_pc = pc;
    op(&mut pc, Op::JumpIfFalse)?;
    let false_target = pc.checked_add_signed(decode_i32(bc, false_branch_pc + 1) as isize)?;
    let true_upvalue = load_upvalue(&mut pc)?;
    let true_jump_pc = pc;
    op(&mut pc, Op::Jump)?;
    let return_pc = pc.checked_add_signed(decode_i32(bc, true_jump_pc + 1) as isize)?;
    (false_target == pc).then_some(())?;
    let false_upvalue = load_upvalue(&mut pc)?;
    (true_upvalue == 0 && false_upvalue == 1).then_some(())?;
    (pc == return_pc).then_some(())?;
    op(&mut pc, Op::Return)?;
    if pc != bc.len() {
        op(&mut pc, Op::ReturnUndef)?;
    }
    (pc == bc.len()).then_some(TaggedCallableUpvalueBranchReturnPlan {
        lhs_local,
        rhs_local,
        true_upvalue,
        false_upvalue,
        strict_eq_pc,
        false_branch_pc,
        return_pc,
    })
}

pub fn tagged_callable_nullish_predicate_body_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallableNullishPredicateBodyPlan> {
    if proto.params != 1
        || proto.locals.len() != 1
        || !proto.upvalues.is_empty()
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0;
    let load_local = |pc: &mut usize, slot: u16| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == Op::LoadLocal && decode_u16(bc, *pc + 1) == slot)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let op = |pc: &mut usize, expected: Op| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };

    load_local(&mut pc, 0)?;
    op(&mut pc, Op::PushUndef)?;
    op(&mut pc, Op::StrictEq)?;
    let branch_pc = pc;
    op(&mut pc, Op::JumpIfTrueKeep)?;
    let branch_target = pc.checked_add_signed(decode_i32(bc, branch_pc + 1) as isize)?;
    op(&mut pc, Op::Pop)?;
    load_local(&mut pc, 0)?;
    op(&mut pc, Op::PushNull)?;
    op(&mut pc, Op::StrictEq)?;
    let return_pc = pc;
    op(&mut pc, Op::Return)?;
    (branch_target == return_pc).then_some(())?;
    if pc != bc.len() {
        op(&mut pc, Op::ReturnUndef)?;
    }
    (pc == bc.len()).then_some(TaggedCallableNullishPredicateBodyPlan {
        input_local: 0,
        return_pc,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableObjectLikePredicateBodyPlan {
    pub input_local: u16,
    pub return_pc: usize,
}

pub fn tagged_callable_object_like_predicate_body_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallableObjectLikePredicateBodyPlan> {
    if proto.params != 1
        || proto.locals.len() != 1
        || !proto.upvalues.is_empty()
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0;
    let load_local = |pc: &mut usize, slot: u16| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == Op::LoadLocal && decode_u16(bc, *pc + 1) == slot)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let op = |pc: &mut usize, expected: Op| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let string_literal = |pc: &mut usize, expected: &str| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == Op::PushLiteral).then_some(())?;
        let index = decode_u16(bc, *pc + 1);
        matches!(proto.constants.get_literal(u32::from(index)), Some(Constant::String(value)) if value == expected)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };

    load_local(&mut pc, 0)?;
    op(&mut pc, Op::Typeof)?;
    string_literal(&mut pc, "object")?;
    op(&mut pc, Op::StrictEq)?;
    let branch_pc = pc;
    op(&mut pc, Op::JumpIfTrueKeep)?;
    let branch_target = pc.checked_add_signed(decode_i32(bc, branch_pc + 1) as isize)?;
    op(&mut pc, Op::Pop)?;
    load_local(&mut pc, 0)?;
    op(&mut pc, Op::Typeof)?;
    string_literal(&mut pc, "function")?;
    op(&mut pc, Op::StrictEq)?;
    let return_pc = pc;
    op(&mut pc, Op::Return)?;
    (branch_target == return_pc).then_some(())?;
    if pc != bc.len() {
        op(&mut pc, Op::ReturnUndef)?;
    }
    (pc == bc.len()).then_some(TaggedCallableObjectLikePredicateBodyPlan {
        input_local: 0,
        return_pc,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallablePrimitivePrefixCallBodyPlan {
    pub input_local: u16,
    pub type_local: u16,
    pub fallback_callee_upvalue: u16,
    pub fallback_call_pc: usize,
    pub fallback_resume_pc: usize,
    pub primitive_return_pc: usize,
}

pub fn tagged_callable_primitive_prefix_call_body_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallablePrimitivePrefixCallBodyPlan> {
    if proto.params != 1
        || proto.locals.len() != 2
        || proto.upvalues.len() != 1
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0;
    let local = |pc: &mut usize, op: Op, slot: u16| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == op && decode_u16(bc, *pc + 1) == slot).then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let op = |pc: &mut usize, expected: Op| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let literal = |pc: &mut usize, expected: &str| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == Op::PushLiteral).then_some(())?;
        let index = decode_u16(bc, *pc + 1);
        matches!(proto.constants.get_literal(u32::from(index)), Some(Constant::String(value)) if value == expected)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    local(&mut pc, Op::LoadLocal, 0)?;
    op(&mut pc, Op::Typeof)?;
    local(&mut pc, Op::StoreLocal, 1)?;
    for (expected, offset) in [
        ("string", 53_i32),
        ("number", 41),
        ("bigint", 29),
        ("boolean", 17),
        ("symbol", 5),
    ] {
        local(&mut pc, Op::LoadLocal, 1)?;
        literal(&mut pc, expected)?;
        op(&mut pc, Op::StrictEq)?;
        let branch_pc = pc;
        op(&mut pc, Op::JumpIfTrue)?;
        (decode_i32(bc, branch_pc + 1) == offset).then_some(())?;
        (pc.checked_add_signed(offset as isize)? == 72).then_some(())?;
    }
    let jump_pc = pc;
    op(&mut pc, Op::Jump)?;
    (decode_i32(bc, jump_pc + 1) == 2 && pc.checked_add_signed(2)? == 74).then_some(())?;
    let primitive_return_pc = pc;
    op(&mut pc, Op::PushTrue)?;
    op(&mut pc, Op::Return)?;
    local(&mut pc, Op::LoadUpvalue, 0)?;
    local(&mut pc, Op::LoadLocal, 0)?;
    let fallback_call_pc = pc;
    (op_from_byte(*bc.get(pc)?)? == Op::Call && *bc.get(pc + 1)? == 1).then_some(())?;
    pc = pc.checked_add(instruction_len_at(bc, pc)?)?;
    let fallback_resume_pc = pc;
    op(&mut pc, Op::Return)?;
    if pc != bc.len() {
        op(&mut pc, Op::ReturnUndef)?;
    }
    (pc == bc.len()).then_some(TaggedCallablePrimitivePrefixCallBodyPlan {
        input_local: 0,
        type_local: 1,
        fallback_callee_upvalue: 0,
        fallback_call_pc,
        fallback_resume_pc,
        primitive_return_pc,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableBoxedInstanceofBodyPlan {
    pub input_local: u16,
    pub direct_constructor_name_constants: [u16; 3],
    pub optional_constructor_name_constants: [u16; 2],
    pub instanceof_pcs: [usize; 5],
    pub return_pc: usize,
}

pub fn tagged_callable_boxed_instanceof_body_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallableBoxedInstanceofBodyPlan> {
    if proto.params != 1
        || proto.locals.len() != 1
        || !proto.upvalues.is_empty()
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0;
    let local = |pc: &mut usize, slot: u16| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == Op::LoadLocal && decode_u16(bc, *pc + 1) == slot)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let named_global = |pc: &mut usize, expected: &str, allow_undef: bool| -> Option<u16> {
        let op = op_from_byte(*bc.get(*pc)?)?;
        (op == Op::LoadGlobal || (allow_undef && op == Op::LoadGlobalOrUndef)).then_some(())?;
        let index = decode_u16(bc, *pc + 1);
        matches!(proto.constants.get(index), Some(Constant::String(name)) if name == expected)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(index)
    };
    let op = |pc: &mut usize, expected: Op| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let literal = |pc: &mut usize, expected: &str| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == Op::PushLiteral).then_some(())?;
        let index = decode_u16(bc, *pc + 1);
        matches!(proto.constants.get_literal(u32::from(index)), Some(Constant::String(value)) if value == expected)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let jump = |pc: &mut usize, expected: Op, offset: i32, target: usize| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
        let branch_pc = *pc;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        (decode_i32(bc, branch_pc + 1) == offset
            && pc.checked_add_signed(offset as isize)? == target)
            .then_some(())
    };

    let mut direct = [0; 3];
    for (index, expected) in ["String", "Number", "Boolean"].iter().enumerate() {
        local(&mut pc, 0)?;
        direct[index] = named_global(&mut pc, expected, false)?;
        let instanceof_pc = pc;
        op(&mut pc, Op::Instanceof)?;
        let target = match index {
            0 => 20,
            1 => 33,
            _ => 60,
        };
        jump(
            &mut pc,
            Op::JumpIfTrueKeep,
            if index < 2 { 8 } else { 22 },
            target,
        )?;
        if index < 2 {
            op(&mut pc, Op::Pop)?;
        }
        if instanceof_pc != [6, 19, 32][index] {
            return None;
        }
    }
    op(&mut pc, Op::Pop)?;
    let mut optional = [0; 2];
    optional[0] = named_global(&mut pc, "Symbol", true)?;
    op(&mut pc, Op::Typeof)?;
    literal(&mut pc, "function")?;
    op(&mut pc, Op::StrictEq)?;
    jump(&mut pc, Op::JumpIfFalseKeep, 8, 60)?;
    op(&mut pc, Op::Pop)?;
    local(&mut pc, 0)?;
    named_global(&mut pc, "Symbol", false)?;
    let symbol_instanceof_pc = pc;
    op(&mut pc, Op::Instanceof)?;
    jump(&mut pc, Op::JumpIfTrueKeep, 22, 87)?;
    op(&mut pc, Op::Pop)?;
    optional[1] = named_global(&mut pc, "BigInt", true)?;
    op(&mut pc, Op::Typeof)?;
    literal(&mut pc, "function")?;
    op(&mut pc, Op::StrictEq)?;
    jump(&mut pc, Op::JumpIfFalseKeep, 8, 87)?;
    op(&mut pc, Op::Pop)?;
    local(&mut pc, 0)?;
    named_global(&mut pc, "BigInt", false)?;
    let bigint_instanceof_pc = pc;
    op(&mut pc, Op::Instanceof)?;
    let return_pc = pc;
    op(&mut pc, Op::Return)?;
    if pc != bc.len() {
        op(&mut pc, Op::ReturnUndef)?;
    }
    (pc == bc.len()
        && [6, 19, 32, symbol_instanceof_pc, bigint_instanceof_pc] == [6, 19, 32, 59, 86]
        && return_pc == 87)
        .then_some(TaggedCallableBoxedInstanceofBodyPlan {
            input_local: 0,
            direct_constructor_name_constants: direct,
            optional_constructor_name_constants: optional,
            instanceof_pcs: [6, 19, 32, symbol_instanceof_pc, bigint_instanceof_pc],
            return_pc,
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableUnaryPercentHexStringBodyPlan {
    pub input_local: u16,
    pub accumulator_local: u16,
    pub return_pc: usize,
}

pub fn tagged_callable_unary_percent_hex_string_body_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallableUnaryPercentHexStringBodyPlan> {
    if proto.params != 1
        || proto.locals.len() != 2
        || !proto.upvalues.is_empty()
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }

    let bc = proto.bytecode.as_slice();
    let mut pc = 0;
    let op = |pc: &mut usize, expected: Op| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let local = |pc: &mut usize, expected: Op, slot: u16| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == expected && decode_u16(bc, *pc + 1) == slot)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let literal = |pc: &mut usize, expected: &str| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == Op::PushLiteral).then_some(())?;
        let index = decode_u16(bc, *pc + 1);
        matches!(proto.constants.get_literal(u32::from(index)), Some(Constant::String(value)) if value == expected)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };
    let i32 = |pc: &mut usize, expected: i32| -> Option<()> {
        (op_from_byte(*bc.get(*pc)?)? == Op::PushI32 && decode_i32(bc, *pc + 1) == expected)
            .then_some(())?;
        *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
        Some(())
    };

    literal(&mut pc, "%")?;
    local(&mut pc, Op::InitLocal, 1)?;
    literal(&mut pc, "0123456789ABCDEF")?;
    local(&mut pc, Op::LoadLocal, 1)?;
    local(&mut pc, Op::LoadLocal, 0)?;
    i32(&mut pc, 4)?;
    op(&mut pc, Op::Shr)?;
    i32(&mut pc, 15)?;
    op(&mut pc, Op::BitAnd)?;
    op(&mut pc, Op::GetIndex)?;
    op(&mut pc, Op::Add)?;
    local(&mut pc, Op::LoadLocal, 1)?;
    local(&mut pc, Op::LoadLocal, 0)?;
    i32(&mut pc, 15)?;
    op(&mut pc, Op::BitAnd)?;
    op(&mut pc, Op::GetIndex)?;
    op(&mut pc, Op::Add)?;
    let return_pc = pc;
    op(&mut pc, Op::Return)?;
    if pc != bc.len() {
        op(&mut pc, Op::ReturnUndef)?;
    }
    (pc == bc.len()).then_some(TaggedCallableUnaryPercentHexStringBodyPlan {
        input_local: 0,
        accumulator_local: 1,
        return_pc,
    })
}

pub fn compile_tagged_callable_percent_hex_string_entry_for_proto(
    proto: &FunctionProto,
) -> Result<TaggedCallableEntryWitness, String> {
    if tagged_callable_unary_percent_hex_string_body_plan(proto).is_none() {
        return Err("tagged callable percent-hex ABI requires the exact capture-free percent-hex bytecode body".to_string());
    }
    let mut witness = compile_tagged_callable_percent_hex_string_entry_witness()?;
    witness.publication = Some(TaggedCallableEntryPublicationFacts {
        bytecode: proto.bytecode.clone().into_boxed_slice(),
        kind: TaggedCallableEntryKind::PercentHexString,
    });
    Ok(witness)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableMulticallBranchBodyPlan {

    pub unary_calls: [TaggedCallableUnaryCallPlan; 3],

    pub terminal_call_pc: usize,
    pub terminal_callee: TaggedCallableValueLocation,
    pub terminal_arguments: [TaggedCallableValueLocation; 4],
    pub return_pc: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaggedCallableMulticallBranchSequenceOutcome {
    ReturnUpvalue(u16),
    TerminalCall,
}

pub fn tagged_callable_multicall_branch_sequence_outcome(
    proto: &FunctionProto,
    first_truthy: bool,
    second_truthy: bool,
) -> Option<TaggedCallableMulticallBranchSequenceOutcome> {
    tagged_callable_multicall_branch_body_plan(proto)?;
    Some(match (first_truthy, second_truthy) {
        (false, false) => TaggedCallableMulticallBranchSequenceOutcome::ReturnUpvalue(0),
        (false, true) | (true, true) => {
            TaggedCallableMulticallBranchSequenceOutcome::ReturnUpvalue(1)
        }
        (true, false) => TaggedCallableMulticallBranchSequenceOutcome::TerminalCall,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableEqualityBodyPlan {

    pub calls: [TaggedCallableEqualityCallPlan; 3],
    pub return_pc: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedCallableEqualityCallPlan {
    pub call_pc: usize,
    pub resume_pc: usize,
    pub callee: TaggedCallableValueLocation,
    pub arguments: [TaggedCallableValueLocation; 5],
    pub argument_count: u8,

    pub branch_pc: usize,
    pub truthy_target_pc: usize,
}

pub fn tagged_callable_equality_body_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallableEqualityBodyPlan> {
    if proto.params != 3
        || proto.locals.len() != 3
        || proto.upvalues.len() != 8
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }
    let parse = || -> Option<()> {
        let bc = proto.bytecode.as_slice();
        let mut pc = 0;
        let load = |pc: &mut usize, op: Op, slot: u16| -> Option<()> {
            (op_from_byte(*bc.get(*pc)?)? == op && decode_u16(bc, *pc + 1) == slot).then_some(())?;
            *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
            Some(())
        };
        let call = |pc: &mut usize, argc: u8| -> Option<()> {
            (op_from_byte(*bc.get(*pc)?)? == Op::Call && *bc.get(*pc + 1)? == argc).then_some(())?;
            *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
            Some(())
        };
        let branch = |pc: &mut usize, target: usize| -> Option<()> {
            (op_from_byte(*bc.get(*pc)?)? == Op::JumpIfTrueKeep).then_some(())?;
            let next = pc.checked_add(instruction_len_at(bc, *pc)?)?;
            (next.checked_add_signed(decode_i32(bc, *pc + 1) as isize)? == target).then_some(())?;
            *pc = next;
            Some(())
        };
        for (op, slot) in [
            (Op::LoadUpvalue, 0),
            (Op::LoadLocal, 0),
            (Op::LoadLocal, 1),
            (Op::LoadUpvalue, 1),
            (Op::LoadUpvalue, 2),
        ] {
            load(&mut pc, op, slot)?;
        }
        call(&mut pc, 4)?;
        branch(&mut pc, 40)?;
        (op_from_byte(*bc.get(pc)?)? == Op::Pop).then_some(())?;
        pc += instruction_len_at(bc, pc)?;
        for (op, slot) in [
            (Op::LoadUpvalue, 0),
            (Op::LoadLocal, 0),
            (Op::LoadLocal, 1),
            (Op::LoadUpvalue, 3),
            (Op::LoadUpvalue, 4),
        ] {
            load(&mut pc, op, slot)?;
        }
        call(&mut pc, 4)?;
        branch(&mut pc, 66)?;
        (op_from_byte(*bc.get(pc)?)? == Op::Pop).then_some(())?;
        pc += instruction_len_at(bc, pc)?;
        for (op, slot) in [
            (Op::LoadUpvalue, 0),
            (Op::LoadLocal, 0),
            (Op::LoadLocal, 1),
            (Op::LoadUpvalue, 5),
            (Op::LoadUpvalue, 6),
            (Op::LoadLocal, 2),
        ] {
            load(&mut pc, op, slot)?;
        }
        call(&mut pc, 5)?;
        branch(&mut pc, 75)?;
        (op_from_byte(*bc.get(pc)?)? == Op::Pop).then_some(())?;
        pc += instruction_len_at(bc, pc)?;
        load(&mut pc, Op::LoadUpvalue, 7)?;
        (op_from_byte(*bc.get(pc)?)? == Op::Return).then_some(())?;
        pc += instruction_len_at(bc, pc)?;
        if pc == bc.len() {
            return Some(());
        }
        (op_from_byte(*bc.get(pc)?)? == Op::ReturnUndef).then_some(())?;
        pc = pc.checked_add(instruction_len_at(bc, pc)?)?;
        (pc == bc.len()).then_some(())
    };
    parse()?;
    Some(TaggedCallableEqualityBodyPlan {
        calls: [
            TaggedCallableEqualityCallPlan {
                call_pc: 15,
                resume_pc: 17,
                callee: TaggedCallableValueLocation::Upvalue(0),
                arguments: [
                    TaggedCallableValueLocation::Local(0),
                    TaggedCallableValueLocation::Local(1),
                    TaggedCallableValueLocation::Upvalue(1),
                    TaggedCallableValueLocation::Upvalue(2),
                    TaggedCallableValueLocation::Local(0),
                ],
                argument_count: 4,
                branch_pc: 17,
                truthy_target_pc: 40,
            },
            TaggedCallableEqualityCallPlan {
                call_pc: 38,
                resume_pc: 40,
                callee: TaggedCallableValueLocation::Upvalue(0),
                arguments: [
                    TaggedCallableValueLocation::Local(0),
                    TaggedCallableValueLocation::Local(1),
                    TaggedCallableValueLocation::Upvalue(3),
                    TaggedCallableValueLocation::Upvalue(4),
                    TaggedCallableValueLocation::Local(0),
                ],
                argument_count: 4,
                branch_pc: 40,
                truthy_target_pc: 66,
            },
            TaggedCallableEqualityCallPlan {
                call_pc: 64,
                resume_pc: 66,
                callee: TaggedCallableValueLocation::Upvalue(0),
                arguments: [
                    TaggedCallableValueLocation::Local(0),
                    TaggedCallableValueLocation::Local(1),
                    TaggedCallableValueLocation::Upvalue(5),
                    TaggedCallableValueLocation::Upvalue(6),
                    TaggedCallableValueLocation::Local(2),
                ],
                argument_count: 5,
                branch_pc: 66,
                truthy_target_pc: 75,
            },
        ],
        return_pc: 75,
    })
}

pub fn tagged_callable_multicall_branch_body_plan(
    proto: &FunctionProto,
) -> Option<TaggedCallableMulticallBranchBodyPlan> {
    if proto.params != 5
        || proto.locals.len() != 5
        || proto.upvalues.len() != 3
        || proto.rest_param_slot.is_some()
        || proto.arguments_slot.is_some()
        || proto.is_async
        || proto.is_generator
    {
        return None;
    }
    let parse = || -> Option<bool> {
        let bc = proto.bytecode.as_slice();
        let mut pc = 0;
        let load_local = |pc: &mut usize, slot: u16| -> Option<()> {
            (op_from_byte(*bc.get(*pc)?)? == Op::LoadLocal && decode_u16(bc, *pc + 1) == slot)
                .then_some(())?;
            *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
            Some(())
        };
        let load_upvalue = |pc: &mut usize, slot: u16| -> Option<()> {
            (op_from_byte(*bc.get(*pc)?)? == Op::LoadUpvalue && decode_u16(bc, *pc + 1) == slot)
                .then_some(())?;
            *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
            Some(())
        };
        let op = |pc: &mut usize, expected: Op| -> Option<()> {
            (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
            *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
            Some(())
        };
        let call = |pc: &mut usize, argc: u8| -> Option<()> {
            (op_from_byte(*bc.get(*pc)?)? == Op::Call && *bc.get(*pc + 1)? == argc).then_some(())?;
            *pc = pc.checked_add(instruction_len_at(bc, *pc)?)?;
            Some(())
        };
        let jump_to = |pc: &mut usize, expected: Op, target: usize| -> Option<()> {
            (op_from_byte(*bc.get(*pc)?)? == expected).then_some(())?;
            let next = pc.checked_add(instruction_len_at(bc, *pc)?)?;
            let destination = next.checked_add_signed(decode_i32(bc, *pc + 1) as isize)?;
            (destination == target).then_some(())?;
            *pc = next;
            Some(())
        };

        load_local(&mut pc, 2)?;
        load_local(&mut pc, 0)?;
        call(&mut pc, 1)?;
        op(&mut pc, Op::Not)?;
        jump_to(&mut pc, Op::JumpIfFalse, 44)?;
        load_local(&mut pc, 2)?;
        load_local(&mut pc, 1)?;
        call(&mut pc, 1)?;
        op(&mut pc, Op::Not)?;
        jump_to(&mut pc, Op::JumpIfFalse, 36)?;
        load_upvalue(&mut pc, 0)?;
        jump_to(&mut pc, Op::Jump, 39)?;
        load_upvalue(&mut pc, 1)?;
        jump_to(&mut pc, Op::Jump, 83)?;
        load_local(&mut pc, 2)?;
        load_local(&mut pc, 1)?;
        call(&mut pc, 1)?;
        op(&mut pc, Op::Not)?;
        jump_to(&mut pc, Op::JumpIfFalse, 66)?;
        load_upvalue(&mut pc, 1)?;
        jump_to(&mut pc, Op::Jump, 83)?;
        load_upvalue(&mut pc, 2)?;
        for slot in [0, 1, 3, 4] {
            load_local(&mut pc, slot)?;
        }
        call(&mut pc, 4)?;
        op(&mut pc, Op::Return)?;
        if pc == bc.len() {
            return Some(true);
        }
        Some(op(&mut pc, Op::ReturnUndef).is_some() && pc == bc.len())
    };
    parse().filter(|matched| *matched)?;
    Some(TaggedCallableMulticallBranchBodyPlan {
        unary_calls: [
            TaggedCallableUnaryCallPlan {
                call_pc: 6,
                resume_pc: 8,
                callee: TaggedCallableValueLocation::Local(2),
                argument: TaggedCallableValueLocation::Local(0),
            },
            TaggedCallableUnaryCallPlan {
                call_pc: 20,
                resume_pc: 22,
                callee: TaggedCallableValueLocation::Local(2),
                argument: TaggedCallableValueLocation::Local(1),
            },
            TaggedCallableUnaryCallPlan {
                call_pc: 50,
                resume_pc: 52,
                callee: TaggedCallableValueLocation::Local(2),
                argument: TaggedCallableValueLocation::Local(1),
            },
        ],
        terminal_call_pc: 81,
        terminal_callee: TaggedCallableValueLocation::Upvalue(2),
        terminal_arguments: [
            TaggedCallableValueLocation::Local(0),
            TaggedCallableValueLocation::Local(1),
            TaggedCallableValueLocation::Local(3),
            TaggedCallableValueLocation::Local(4),
        ],
        return_pc: 83,
    })
}

pub fn tagged_callable_multicall_branch_body_candidate(proto: &FunctionProto) -> bool {
    tagged_callable_multicall_branch_body_plan(proto).is_some()
}

pub fn compile_tagged_callable_call1_entry_for_proto(
    proto: &FunctionProto,
) -> Result<TaggedCallableEntryWitness, String> {
    if !tagged_callable_call1_bytecode_candidate(proto) {
        return Err("tagged callable call1 ABI requires exact two-local Call(1) Return bytecode without captures or special parameter surfaces".to_string());
    }
    let mut witness = compile_tagged_callable_call1_entry_witness()?;
    witness.publication = Some(TaggedCallableEntryPublicationFacts {
        bytecode: proto.bytecode.clone().into_boxed_slice(),
        kind: TaggedCallableEntryKind::Call1,
    });
    Ok(witness)
}

pub fn compile_tagged_callable_identity_entry_witness() -> Result<TaggedCallableEntryWitness, String>
{
    let mut flags = settings::builder();
    flags
        .set("opt_level", "speed")
        .map_err(|error| format!("set opt level: {error}"))?;
    let isa = cranelift_native::builder()
        .map_err(|error| format!("native isa builder: {error}"))?
        .finish(settings::Flags::new(flags))
        .map_err(|error| format!("finish native isa: {error}"))?;
    let mut jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    jit_builder.symbol(
        "jit_tagged_value_cell_clone_write",
        crate::deopt::jit_tagged_value_cell_clone_write as *const u8,
    );
    let mut module = JITModule::new(jit_builder);

    let mut helper_signature = module.make_signature();
    helper_signature.params.push(AbiParam::new(I64));
    helper_signature.params.push(AbiParam::new(I64));
    helper_signature.returns.push(AbiParam::new(I64));
    let helper_id = module
        .declare_function(
            "jit_tagged_value_cell_clone_write",
            Linkage::Import,
            &helper_signature,
        )
        .map_err(|error| format!("declare tagged clone/write helper: {error}"))?;

    let mut context = module.make_context();
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.returns.push(AbiParam::new(I32));
    let mut builder_context = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let entry = builder.create_block();
        let clone = builder.create_block();
        let deopt = builder.create_block();
        let normal = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let input_cell_ptrs = builder.block_params(entry)[0];
        let input_count = builder.block_params(entry)[1];
        let output_cell = builder.block_params(entry)[2];
        let expected_count = builder.ins().iconst(I64, 1);
        let arity_matches = builder
            .ins()
            .icmp(IntCC::Equal, input_count, expected_count);
        builder.ins().brif(arity_matches, clone, &[], deopt, &[]);

        builder.switch_to_block(clone);
        builder.seal_block(clone);

        let input_cell = builder
            .ins()
            .load(I64, MemFlags::trusted(), input_cell_ptrs, 0);
        let helper_ref = module.declare_func_in_func(helper_id, &mut builder.func);
        let helper_call = builder.ins().call(helper_ref, &[input_cell, output_cell]);
        let helper_status = builder.inst_results(helper_call)[0];
        let zero = builder.ins().iconst(I64, 0);
        let helper_normal = builder.ins().icmp(IntCC::Equal, helper_status, zero);
        builder.ins().brif(helper_normal, normal, &[], deopt, &[]);

        builder.switch_to_block(normal);
        builder.seal_block(normal);
        let normal_status = builder.ins().iconst(I32, 0);
        builder.ins().return_(&[normal_status]);

        builder.switch_to_block(deopt);
        builder.seal_block(deopt);
        let deopt_status = builder.ins().iconst(I32, 1);
        builder.ins().return_(&[deopt_status]);
        builder.finalize();
    }

    let function_id = module
        .declare_function(
            "tagged_callable_identity_entry_witness",
            Linkage::Export,
            &context.func.signature,
        )
        .map_err(|error| format!("declare tagged entry witness: {error}"))?;
    module
        .define_function(function_id, &mut context)
        .map_err(|error| format!("define tagged entry witness: {error}"))?;
    module.clear_context(&mut context);
    module
        .finalize_definitions()
        .map_err(|error| format!("finalize tagged entry witness: {error}"))?;
    let entry = unsafe {
        std::mem::transmute::<*const u8, JitFnTaggedCallableEntry>(
            module.get_finalized_function(function_id),
        )
    };
    Ok(TaggedCallableEntryWitness {
        entry,
        publication: None,
        _module: Box::leak(Box::new(module)),
    })
}

pub fn compile_tagged_callable_percent_hex_string_entry_witness(
) -> Result<TaggedCallableEntryWitness, String> {
    let mut flags = settings::builder();
    flags
        .set("opt_level", "speed")
        .map_err(|error| format!("set opt level: {error}"))?;
    let isa = cranelift_native::builder()
        .map_err(|error| format!("native isa builder: {error}"))?
        .finish(settings::Flags::new(flags))
        .map_err(|error| format!("finish native isa: {error}"))?;
    let mut jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    jit_builder.symbol(
        "jit_tagged_value_cell_percent_hex_string",
        crate::deopt::jit_tagged_value_cell_percent_hex_string as *const u8,
    );
    let mut module = JITModule::new(jit_builder);

    let mut helper_signature = module.make_signature();
    helper_signature.params.push(AbiParam::new(I64));
    helper_signature.params.push(AbiParam::new(I64));
    helper_signature.returns.push(AbiParam::new(I64));
    let helper_id = module
        .declare_function(
            "jit_tagged_value_cell_percent_hex_string",
            Linkage::Import,
            &helper_signature,
        )
        .map_err(|error| format!("declare tagged percent-hex helper: {error}"))?;

    let mut context = module.make_context();
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.returns.push(AbiParam::new(I32));
    let mut builder_context = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let entry = builder.create_block();
        let invoke = builder.create_block();
        let normal = builder.create_block();
        let deopt = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let input_cell_ptrs = builder.block_params(entry)[0];
        let input_count = builder.block_params(entry)[1];
        let output_cell = builder.block_params(entry)[2];
        let one = builder.ins().iconst(I64, 1);
        let arity_matches = builder.ins().icmp(IntCC::Equal, input_count, one);
        builder.ins().brif(arity_matches, invoke, &[], deopt, &[]);

        builder.switch_to_block(invoke);
        builder.seal_block(invoke);
        let input_cell = builder
            .ins()
            .load(I64, MemFlags::trusted(), input_cell_ptrs, 0);
        let helper_ref = module.declare_func_in_func(helper_id, &mut builder.func);
        let call = builder.ins().call(helper_ref, &[input_cell, output_cell]);
        let helper_status = builder.inst_results(call)[0];
        let zero = builder.ins().iconst(I64, 0);
        let helper_normal = builder.ins().icmp(IntCC::Equal, helper_status, zero);
        builder.ins().brif(helper_normal, normal, &[], deopt, &[]);

        builder.switch_to_block(normal);
        builder.seal_block(normal);
        let normal_status = builder.ins().iconst(I32, 0);
        builder.ins().return_(&[normal_status]);

        builder.switch_to_block(deopt);
        builder.seal_block(deopt);
        let deopt_status = builder.ins().iconst(I32, 1);
        builder.ins().return_(&[deopt_status]);
        builder.finalize();
    }

    let function_id = module
        .declare_function(
            "tagged_callable_percent_hex_string_entry_witness",
            Linkage::Export,
            &context.func.signature,
        )
        .map_err(|error| format!("declare tagged percent-hex entry witness: {error}"))?;
    module
        .define_function(function_id, &mut context)
        .map_err(|error| format!("define tagged percent-hex entry witness: {error}"))?;
    module.clear_context(&mut context);
    module
        .finalize_definitions()
        .map_err(|error| format!("finalize tagged percent-hex entry witness: {error}"))?;
    let entry = unsafe {
        std::mem::transmute::<*const u8, JitFnTaggedCallableEntry>(
            module.get_finalized_function(function_id),
        )
    };
    Ok(TaggedCallableEntryWitness {
        entry,
        publication: None,
        _module: Box::leak(Box::new(module)),
    })
}

pub fn compile_tagged_callable_call1_entry_witness() -> Result<TaggedCallableEntryWitness, String> {
    let mut flags = settings::builder();
    flags
        .set("opt_level", "speed")
        .map_err(|error| format!("set opt level: {error}"))?;
    let isa = cranelift_native::builder()
        .map_err(|error| format!("native isa builder: {error}"))?
        .finish(settings::Flags::new(flags))
        .map_err(|error| format!("finish native isa: {error}"))?;
    let mut jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    jit_builder.symbol(
        "jit_tagged_value_cell_call",
        crate::deopt::jit_tagged_value_cell_call as *const u8,
    );
    let mut module = JITModule::new(jit_builder);

    let mut helper_signature = module.make_signature();
    for _ in 0..4 {
        helper_signature.params.push(AbiParam::new(I64));
    }
    helper_signature.returns.push(AbiParam::new(I64));
    let helper_id = module
        .declare_function(
            "jit_tagged_value_cell_call",
            Linkage::Import,
            &helper_signature,
        )
        .map_err(|error| format!("declare tagged dynamic-call helper: {error}"))?;

    let mut context = module.make_context();
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.params.push(AbiParam::new(I64));
    context.func.signature.returns.push(AbiParam::new(I32));
    let mut builder_context = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let entry = builder.create_block();
        let call = builder.create_block();
        let non_normal = builder.create_block();
        let normal = builder.create_block();
        let abrupt = builder.create_block();
        let deopt = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let input_cell_ptrs = builder.block_params(entry)[0];
        let input_count = builder.block_params(entry)[1];
        let output_cell = builder.block_params(entry)[2];
        let expected_count = builder.ins().iconst(I64, 2);
        let arity_matches = builder
            .ins()
            .icmp(IntCC::Equal, input_count, expected_count);
        builder.ins().brif(arity_matches, call, &[], deopt, &[]);

        builder.switch_to_block(call);
        builder.seal_block(call);
        let callee_cell = builder
            .ins()
            .load(I64, MemFlags::trusted(), input_cell_ptrs, 0);
        let arg_table = builder
            .ins()
            .iadd_imm(input_cell_ptrs, std::mem::size_of::<usize>() as i64);
        let argc = builder.ins().iconst(I64, 1);
        let helper_ref = module.declare_func_in_func(helper_id, &mut builder.func);
        let helper_call = builder
            .ins()
            .call(helper_ref, &[callee_cell, arg_table, argc, output_cell]);
        let status = builder.inst_results(helper_call)[0];
        let zero = builder.ins().iconst(I64, 0);
        let is_normal = builder.ins().icmp(IntCC::Equal, status, zero);
        builder.ins().brif(is_normal, normal, &[], non_normal, &[]);

        builder.switch_to_block(non_normal);
        builder.seal_block(non_normal);
        let two = builder.ins().iconst(I64, 2);
        let is_abrupt = builder.ins().icmp(IntCC::Equal, status, two);
        builder.ins().brif(is_abrupt, abrupt, &[], deopt, &[]);

        builder.switch_to_block(normal);
        builder.seal_block(normal);
        let normal_status = builder.ins().iconst(I32, 0);
        builder.ins().return_(&[normal_status]);

        builder.switch_to_block(abrupt);
        builder.seal_block(abrupt);
        let abrupt_status = builder.ins().iconst(I32, 2);
        builder.ins().return_(&[abrupt_status]);

        builder.switch_to_block(deopt);
        builder.seal_block(deopt);
        let deopt_status = builder.ins().iconst(I32, 1);
        builder.ins().return_(&[deopt_status]);
        builder.finalize();
    }

    let function_id = module
        .declare_function(
            "tagged_callable_call1_entry_witness",
            Linkage::Export,
            &context.func.signature,
        )
        .map_err(|error| format!("declare tagged call entry witness: {error}"))?;
    module
        .define_function(function_id, &mut context)
        .map_err(|error| format!("define tagged call entry witness: {error}"))?;
    module.clear_context(&mut context);
    module
        .finalize_definitions()
        .map_err(|error| format!("finalize tagged call entry witness: {error}"))?;
    let entry = unsafe {
        std::mem::transmute::<*const u8, JitFnTaggedCallableEntry>(
            module.get_finalized_function(function_id),
        )
    };
    Ok(TaggedCallableEntryWitness {
        entry,
        publication: None,
        _module: Box::leak(Box::new(module)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translator::test_fixtures::{empty_proto, osr_proto_with_locals};
    use rusty_js_bytecode::compiler::{UpvalueDescriptor, UpvalueSource};
    use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16, Op};
    use rusty_js_bytecode::{Constant, ConstantsPool};

    fn nullish_predicate_proto() -> FunctionProto {
        let mut bytecode = Vec::new();
        let load_local = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadLocal);
            encode_u16(bytecode, slot);
        };
        load_local(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::PushUndef);
        encode_op(&mut bytecode, Op::StrictEq);
        encode_op(&mut bytecode, Op::JumpIfTrueKeep);
        encode_i32(&mut bytecode, 6);
        encode_op(&mut bytecode, Op::Pop);
        load_local(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::PushNull);
        encode_op(&mut bytecode, Op::StrictEq);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 18);
        empty_proto(bytecode, 1)
    }

    fn upvalue_branch_return_proto() -> FunctionProto {
        let mut bytecode = Vec::new();
        for slot in [0, 1] {
            encode_op(&mut bytecode, Op::LoadLocal);
            encode_u16(&mut bytecode, slot);
        }
        encode_op(&mut bytecode, Op::StrictEq);
        encode_op(&mut bytecode, Op::JumpIfFalse);
        encode_i32(&mut bytecode, 8);
        encode_op(&mut bytecode, Op::LoadUpvalue);
        encode_u16(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::Jump);
        encode_i32(&mut bytecode, 3);
        encode_op(&mut bytecode, Op::LoadUpvalue);
        encode_u16(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 25);
        let mut proto = empty_proto(bytecode, 2);
        proto.upvalues = (0..2)
            .map(|slot| UpvalueDescriptor {
                source: UpvalueSource::Local(slot),
                name: format!("capture{slot}"),
                is_fn_self_name: false,
            })
            .collect();
        proto
    }

    fn strict_equality_undef_return_proto() -> FunctionProto {
        let mut bytecode = Vec::new();
        for slot in [0, 1] {
            encode_op(&mut bytecode, Op::LoadLocal);
            encode_u16(&mut bytecode, slot);
        }
        encode_op(&mut bytecode, Op::StrictNe);
        encode_op(&mut bytecode, Op::JumpIfFalse);
        encode_i32(&mut bytecode, 2);
        encode_op(&mut bytecode, Op::PushTrue);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        empty_proto(bytecode, 2)
    }

    fn object_like_predicate_proto() -> FunctionProto {
        let mut constants = ConstantsPool::new();
        let object = constants.intern_literal(Constant::String("object".to_string()));
        let function = constants.intern_literal(Constant::String("function".to_string()));
        let mut bytecode = Vec::new();
        let load_local = |bytecode: &mut Vec<u8>| {
            encode_op(bytecode, Op::LoadLocal);
            encode_u16(bytecode, 0);
        };
        let push_literal = |bytecode: &mut Vec<u8>, literal| {
            encode_op(bytecode, Op::PushLiteral);
            encode_u16(
                bytecode,
                u16::try_from(literal).expect("fixture literals fit PushLiteral"),
            );
        };
        load_local(&mut bytecode);
        encode_op(&mut bytecode, Op::Typeof);
        push_literal(&mut bytecode, object);
        encode_op(&mut bytecode, Op::StrictEq);
        encode_op(&mut bytecode, Op::JumpIfTrueKeep);
        encode_i32(&mut bytecode, 9);
        encode_op(&mut bytecode, Op::Pop);
        load_local(&mut bytecode);
        encode_op(&mut bytecode, Op::Typeof);
        push_literal(&mut bytecode, function);
        encode_op(&mut bytecode, Op::StrictEq);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 24);
        let mut proto = empty_proto(bytecode, 1);
        proto.constants = constants;
        proto
    }

    fn primitive_prefix_call_proto() -> FunctionProto {
        let mut constants = ConstantsPool::new();
        let literals = ["string", "number", "bigint", "boolean", "symbol"]
            .map(|value| constants.intern_literal(Constant::String(value.to_string())));
        let mut bytecode = Vec::new();
        let local = |bytecode: &mut Vec<u8>, op, slot| {
            encode_op(bytecode, op);
            encode_u16(bytecode, slot);
        };
        local(&mut bytecode, Op::LoadLocal, 0);
        encode_op(&mut bytecode, Op::Typeof);
        local(&mut bytecode, Op::StoreLocal, 1);
        for (literal, offset) in literals.into_iter().zip([53, 41, 29, 17, 5]) {
            local(&mut bytecode, Op::LoadLocal, 1);
            encode_op(&mut bytecode, Op::PushLiteral);
            encode_u16(
                &mut bytecode,
                u16::try_from(literal).expect("fixture literals fit PushLiteral"),
            );
            encode_op(&mut bytecode, Op::StrictEq);
            encode_op(&mut bytecode, Op::JumpIfTrue);
            encode_i32(&mut bytecode, offset);
        }
        encode_op(&mut bytecode, Op::Jump);
        encode_i32(&mut bytecode, 2);
        encode_op(&mut bytecode, Op::PushTrue);
        encode_op(&mut bytecode, Op::Return);
        local(&mut bytecode, Op::LoadUpvalue, 0);
        local(&mut bytecode, Op::LoadLocal, 0);
        encode_op(&mut bytecode, Op::Call);
        bytecode.push(1);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 84);
        let mut proto = osr_proto_with_locals(bytecode, 2);
        proto.params = 1;
        proto.function_length = 1;
        proto.constants = constants;
        proto.upvalues = vec![UpvalueDescriptor {
            source: UpvalueSource::Local(0),
            name: "fallback".to_string(),
            is_fn_self_name: false,
        }];
        proto
    }

    fn boxed_instanceof_proto() -> FunctionProto {
        let mut constants = ConstantsPool::new();
        let global = |constants: &mut ConstantsPool, name: &str| {
            u16::try_from(constants.intern(Constant::String(name.to_string())))
                .expect("fixture global name fits")
        };
        let function = u16::try_from(constants.intern_literal(Constant::String("function".into())))
            .expect("fixture literal fits");
        let string = global(&mut constants, "String");
        let number = global(&mut constants, "Number");
        let boolean = global(&mut constants, "Boolean");
        let symbol = global(&mut constants, "Symbol");
        let bigint = global(&mut constants, "BigInt");
        let mut bytecode = Vec::new();
        let local = |bytecode: &mut Vec<u8>| {
            encode_op(bytecode, Op::LoadLocal);
            encode_u16(bytecode, 0);
        };
        let global = |bytecode: &mut Vec<u8>, op: Op, index: u16| {
            encode_op(bytecode, op);
            encode_u16(bytecode, index);
        };
        let jump = |bytecode: &mut Vec<u8>, op: Op, offset: i32| {
            encode_op(bytecode, op);
            encode_i32(bytecode, offset);
        };
        for (index, offset) in [(string, 8), (number, 8), (boolean, 22)] {
            local(&mut bytecode);
            global(&mut bytecode, Op::LoadGlobal, index);
            encode_op(&mut bytecode, Op::Instanceof);
            jump(&mut bytecode, Op::JumpIfTrueKeep, offset);
            encode_op(&mut bytecode, Op::Pop);
        }
        global(&mut bytecode, Op::LoadGlobalOrUndef, symbol);
        encode_op(&mut bytecode, Op::Typeof);
        global(&mut bytecode, Op::PushLiteral, function);
        encode_op(&mut bytecode, Op::StrictEq);
        jump(&mut bytecode, Op::JumpIfFalseKeep, 8);
        encode_op(&mut bytecode, Op::Pop);
        local(&mut bytecode);
        global(&mut bytecode, Op::LoadGlobal, symbol);
        encode_op(&mut bytecode, Op::Instanceof);
        jump(&mut bytecode, Op::JumpIfTrueKeep, 22);
        encode_op(&mut bytecode, Op::Pop);
        global(&mut bytecode, Op::LoadGlobalOrUndef, bigint);
        encode_op(&mut bytecode, Op::Typeof);
        global(&mut bytecode, Op::PushLiteral, function);
        encode_op(&mut bytecode, Op::StrictEq);
        jump(&mut bytecode, Op::JumpIfFalseKeep, 8);
        encode_op(&mut bytecode, Op::Pop);
        local(&mut bytecode);
        global(&mut bytecode, Op::LoadGlobal, bigint);
        encode_op(&mut bytecode, Op::Instanceof);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 89);
        let mut proto = empty_proto(bytecode, 1);
        proto.constants = constants;
        proto
    }

    fn unary_percent_hex_string_proto() -> FunctionProto {
        let mut constants = ConstantsPool::new();
        let percent = constants.intern_literal(Constant::String("%".to_string()));
        let hex = constants.intern_literal(Constant::String("0123456789ABCDEF".to_string()));
        let mut bytecode = Vec::new();
        let local = |bytecode: &mut Vec<u8>, op, slot| {
            encode_op(bytecode, op);
            encode_u16(bytecode, slot);
        };
        let literal = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::PushLiteral);
            encode_u16(bytecode, slot);
        };
        let i32 = |bytecode: &mut Vec<u8>, value: i32| {
            encode_op(bytecode, Op::PushI32);
            bytecode.extend_from_slice(&value.to_le_bytes());
        };
        literal(
            &mut bytecode,
            u16::try_from(percent).expect("fixture literal fits PushLiteral"),
        );
        local(&mut bytecode, Op::InitLocal, 1);
        literal(
            &mut bytecode,
            u16::try_from(hex).expect("fixture literal fits PushLiteral"),
        );
        local(&mut bytecode, Op::LoadLocal, 1);
        local(&mut bytecode, Op::LoadLocal, 0);
        i32(&mut bytecode, 4);
        encode_op(&mut bytecode, Op::Shr);
        i32(&mut bytecode, 15);
        encode_op(&mut bytecode, Op::BitAnd);
        encode_op(&mut bytecode, Op::GetIndex);
        encode_op(&mut bytecode, Op::Add);
        local(&mut bytecode, Op::LoadLocal, 1);
        local(&mut bytecode, Op::LoadLocal, 0);
        i32(&mut bytecode, 15);
        encode_op(&mut bytecode, Op::BitAnd);
        encode_op(&mut bytecode, Op::GetIndex);
        encode_op(&mut bytecode, Op::Add);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 45);
        let mut proto = osr_proto_with_locals(bytecode, 2);
        proto.params = 1;
        proto.function_length = 1;
        proto.constants = constants;
        proto
    }

    fn multicall_branch_proto() -> FunctionProto {
        let mut bytecode = Vec::new();
        let load_local = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadLocal);
            encode_u16(bytecode, slot);
        };
        let load_upvalue = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadUpvalue);
            encode_u16(bytecode, slot);
        };
        let call = |bytecode: &mut Vec<u8>, argc| {
            encode_op(bytecode, Op::Call);
            bytecode.push(argc);
        };
        let jump = |bytecode: &mut Vec<u8>, op, offset| {
            encode_op(bytecode, op);
            encode_i32(bytecode, offset);
        };
        load_local(&mut bytecode, 2);
        load_local(&mut bytecode, 0);
        call(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Not);
        jump(&mut bytecode, Op::JumpIfFalse, 30);
        load_local(&mut bytecode, 2);
        load_local(&mut bytecode, 1);
        call(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Not);
        jump(&mut bytecode, Op::JumpIfFalse, 8);
        load_upvalue(&mut bytecode, 0);
        jump(&mut bytecode, Op::Jump, 3);
        load_upvalue(&mut bytecode, 1);
        jump(&mut bytecode, Op::Jump, 39);
        load_local(&mut bytecode, 2);
        load_local(&mut bytecode, 1);
        call(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Not);
        jump(&mut bytecode, Op::JumpIfFalse, 8);
        load_upvalue(&mut bytecode, 1);
        jump(&mut bytecode, Op::Jump, 17);
        load_upvalue(&mut bytecode, 2);
        for slot in [0, 1, 3, 4] {
            load_local(&mut bytecode, slot);
        }
        call(&mut bytecode, 4);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 85);
        let mut proto = empty_proto(bytecode, 5);
        proto.upvalues = (0..3)
            .map(|slot| UpvalueDescriptor {
                source: UpvalueSource::Local(slot),
                name: format!("upvalue{slot}"),
                is_fn_self_name: false,
            })
            .collect();
        proto
    }

    fn equality_body_proto() -> FunctionProto {
        let mut bytecode = Vec::new();
        let load_local = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadLocal);
            encode_u16(bytecode, slot);
        };
        let load_upvalue = |bytecode: &mut Vec<u8>, slot| {
            encode_op(bytecode, Op::LoadUpvalue);
            encode_u16(bytecode, slot);
        };
        let call = |bytecode: &mut Vec<u8>, argc| {
            encode_op(bytecode, Op::Call);
            bytecode.push(argc);
        };
        let truthy_branch = |bytecode: &mut Vec<u8>, offset| {
            encode_op(bytecode, Op::JumpIfTrueKeep);
            encode_i32(bytecode, offset);
        };
        for (is_upvalue, slot) in [(true, 0), (false, 0), (false, 1), (true, 1), (true, 2)] {
            if is_upvalue {
                load_upvalue(&mut bytecode, slot);
            } else {
                load_local(&mut bytecode, slot);
            }
        }
        call(&mut bytecode, 4);
        truthy_branch(&mut bytecode, 18);
        encode_op(&mut bytecode, Op::Pop);
        for (is_upvalue, slot) in [(true, 0), (false, 0), (false, 1), (true, 3), (true, 4)] {
            if is_upvalue {
                load_upvalue(&mut bytecode, slot);
            } else {
                load_local(&mut bytecode, slot);
            }
        }
        call(&mut bytecode, 4);
        truthy_branch(&mut bytecode, 21);
        encode_op(&mut bytecode, Op::Pop);
        for (is_upvalue, slot) in [
            (true, 0),
            (false, 0),
            (false, 1),
            (true, 5),
            (true, 6),
            (false, 2),
        ] {
            if is_upvalue {
                load_upvalue(&mut bytecode, slot);
            } else {
                load_local(&mut bytecode, slot);
            }
        }
        call(&mut bytecode, 5);
        truthy_branch(&mut bytecode, 4);
        encode_op(&mut bytecode, Op::Pop);
        load_upvalue(&mut bytecode, 7);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        assert_eq!(bytecode.len(), 77);
        let mut proto = empty_proto(bytecode, 3);
        proto.upvalues = (0..8)
            .map(|slot| UpvalueDescriptor {
                source: UpvalueSource::Local(slot),
                name: format!("upvalue{slot}"),
                is_fn_self_name: false,
            })
            .collect();
        proto
    }

    #[test]
    fn identity_candidate_uses_bytecode_not_function_identity() {
        let mut bytecode = Vec::new();
        encode_op(&mut bytecode, Op::LoadArg);
        encode_u16(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::Return);
        let mut proto = empty_proto(bytecode, 1);
        proto.display_name = "deliberately-irrelevant".to_string();
        assert!(tagged_callable_identity_bytecode_candidate(&proto));
        let witness = compile_tagged_callable_identity_entry_for_proto(&proto)
            .expect("admitted identity should compile");
        assert!(witness.matches_proto(&proto));
    }

    #[test]
    fn identity_candidate_refuses_effectful_or_captured_bodies() {
        let mut bytecode = Vec::new();
        encode_op(&mut bytecode, Op::LoadArg);
        encode_u16(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::PushI32);
        bytecode.extend_from_slice(&1_i32.to_le_bytes());
        encode_op(&mut bytecode, Op::Add);
        encode_op(&mut bytecode, Op::Return);
        let proto = empty_proto(bytecode, 1);
        assert!(!tagged_callable_identity_bytecode_candidate(&proto));
        let mut identity_bytecode = Vec::new();
        encode_op(&mut identity_bytecode, Op::LoadArg);
        encode_u16(&mut identity_bytecode, 0);
        encode_op(&mut identity_bytecode, Op::Return);
        let identity = empty_proto(identity_bytecode, 1);
        let witness =
            compile_tagged_callable_identity_entry_for_proto(&identity).expect("identity witness");
        assert!(!witness.matches_proto(&proto));
    }

    #[test]
    fn call1_candidate_is_exact_and_prototype_bound() {
        let mut bytecode = Vec::new();
        for slot in [0, 1] {
            encode_op(&mut bytecode, Op::LoadLocal);
            encode_u16(&mut bytecode, slot);
        }
        encode_op(&mut bytecode, Op::Call);
        bytecode.push(1);
        encode_op(&mut bytecode, Op::Return);
        encode_op(&mut bytecode, Op::ReturnUndef);
        let proto = empty_proto(bytecode.clone(), 2);
        assert!(tagged_callable_call1_bytecode_candidate(&proto));
        let witness = compile_tagged_callable_call1_entry_for_proto(&proto)
            .expect("exact call1 should compile");
        assert!(witness.matches_proto(&proto));

        bytecode[7] = 2;
        let wrong_arity = empty_proto(bytecode, 2);
        assert!(!witness.matches_proto(&wrong_arity));
    }

    #[test]
    fn multicall_branch_candidate_requires_every_continuation_coordinate() {
        let proto = multicall_branch_proto();
        assert!(tagged_callable_multicall_branch_body_candidate(&proto));
        assert_eq!(
            tagged_callable_multicall_branch_body_plan(&proto),
            Some(TaggedCallableMulticallBranchBodyPlan {
                unary_calls: [
                    TaggedCallableUnaryCallPlan {
                        call_pc: 6,
                        resume_pc: 8,
                        callee: TaggedCallableValueLocation::Local(2),
                        argument: TaggedCallableValueLocation::Local(0),
                    },
                    TaggedCallableUnaryCallPlan {
                        call_pc: 20,
                        resume_pc: 22,
                        callee: TaggedCallableValueLocation::Local(2),
                        argument: TaggedCallableValueLocation::Local(1),
                    },
                    TaggedCallableUnaryCallPlan {
                        call_pc: 50,
                        resume_pc: 52,
                        callee: TaggedCallableValueLocation::Local(2),
                        argument: TaggedCallableValueLocation::Local(1),
                    },
                ],
                terminal_call_pc: 81,
                terminal_callee: TaggedCallableValueLocation::Upvalue(2),
                terminal_arguments: [
                    TaggedCallableValueLocation::Local(0),
                    TaggedCallableValueLocation::Local(1),
                    TaggedCallableValueLocation::Local(3),
                    TaggedCallableValueLocation::Local(4),
                ],
                return_pc: 83,
            })
        );

        let mut wrong_target = proto.clone();
        wrong_target.bytecode[10] = 29;
        assert!(!tagged_callable_multicall_branch_body_candidate(
            &wrong_target
        ));

        let mut wrong_terminal_arity = proto;
        wrong_terminal_arity.bytecode[82] = 3;
        assert!(!tagged_callable_multicall_branch_body_candidate(
            &wrong_terminal_arity
        ));
        assert!(tagged_callable_multicall_branch_body_plan(&wrong_terminal_arity).is_none());
    }

    #[test]
    fn multicall_branch_sequence_outcome_requires_complete_body_plan() {
        let proto = multicall_branch_proto();
        assert_eq!(
            tagged_callable_multicall_branch_sequence_outcome(&proto, false, false),
            Some(TaggedCallableMulticallBranchSequenceOutcome::ReturnUpvalue(
                0
            ))
        );
        assert_eq!(
            tagged_callable_multicall_branch_sequence_outcome(&proto, false, true),
            Some(TaggedCallableMulticallBranchSequenceOutcome::ReturnUpvalue(
                1
            ))
        );
        assert_eq!(
            tagged_callable_multicall_branch_sequence_outcome(&proto, true, true),
            Some(TaggedCallableMulticallBranchSequenceOutcome::ReturnUpvalue(
                1
            ))
        );
        assert_eq!(
            tagged_callable_multicall_branch_sequence_outcome(&proto, true, false),
            Some(TaggedCallableMulticallBranchSequenceOutcome::TerminalCall)
        );

        let mut wrong_branch = proto;
        wrong_branch.bytecode[10] = 29;
        assert!(
            tagged_callable_multicall_branch_sequence_outcome(&wrong_branch, false, false)
                .is_none()
        );
    }

    #[test]
    fn equality_body_plan_requires_every_call_and_branch_coordinate() {
        let proto = equality_body_proto();
        let plan = tagged_callable_equality_body_plan(&proto).expect("equality body plan");
        assert_eq!(plan.return_pc, 75);
        assert_eq!(plan.calls[0].call_pc, 15);
        assert_eq!(plan.calls[0].resume_pc, 17);
        assert_eq!(plan.calls[0].truthy_target_pc, 40);
        assert_eq!(plan.calls[1].call_pc, 38);
        assert_eq!(plan.calls[1].truthy_target_pc, 66);
        assert_eq!(plan.calls[2].call_pc, 64);
        assert_eq!(plan.calls[2].argument_count, 5);
        assert_eq!(plan.calls[2].truthy_target_pc, 75);

        let mut wrong_branch = proto;
        wrong_branch.bytecode[18] = 17;
        assert!(tagged_callable_equality_body_plan(&wrong_branch).is_none());
    }

    #[test]
    fn nullish_predicate_plan_requires_complete_pure_short_circuit_body() {
        let proto = nullish_predicate_proto();
        assert_eq!(
            tagged_callable_nullish_predicate_body_plan(&proto),
            Some(TaggedCallableNullishPredicateBodyPlan {
                input_local: 0,
                return_pc: 16,
            })
        );

        let mut wrong_target = proto.clone();
        wrong_target.bytecode[6] = 5;
        assert!(tagged_callable_nullish_predicate_body_plan(&wrong_target).is_none());

        let mut effectful = proto;
        effectful.bytecode[14] = Op::PushTrue as u8;
        assert!(tagged_callable_nullish_predicate_body_plan(&effectful).is_none());
    }

    #[test]
    fn upvalue_branch_return_plan_requires_complete_branch_and_capture_shape() {
        let proto = upvalue_branch_return_proto();
        assert_eq!(
            tagged_callable_upvalue_branch_return_plan(&proto),
            Some(TaggedCallableUpvalueBranchReturnPlan {
                lhs_local: 0,
                rhs_local: 1,
                true_upvalue: 0,
                false_upvalue: 1,
                strict_eq_pc: 6,
                false_branch_pc: 7,
                return_pc: 23,
            })
        );

        let mut wrong_jump = proto.clone();
        wrong_jump.bytecode[15] = Op::Return as u8;
        assert!(tagged_callable_upvalue_branch_return_plan(&wrong_jump).is_none());

        let mut wrong_comparison = proto.clone();
        wrong_comparison.bytecode[6] = Op::Add as u8;
        assert!(tagged_callable_upvalue_branch_return_plan(&wrong_comparison).is_none());

        let mut wrong_terminal = proto.clone();
        wrong_terminal.bytecode[23] = Op::Pop as u8;
        assert!(tagged_callable_upvalue_branch_return_plan(&wrong_terminal).is_none());

        let mut swapped_capture = proto;
        swapped_capture.bytecode[13] = 1;
        assert!(tagged_callable_upvalue_branch_return_plan(&swapped_capture).is_none());
    }

    #[test]
    fn strict_equality_undef_return_plan_requires_terminal_equal_edge() {
        let proto = strict_equality_undef_return_proto();
        assert_eq!(
            tagged_callable_strict_equality_undef_return_plan(&proto),
            Some(TaggedCallableStrictEqualityUndefReturnPlan {
                equal_return_pc: 14
            })
        );
        let mut wrong_target = proto.clone();
        wrong_target.bytecode[8] = 1;
        assert!(tagged_callable_strict_equality_undef_return_plan(&wrong_target).is_none());
        let mut wrong_terminal = proto;
        wrong_terminal.bytecode[14] = Op::Return as u8;
        assert!(tagged_callable_strict_equality_undef_return_plan(&wrong_terminal).is_none());
    }

    #[test]
    fn object_like_predicate_plan_requires_exact_literals_and_short_circuit() {
        let proto = object_like_predicate_proto();
        assert_eq!(
            tagged_callable_object_like_predicate_body_plan(&proto),
            Some(TaggedCallableObjectLikePredicateBodyPlan {
                input_local: 0,
                return_pc: 22,
            })
        );

        let mut wrong_target = proto.clone();
        wrong_target.bytecode[9] = 8;
        assert!(tagged_callable_object_like_predicate_body_plan(&wrong_target).is_none());

        let mut wrong_literal = proto.clone();
        let replacement = wrong_literal
            .constants
            .intern_literal(Constant::String("string".to_string()));
        let replacement = u16::try_from(replacement).expect("fixture literal fits PushLiteral");
        wrong_literal.bytecode[5] = replacement as u8;
        wrong_literal.bytecode[6] = (replacement >> 8) as u8;
        assert!(tagged_callable_object_like_predicate_body_plan(&wrong_literal).is_none());

        let mut effectful = proto;
        effectful.bytecode[14] = Op::LoadUpvalue as u8;
        assert!(tagged_callable_object_like_predicate_body_plan(&effectful).is_none());
    }

    #[test]
    fn primitive_prefix_call_plan_requires_complete_literals_and_fallback_edge() {
        let proto = primitive_prefix_call_proto();
        assert_eq!(
            tagged_callable_primitive_prefix_call_body_plan(&proto),
            Some(TaggedCallablePrimitivePrefixCallBodyPlan {
                input_local: 0,
                type_local: 1,
                fallback_callee_upvalue: 0,
                fallback_call_pc: 80,
                fallback_resume_pc: 82,
                primitive_return_pc: 72,
            })
        );
        let mut wrong_literal = proto.clone();
        let replacement = wrong_literal
            .constants
            .intern_literal(Constant::String("object".to_string()));
        let replacement = u16::try_from(replacement).expect("fixture literal fits PushLiteral");
        wrong_literal.bytecode[11] = replacement as u8;
        wrong_literal.bytecode[12] = (replacement >> 8) as u8;
        assert!(tagged_callable_primitive_prefix_call_body_plan(&wrong_literal).is_none());
        let mut wrong_jump = proto.clone();
        wrong_jump.bytecode[15] = 52;
        assert!(tagged_callable_primitive_prefix_call_body_plan(&wrong_jump).is_none());
        let mut wrong_fallback = proto;
        wrong_fallback.bytecode[81] = 0;
        assert!(tagged_callable_primitive_prefix_call_body_plan(&wrong_fallback).is_none());
    }

    #[test]
    fn boxed_instanceof_plan_requires_the_full_observable_protocol_shape() {
        let proto = boxed_instanceof_proto();
        let plan = tagged_callable_boxed_instanceof_body_plan(&proto).expect("boxed plan");
        assert_eq!(plan.input_local, 0);
        assert_eq!(plan.instanceof_pcs, [6, 19, 32, 59, 86]);
        assert_eq!(plan.return_pc, 87);
        for (index, expected) in plan
            .direct_constructor_name_constants
            .into_iter()
            .zip(["String", "Number", "Boolean"])
        {
            assert!(matches!(
                proto.constants.get(index),
                Some(Constant::String(name)) if name == expected
            ));
        }

        let mut wrong_global = proto.clone();
        let object = wrong_global
            .constants
            .intern(Constant::String("Object".into())) as u16;
        wrong_global.bytecode[4] = object as u8;
        wrong_global.bytecode[5] = (object >> 8) as u8;
        assert!(tagged_callable_boxed_instanceof_body_plan(&wrong_global).is_none());

        let mut wrong_protocol = proto;
        wrong_protocol.bytecode[59] = Op::StrictEq as u8;
        assert!(tagged_callable_boxed_instanceof_body_plan(&wrong_protocol).is_none());
    }

    #[test]
    fn unary_percent_hex_string_plan_requires_complete_literal_and_opcode_shape() {
        let proto = unary_percent_hex_string_proto();
        assert_eq!(
            tagged_callable_unary_percent_hex_string_body_plan(&proto),
            Some(TaggedCallableUnaryPercentHexStringBodyPlan {
                input_local: 0,
                accumulator_local: 1,
                return_pc: 43,
            })
        );

        let mut wrong_literal = proto.clone();
        let replacement = wrong_literal
            .constants
            .intern(Constant::String("0123456789abcdef".to_string()));
        wrong_literal.bytecode[7] = replacement as u8;
        wrong_literal.bytecode[8] = (replacement >> 8) as u8;
        assert!(tagged_callable_unary_percent_hex_string_body_plan(&wrong_literal).is_none());

        let mut effectful = proto;
        effectful.bytecode[27] = Op::Call as u8;
        assert!(tagged_callable_unary_percent_hex_string_body_plan(&effectful).is_none());
    }

    #[test]
    fn unary_percent_hex_entry_publication_is_exactly_proto_bound() {
        let proto = unary_percent_hex_string_proto();
        let witness = compile_tagged_callable_percent_hex_string_entry_for_proto(&proto)
            .expect("exact percent-hex body should publish a witness");
        assert!(witness.matches_proto(&proto));

        let mut changed = proto.clone();
        let replacement = changed
            .constants
            .intern(Constant::String("0123456789abcdef".to_string()));
        changed.bytecode[7] = replacement as u8;
        changed.bytecode[8] = (replacement >> 8) as u8;
        assert!(!witness.matches_proto(&changed));
        assert!(compile_tagged_callable_percent_hex_string_entry_for_proto(&changed).is_err());
    }
}
