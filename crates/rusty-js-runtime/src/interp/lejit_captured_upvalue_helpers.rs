use super::consume_op;
use super::host_helpers::entry_object_is_buffer_instance;
use super::lejit_direct_call_helpers::{
    callee_bytecode_effect_descriptor_for_closure, callee_param_object_access_masks,
    callee_param_object_use_mask, captured_value_helper_call_writeback_unsupported_reason,
    captured_value_upvalue_helper_call_writeback_arity,
};
use super::lejit_osr_types::{
    DirectCalleeCapturedRewrite, DirectCalleeHostObjectGuard, DirectCalleeNumericWriteback,
    DirectCalleeStableCalleeGuard, DirectCalleeStableObjectGuard, DirectCalleeValueWriteback,
};
use super::object_storage::{direct_objret_binary_tree_factory, direct_objret_closure_factory};
use super::osr_admission::osr_remap_rewritten_jump_targets;
use super::Runtime;
use crate::value::{CapturedBinding, Value};
use rusty_js_bytecode::op::{decode_u16, Op};
use std::cell::Cell;

thread_local! {
    static SCRIPT_GLOBAL_VALUE_STORE_REJECTED: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn clear_script_global_value_store_rejected() {
    SCRIPT_GLOBAL_VALUE_STORE_REJECTED.with(|flag| flag.set(false));
}

pub(super) fn take_script_global_value_store_rejected() -> bool {
    SCRIPT_GLOBAL_VALUE_STORE_REJECTED.with(|flag| {
        let rejected = flag.get();
        flag.set(false);
        rejected
    })
}

pub(super) fn mark_script_global_value_store_rejected() {
    SCRIPT_GLOBAL_VALUE_STORE_REJECTED.with(|flag| flag.set(true));
}

pub(super) fn direct_callee_captured_upvalue_rewrite(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
) -> Result<DirectCalleeCapturedRewrite, &'static str> {
    let source = &closure.proto;
    if source.upvalues.is_empty() {
        return Err("no captured upvalues");
    }

    let mut locals = source.locals.clone();
    let mut bytecode = Vec::with_capacity(source.bytecode.len() + source.upvalues.len() * 6);
    let mut callee_guards = Vec::new();
    let mut callee_specs = Vec::new();
    let mut host_object_guards = Vec::new();
    let mut host_object_specs = Vec::new();
    let mut stable_object_guards = Vec::new();
    let mut stable_object_specs = Vec::new();
    let mut numeric_specs = Vec::new();
    let mut numeric_writebacks = Vec::new();
    let mut value_writebacks = Vec::new();
    let mut numeric_upvalue_locals: std::collections::HashMap<usize, u16> =
        std::collections::HashMap::new();
    let mut rewrote_any = false;
    let mut pc = 0usize;
    let mut pc_map: Vec<(usize, usize)> = Vec::new();
    let mut jump_sites: Vec<(usize, usize)> = Vec::new();

    while pc < source.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&source.bytecode, &mut pc) else {
            return Err("malformed opcode");
        };
        let operand_end = pc
            .checked_add(op.operand_size())
            .ok_or("malformed operand length")?;
        if operand_end > source.bytecode.len() {
            return Err("truncated operand");
        }
        let new_pc = bytecode.len();
        pc_map.push((op_pc, new_pc));

        if matches!(op, Op::LoadUpvalue) {
            let upvalue_slot = usize::from(decode_u16(&source.bytecode, pc));
            let cell = closure
                .upvalues
                .get(upvalue_slot)
                .ok_or("upvalue slot missing")?;
            let value = cell.borrow();
            let local_slot = u16::try_from(locals.len()).map_err(|_| "too many locals")?;
            match &*value {
                Value::Object(object_id) => {
                    let object = rt.obj(*object_id);
                    if let crate::value::InternalKind::Closure(callee) = &object.internal_kind {
                        if callee.proto.is_class_constructor
                            || callee.proto.is_async
                            || callee.proto.is_generator
                            || callee.jit_disabled.get()
                        {
                            return Err("captured closure object not direct-callee eligible");
                        }
                        bytecode.push(Op::LoadUpvalue as u8);
                        bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                        bytecode.push(Op::InitLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        bytecode.push(Op::LoadLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        let upvalue_name = source
                            .upvalues
                            .get(upvalue_slot)
                            .map(|desc| desc.name.as_str())
                            .unwrap_or("<unnamed>");
                        locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                            name: format!(
                                "<direct-callee.upvalue.{upvalue_slot}.{upvalue_name}.callee>"
                            ),
                            kind: rusty_js_ast::VariableKind::Var,
                            depth: 0,
                            top_level_lexical: false,
                            script_global_var: false,
                            pure_local_no_mirror: true,
                        });
                        callee_specs.push(rusty_js_jit::StableCalleePreloadSpec {
                            callee_slot: local_slot,
                            callee_payload: i64::from(object_id.0),
                            object_return_nonnull_guard_factory: direct_objret_closure_factory(
                                &callee.proto,
                            )
                                || direct_objret_binary_tree_factory(&callee.proto),
                            string_return_arity: None,
                            numeric_return_arity:
                                rusty_js_jit::function_proto_returns_numeric_like(&callee.proto)
                                    .then_some(callee.proto.params as u8),
                            object_arg_param_mask: callee_param_object_use_mask(&callee.proto),
                            object_mutation_arg_param_mask: callee_param_object_access_masks(
                                &callee.proto,
                            )
                            .mutation_mask,
                            bytecode_effect_descriptor:
                                callee_bytecode_effect_descriptor_for_closure(rt, callee.as_ref()),
                            pure_primitive_boolean_predicate_effect:
                                rusty_js_jit::pure_primitive_boolean_predicate_effect_candidate(
                                    &callee.proto,
                                ),
                        });
                        callee_guards.push(DirectCalleeStableCalleeGuard {
                            upvalue_slot,
                            object_id: *object_id,
                        });
                        rewrote_any = true;
                        pc = operand_end;
                        continue;
                    }
                    bytecode.push(Op::LoadUpvalue as u8);
                    bytecode.extend_from_slice(&(upvalue_slot as u16).to_le_bytes());
                    bytecode.push(Op::InitLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    bytecode.push(Op::LoadLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    let upvalue_name = source
                        .upvalues
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!(
                            "<direct-callee.upvalue.{upvalue_slot}.{upvalue_name}.object>"
                        ),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    if entry_object_is_buffer_instance(object) {
                        host_object_specs.push(rusty_js_jit::StableHostObjectPreloadSpec {
                            local_slot,
                            object_payload: i64::from(object_id.0),
                            object_kind: rusty_js_jit::ic_table::HostNativeObjectKind::Buffer,
                        });
                        host_object_guards.push(DirectCalleeHostObjectGuard {
                            upvalue_slot,
                            object_id: *object_id,
                        });
                    } else if matches!(object.internal_kind, crate::value::InternalKind::Ordinary) {
                        stable_object_specs.push(rusty_js_jit::StableObjectUpvaluePreloadSpec {
                            upvalue_slot: Some(upvalue_slot as u16),
                            local_slot,
                            object_payload: i64::from(object_id.0),
                            numeric_return_arity: None,
                            object_return_nonnull_guard_factory: false,
                            object_arg_param_mask: 0,
                            object_mutation_arg_param_mask: 0,
                        });
                        stable_object_guards.push(DirectCalleeStableObjectGuard {
                            upvalue_slot,
                            object_id: *object_id,
                            object_content_epoch: rt.object_content_epoch(*object_id),
                        });
                    } else {
                        return Err(match &object.internal_kind {
                            crate::value::InternalKind::Closure(_) => {
                                "captured closure object upvalue unsupported"
                            }
                            crate::value::InternalKind::Function(_) => {
                                "captured function object upvalue unsupported"
                            }
                            crate::value::InternalKind::BoundFunction(_) => {
                                "captured bound function object upvalue unsupported"
                            }
                            _ => "captured non-buffer object upvalue unsupported",
                        });
                    }
                    rewrote_any = true;
                    pc = operand_end;
                    continue;
                }
                Value::Number(n) if n.is_finite() => {
                    if let Some(local_slot) = numeric_upvalue_locals.get(&upvalue_slot).copied() {
                        bytecode.push(Op::LoadLocal as u8);
                        bytecode.extend_from_slice(&local_slot.to_le_bytes());
                        pc = operand_end;
                        continue;
                    }
                    if source.params > 1 {
                        return Err(
                            "numeric writeback ABI only supports zero-or-one-param callees",
                        );
                    }
                    if !numeric_writebacks.is_empty() {
                        return Err("multiple numeric writebacks unsupported");
                    }
                    let numeric_arg_slot = source.params;
                    bytecode.push(Op::LoadArg as u8);
                    bytecode.extend_from_slice(&numeric_arg_slot.to_le_bytes());
                    bytecode.push(Op::InitLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    bytecode.push(Op::LoadLocal as u8);
                    bytecode.extend_from_slice(&local_slot.to_le_bytes());
                    let upvalue_name = source
                        .upvalues
                        .get(upvalue_slot)
                        .map(|desc| desc.name.as_str())
                        .unwrap_or("<unnamed>");
                    locals.push(rusty_js_bytecode::compiler::LocalDescriptor {
                        name: format!(
                            "<direct-callee.upvalue.{upvalue_slot}.{upvalue_name}.number>"
                        ),
                        kind: rusty_js_ast::VariableKind::Var,
                        depth: 0,
                        top_level_lexical: false,
                        script_global_var: false,
                        pure_local_no_mirror: true,
                    });
                    numeric_upvalue_locals.insert(upvalue_slot, local_slot);
                    numeric_specs
                        .push(rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot });
                    numeric_writebacks.push(DirectCalleeNumericWriteback {
                        upvalue_slot,
                        local_slot,
                        value_bits: n.to_bits(),
                    });
                    rewrote_any = true;
                    pc = operand_end;
                    continue;
                }
                Value::Number(_) => return Err("captured numeric upvalue is not finite"),
                _ if captured_value_upvalue_helper_call_writeback_arity(
                    &source.bytecode,
                    op_pc,
                    upvalue_slot,
                )
                .is_some() =>
                {
                    let arity = captured_value_upvalue_helper_call_writeback_arity(
                        &source.bytecode,
                        op_pc,
                        upvalue_slot,
                    )
                    .unwrap_or(0);
                    return Err(captured_value_helper_call_writeback_unsupported_reason(
                        arity,
                    ));
                }
                _ => return Err("captured upvalue value kind unsupported"),
            }
        }

        if matches!(op, Op::StoreUpvalueRaw) {
            let upvalue_slot = usize::from(decode_u16(&source.bytecode, pc));
            if let Some(local_slot) = numeric_upvalue_locals.get(&upvalue_slot).copied() {
                bytecode.push(Op::StoreLocal as u8);
                bytecode.extend_from_slice(&local_slot.to_le_bytes());
                rewrote_any = true;
                pc = operand_end;
                continue;
            }
            return Err("StoreUpvalueRaw without numeric rewrite local");
        }

        if matches!(op, Op::StoreUpvalue) {
            let upvalue_slot = usize::from(decode_u16(&source.bytecode, pc));
            let immediate_dead_pop = source
                .bytecode
                .get(operand_end)
                .copied()
                .is_some_and(|byte| byte == Op::Pop as u8);
            let rewritten_has_direct0_dup = bytecode.last().copied() == Some(Op::Dup as u8)
                && bytecode.len() >= 6
                && bytecode[bytecode.len() - 3] == Op::Call as u8
                && bytecode[bytecode.len() - 2] == 0
                && bytecode[bytecode.len() - 6] == Op::LoadLocal as u8;
            if immediate_dead_pop
                && rewritten_has_direct0_dup
                && !value_writebacks
                    .iter()
                    .any(|writeback: &DirectCalleeValueWriteback| {
                        writeback.upvalue_slot == upvalue_slot
                    })
            {
                value_writebacks.push(DirectCalleeValueWriteback { upvalue_slot });
            }
        }

        if matches!(op, Op::ReturnUndef) && numeric_writebacks.len() == 1 {
            bytecode.push(Op::LoadLocal as u8);
            bytecode.extend_from_slice(&numeric_writebacks[0].local_slot.to_le_bytes());
            bytecode.push(Op::Return as u8);
            rewrote_any = true;
            pc = operand_end;
            continue;
        }

        bytecode.extend_from_slice(&source.bytecode[op_pc..operand_end]);
        if matches!(
            op,
            Op::Jump | Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfTrueKeep | Op::JumpIfFalseKeep
        ) {
            jump_sites.push((op_pc, new_pc));
        }
        pc = operand_end;
    }
    pc_map.push((source.bytecode.len(), bytecode.len()));

    if !rewrote_any {
        return Err("no captured upvalue rewrite performed");
    }
    osr_remap_rewritten_jump_targets(&mut bytecode, &pc_map, &jump_sites)
        .ok_or("jump target remap failed")?;

    let mut proto = source.as_ref().clone();
    if numeric_writebacks.len() == 1 {
        proto.params = source.params.saturating_add(1);
    }
    proto.bytecode = bytecode;
    proto.locals = locals;
    Ok(DirectCalleeCapturedRewrite {
        proto,
        callee_guards,
        callee_specs,
        host_object_guards,
        host_object_specs,
        stable_object_guards,
        stable_object_specs,
        numeric_specs,
        numeric_writebacks,
        value_writebacks,
    })
}

pub(super) fn captured_slot_value(
    closure: &crate::value::ClosureInternals,
    slot: usize,
) -> Option<Value> {
    match closure.logical_capture_binding(slot) {
        Some(CapturedBinding::Cell(cell)) => Some(cell.borrow().clone()),
        _ => closure
            .logical_capture_cell(slot)
            .map(|cell| cell.borrow().clone()),
    }
}
