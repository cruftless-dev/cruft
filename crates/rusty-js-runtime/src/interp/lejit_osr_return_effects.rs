
use super::{bytecode_utils::instruction_pcs, Frame, Runtime, RuntimeError};
use rusty_js_bytecode::op::{
    decode_u16, Op, SCRIPT_GLOBAL_BIND_ASSIGN, SCRIPT_GLOBAL_BIND_DELETABLE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OsrPostStoreEffect {
    ScriptGlobalBindAssign {
        source_pc: u32,
        name_idx: u16,
        local_slot: u16,
    },
}

pub(super) fn collect_compact_post_store_effects(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
) -> Result<Vec<OsrPostStoreEffect>, &'static str> {
    let mut effects = Vec::new();
    for pc in instruction_pcs(bytecode, start_pc, end_pc) {
        if bytecode
            .get(pc)
            .and_then(|byte| rusty_js_bytecode::op::op_from_byte(*byte))
            != Some(Op::ScriptGlobalBind)
        {
            continue;
        }
        if pc + 6 > bytecode.len() {
            return Err("truncated-script-global-bind");
        }
        let name_idx = decode_u16(bytecode, pc + 1);
        let local_slot = decode_u16(bytecode, pc + 3);
        let mode = bytecode[pc + 5];
        if mode & SCRIPT_GLOBAL_BIND_DELETABLE != 0
            || mode & !SCRIPT_GLOBAL_BIND_DELETABLE != SCRIPT_GLOBAL_BIND_ASSIGN
            || local_slot == u16::MAX
        {
            return Err("unsupported-script-global-bind-return-effect");
        }
        effects.push(OsrPostStoreEffect::ScriptGlobalBindAssign {
            source_pc: u32::try_from(pc).map_err(|_| "script-global-bind-pc-overflow")?,
            name_idx,
            local_slot,
        });
    }
    Ok(effects)
}

pub(super) fn compact_post_store_effect_contract(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
) -> Result<Option<Vec<OsrPostStoreEffect>>, &'static str> {
    let mut published_locals = std::collections::BTreeSet::new();
    let mut effects = Vec::new();
    for pc in instruction_pcs(bytecode, start_pc, end_pc) {
        let op = bytecode
            .get(pc)
            .and_then(|byte| rusty_js_bytecode::op::op_from_byte(*byte))
            .ok_or("invalid-osr-return-effect-opcode")?;
        match op {
            Op::StoreLocal | Op::InitLocal => {
                if pc + 3 > bytecode.len() {
                    return Err("truncated-osr-return-effect-local-store");
                }
                published_locals.insert(decode_u16(bytecode, pc + 1));
            }
            Op::ScriptGlobalBind => {
                let effect = collect_compact_post_store_effects(bytecode, pc, pc + 6)?
                    .into_iter()
                    .next()
                    .ok_or("missing-compact-script-global-bind-effect")?;
                let OsrPostStoreEffect::ScriptGlobalBindAssign { local_slot, .. } = effect;
                if !published_locals.contains(&local_slot) {
                    return Ok(None);
                }
                effects.push(effect);
            }
            Op::LocalI32PredicateJump
            | Op::LoadLocal
            | Op::Dup
            | Op::Pop
            | Op::ToNumeric
            | Op::Inc
            | Op::Jump => {}
            _ => return Ok(None),
        }
    }
    Ok((!effects.is_empty()).then_some(effects))
}

pub(super) fn apply_published_normal_return_effects(
    rt: &mut Runtime,
    frame: &Frame<'_>,
    effects: &[rusty_js_jit::OsrNormalReturnEffect],
) -> Result<(), RuntimeError> {
    for effect in effects {
        match effect {
            rusty_js_jit::OsrNormalReturnEffect::ScriptGlobalBindAssign {
                name_idx,
                value_slot,
                ..
            } => {
                let name = rt.constant_name(frame, *name_idx)?;
                let value = frame.read_local(usize::from(*value_slot));
                rt.execute_script_global_bind(&name, value, false, true, 3, true)?;
            }
        }
    }
    Ok(())
}

pub(super) fn published_effects_match_storeback_abi(
    effects: &[rusty_js_jit::OsrNormalReturnEffect],
    storeback_slots: &[usize],
) -> bool {
    effects.iter().all(|effect| match effect {
        rusty_js_jit::OsrNormalReturnEffect::ScriptGlobalBindAssign {
            value_slot,
            value_return_lane,
            ..
        } => storeback_slots
            .get(usize::from(*value_return_lane))
            .is_some_and(|slot| *slot == usize::from(*value_slot)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_only_compact_non_deletable_assign_in_source_order() {
        let bytecode = [
            Op::ScriptGlobalBind as u8,
            7,
            0,
            3,
            0,
            SCRIPT_GLOBAL_BIND_ASSIGN,
            Op::ScriptGlobalBind as u8,
            9,
            0,
            4,
            0,
            SCRIPT_GLOBAL_BIND_ASSIGN,
        ];

        assert_eq!(
            collect_compact_post_store_effects(&bytecode, 0, bytecode.len()),
            Ok(vec![
                OsrPostStoreEffect::ScriptGlobalBindAssign {
                    source_pc: 0,
                    name_idx: 7,
                    local_slot: 3,
                },
                OsrPostStoreEffect::ScriptGlobalBindAssign {
                    source_pc: 6,
                    name_idx: 9,
                    local_slot: 4,
                },
            ])
        );
    }

    #[test]
    fn rejects_deletable_or_declaration_forms() {
        let deletable = [
            Op::ScriptGlobalBind as u8,
            7,
            0,
            3,
            0,
            SCRIPT_GLOBAL_BIND_ASSIGN | SCRIPT_GLOBAL_BIND_DELETABLE,
        ];
        assert_eq!(
            collect_compact_post_store_effects(&deletable, 0, deletable.len()),
            Err("unsupported-script-global-bind-return-effect")
        );
    }

    #[test]
    fn contract_requires_preceding_local_publication_and_closed_alphabet() {
        let safe = [
            Op::StoreLocal as u8,
            3,
            0,
            Op::ScriptGlobalBind as u8,
            7,
            0,
            3,
            0,
            SCRIPT_GLOBAL_BIND_ASSIGN,
        ];
        assert!(matches!(
            compact_post_store_effect_contract(&safe, 0, safe.len()),
            Ok(Some(_))
        ));

        let unsafe_call = [
            Op::StoreLocal as u8,
            3,
            0,
            Op::Call as u8,
            0,
            Op::ScriptGlobalBind as u8,
            7,
            0,
            3,
            0,
            SCRIPT_GLOBAL_BIND_ASSIGN,
        ];
        assert_eq!(
            compact_post_store_effect_contract(&unsafe_call, 0, unsafe_call.len()),
            Ok(None)
        );
    }

    #[test]
    fn published_effect_requires_the_selected_storeback_lane() {
        let effect = rusty_js_jit::OsrNormalReturnEffect::ScriptGlobalBindAssign {
            source_pc: 30,
            name_idx: 7,
            value_slot: 1,
            value_return_lane: 1,
        };
        assert!(published_effects_match_storeback_abi(&[effect], &[0, 1]));
        assert!(!published_effects_match_storeback_abi(&[effect], &[0]));
    }
}
