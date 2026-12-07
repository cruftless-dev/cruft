use rusty_js_bytecode::op::{
    instruction_len_at, op_from_byte, Op, SCRIPT_GLOBAL_BIND_ASSIGN, SCRIPT_GLOBAL_BIND_DELETABLE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsrNormalReturnEffect {
    ScriptGlobalBindAssign {
        source_pc: u32,
        name_idx: u16,
        value_slot: u16,
        value_return_lane: u16,
    },
}

pub(super) fn compact_normal_return_effects(
    bytecode: &[u8],
    storeback_slots: &[usize],
) -> Result<Vec<OsrNormalReturnEffect>, String> {
    let mut effects = Vec::new();
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let op = op_from_byte(bytecode[pc])
            .ok_or_else(|| format!("invalid bytecode opcode at pc={pc}"))?;
        if op == Op::ScriptGlobalBind {
            let bytes = bytecode
                .get(pc + 1..pc + 6)
                .ok_or_else(|| format!("truncated ScriptGlobalBind at pc={pc}"))?;
            let name_idx = u16::from_le_bytes([bytes[0], bytes[1]]);
            let value_slot = u16::from_le_bytes([bytes[2], bytes[3]]);
            let mode = bytes[4];
            if mode & SCRIPT_GLOBAL_BIND_DELETABLE == 0
                && mode & !SCRIPT_GLOBAL_BIND_DELETABLE == SCRIPT_GLOBAL_BIND_ASSIGN
                && value_slot != u16::MAX
            {
                if let Some(value_return_lane) = storeback_slots
                    .iter()
                    .position(|slot| *slot == usize::from(value_slot))
                    .and_then(|lane| u16::try_from(lane).ok())
                {
                    effects.push(OsrNormalReturnEffect::ScriptGlobalBindAssign {
                        source_pc: u32::try_from(pc)
                            .map_err(|_| "ScriptGlobalBind pc exceeds u32".to_string())?,
                        name_idx,
                        value_slot,
                        value_return_lane,
                    });
                } else {
                    return Err(format!(
                        "ScriptGlobalBind at pc={pc}: effect value slot {value_slot} has no normal-return lane"
                    ));
                }
            }
        }
        pc += instruction_len_at(bytecode, pc)
            .ok_or_else(|| format!("invalid instruction envelope at pc={pc}"))?;
    }
    Ok(effects)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_only_effects_with_a_return_value_lane() {
        let bytecode = [
            Op::StoreLocal as u8,
            1,
            0,
            Op::ScriptGlobalBind as u8,
            7,
            0,
            1,
            0,
            SCRIPT_GLOBAL_BIND_ASSIGN,
        ];
        assert_eq!(
            compact_normal_return_effects(&bytecode, &[0, 1]),
            Ok(vec![OsrNormalReturnEffect::ScriptGlobalBindAssign {
                source_pc: 3,
                name_idx: 7,
                value_slot: 1,
                value_return_lane: 1,
            }])
        );
        assert!(compact_normal_return_effects(&bytecode, &[0])
            .expect_err("lane-less bind must refuse publication")
            .contains("has no normal-return lane"));
    }
}
