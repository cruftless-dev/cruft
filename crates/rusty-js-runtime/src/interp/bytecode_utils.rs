#[path = "instruction_pc_facts.rs"]
mod instruction_pc_facts;

use rusty_js_bytecode::op::{
    decode_i32, decode_u16, decode_u32, instruction_len_at, op_from_byte, Op,
};

static BYTECODE_REWRITE_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub(super) fn note_bytecode_rewrite() {
    use std::sync::atomic::Ordering;
    let _ = BYTECODE_REWRITE_GENERATION.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
        Some(value.saturating_add(1))
    });
}

pub(super) fn frame_bytecode_hash(frame: &super::frame::Frame<'_>) -> u64 {
    use std::sync::atomic::Ordering;
    let generation = BYTECODE_REWRITE_GENERATION.load(Ordering::SeqCst);
    let identity = (
        frame.bytecode.as_ptr() as usize,
        frame.bytecode.len(),
        generation,
    );
    if generation != u64::MAX {
        if let Some((ptr, len, version, hash)) = frame.bytecode_hash_cache.get() {
            if (ptr, len, version) == identity {
                return hash;
            }
        }
    }
    let hash = runtime_ic_bytecode_hash(frame.bytecode);
    frame
        .bytecode_hash_cache
        .set(Some((identity.0, identity.1, generation, hash)));
    hash
}

pub(super) fn runtime_ic_bytecode_hash(bytecode: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytecode {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub(super) fn op_at_pc(bytecode: &[u8], pc: usize) -> Option<Op> {
    bytecode.get(pc).and_then(|byte| op_from_byte(*byte))
}

pub(super) fn is_method_call_dispatch_op(op: Op) -> bool {
    matches!(op, Op::CallMethod | Op::CallMethodIcCached)
}

pub(super) fn next_pc_after(bytecode: &[u8], pc: usize) -> Option<usize> {
    let len = instruction_len_at(bytecode, pc)?;
    (pc + len <= bytecode.len()).then_some(pc + len)
}

pub(super) fn compute_loop_region(bytecode: &[u8], site_pc: usize) -> Option<(usize, usize)> {
    if site_pc + 5 > bytecode.len() {
        return None;
    }
    let disp = i32::from_le_bytes([
        bytecode[site_pc + 1],
        bytecode[site_pc + 2],
        bytecode[site_pc + 3],
        bytecode[site_pc + 4],
    ]);
    if disp >= 0 {
        return None;
    }
    let end_pc = site_pc + 5;
    let entry_pc_signed = (end_pc as i32).checked_add(disp)?;
    if entry_pc_signed < 0 {
        return None;
    }
    let entry_pc = entry_pc_signed as usize;
    if entry_pc >= end_pc {
        return None;
    }
    Some((entry_pc, end_pc))
}

pub(super) fn local_operand_at(bytecode: &[u8], pc: usize, expected: Op) -> Option<usize> {
    let op = op_at_pc(bytecode, pc)?;
    if op != expected || pc + 3 > bytecode.len() {
        return None;
    }
    Some(usize::from(decode_u16(bytecode, pc + 1)))
}

pub(super) fn op_is(bytecode: &[u8], pc: usize, expected: Op) -> bool {
    op_at_pc(bytecode, pc) == Some(expected)
}

pub(super) fn load_local_is(bytecode: &[u8], pc: usize, slot: usize) -> bool {
    local_operand_at(bytecode, pc, Op::LoadLocal) == Some(slot)
}

pub(super) fn bytecode_loads_local(bytecode: &[u8], local_slot: u16) -> bool {
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let Some(op) = consume_op(bytecode, &mut pc) else {
            return false;
        };
        let operand_pc = pc;
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            return false;
        };
        if operand_end > bytecode.len() {
            return false;
        }
        if matches!(op, Op::LoadLocal) && decode_u16(bytecode, operand_pc) == local_slot {
            return true;
        }
        pc = operand_end;
    }
    false
}

pub(super) fn direct_local_call_arities(bytecode: &[u8], local_slot: u16) -> Vec<usize> {
    let mut arities = Vec::new();
    let mut start_pc = 0usize;
    while start_pc < bytecode.len() {
        if local_operand_at(bytecode, start_pc, Op::LoadLocal) != Some(usize::from(local_slot)) {
            let Some(next_pc) = next_pc_after(bytecode, start_pc) else {
                break;
            };
            start_pc = next_pc;
            continue;
        }
        let mut depth_above_callee = 0usize;
        let mut pc = match next_pc_after(bytecode, start_pc) {
            Some(pc) => pc,
            None => break,
        };
        loop {
            let Some(op) = op_at_pc(bytecode, pc) else {
                break;
            };
            match op {
                Op::LoadLocal
                | Op::LoadArg
                | Op::LoadUpvalue
                | Op::LoadGlobal
                | Op::PushI32
                | Op::PushTrue
                | Op::PushFalse
                | Op::PushNull
                | Op::PushUndef
                | Op::PushConst => depth_above_callee = depth_above_callee.saturating_add(1),
                Op::ToNumeric | Op::Not | Op::Neg | Op::Pos => {}
                Op::Add
                | Op::Sub
                | Op::Mul
                | Op::Div
                | Op::Mod
                | Op::BitAnd
                | Op::BitOr
                | Op::BitXor
                | Op::Shl
                | Op::Shr
                | Op::UShr
                | Op::Eq
                | Op::StrictEq
                | Op::Lt
                | Op::Gt => {
                    if depth_above_callee < 2 {
                        break;
                    }
                    depth_above_callee -= 1;
                }
                Op::Call => {
                    let Some(argc) = bytecode.get(pc + 1).copied().map(usize::from) else {
                        break;
                    };
                    if depth_above_callee == argc {
                        arities.push(argc);
                    }
                    break;
                }
                _ => break,
            }
            let Some(next_pc) = next_pc_after(bytecode, pc) else {
                break;
            };
            pc = next_pc;
        }
        let Some(next_pc) = next_pc_after(bytecode, start_pc) else {
            break;
        };
        start_pc = next_pc;
    }
    arities.sort_unstable();
    arities.dedup();
    arities
}

pub(super) fn bytecode_writes_local(bytecode: &[u8], local_slot: u16) -> bool {
    let mut pc = 0usize;
    while pc < bytecode.len() {
        let Some(op) = consume_op(bytecode, &mut pc) else {
            return true;
        };
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            return true;
        };
        if operand_end > bytecode.len() {
            return true;
        }
        if matches!(op, Op::StoreLocal | Op::InitLocal | Op::ResetLocalCell)
            && decode_u16(bytecode, pc) == local_slot
        {
            return true;
        }
        pc = operand_end;
    }
    false
}

pub(super) fn store_local_is(bytecode: &[u8], pc: usize, slot: usize) -> bool {
    local_operand_at(bytecode, pc, Op::StoreLocal) == Some(slot)
}

pub(super) fn reset_local_cell_is(bytecode: &[u8], pc: usize, slot: usize) -> bool {
    local_operand_at(bytecode, pc, Op::ResetLocalCell) == Some(slot)
}

pub(super) fn push_i32_is(bytecode: &[u8], pc: usize, value: i32) -> bool {
    op_at_pc(bytecode, pc) == Some(Op::PushI32)
        && pc + 5 <= bytecode.len()
        && decode_i32(bytecode, pc + 1) == value
}

pub(super) fn read_u16_checked(bc: &[u8], pc: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*bc.get(pc)?, *bc.get(pc + 1)?]))
}

pub(super) fn post_loop_direct_load_local_slots(
    bytecode: &[u8],
    start_pc: usize,
    local_count: usize,
) -> Vec<usize> {
    let mut slots = Vec::new();
    let mut pc = start_pc.min(bytecode.len());

    if op_at_pc(bytecode, pc) == Some(Op::Return) {
        let mut prior = None;
        let mut cursor = 0;
        while cursor < pc {
            let Some(next) = next_pc_after(bytecode, cursor) else {
                break;
            };
            if next > pc {
                break;
            }
            prior = Some(cursor);
            cursor = next;
        }
        if let Some(load_pc) =
            prior.filter(|load_pc| op_at_pc(bytecode, *load_pc) == Some(Op::LoadLocal))
        {
            let slot = usize::from(decode_u16(bytecode, load_pc + 1));
            if slot < local_count {
                slots.push(slot);
            }
        }
    }
    while pc < bytecode.len() {
        let Some(op) = op_from_byte(bytecode[pc]) else {
            break;
        };
        let operand_size = op.operand_size();
        if pc + 1 + operand_size > bytecode.len() {
            break;
        }
        if matches!(op, Op::LoadLocal) {
            let slot = usize::from(decode_u16(bytecode, pc + 1));
            if slot < local_count && !slots.contains(&slot) {
                slots.push(slot);
            }
        }
        pc += 1 + operand_size;
    }
    slots
}

pub(super) fn post_loop_first_use_load_local_slots(
    bytecode: &[u8],
    start_pc: usize,
    local_count: usize,
) -> Vec<usize> {
    direct_live_in_load_slots_until(bytecode, start_pc, bytecode.len(), local_count)
}

pub(super) fn direct_live_in_load_slots_until(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    local_count: usize,
) -> Vec<usize> {
    let mut live_ins = Vec::new();
    let mut defined = Vec::new();
    let mut pc = start_pc.min(bytecode.len());
    while pc < end_pc.min(bytecode.len()) {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        let Some(next_pc) = next_pc_after(bytecode, pc) else {
            break;
        };
        match op {
            Op::LoadLocal => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                if slot < local_count && !defined.contains(&slot) && !live_ins.contains(&slot) {
                    live_ins.push(slot);
                }
            }
            Op::StoreLocal
            | Op::StoreLocalHoistedFunc
            | Op::InitLocal
            | Op::DefineLocal
            | Op::ResetLocalCell => {
                let slot = usize::from(decode_u16(bytecode, pc + 1));
                if slot < local_count && !defined.contains(&slot) {
                    defined.push(slot);
                }
            }
            _ => {}
        }
        pc = next_pc;
    }
    live_ins
}

pub(super) fn direct_write_local_slots_until(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    local_count: usize,
) -> Vec<usize> {
    let mut slots = Vec::new();
    let mut pc = start_pc.min(bytecode.len());
    while pc < end_pc.min(bytecode.len()) {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        let Some(next_pc) = next_pc_after(bytecode, pc) else {
            break;
        };
        let written_slot = if matches!(
            op,
            Op::StoreLocal
                | Op::StoreLocalHoistedFunc
                | Op::InitLocal
                | Op::DefineLocal
                | Op::ResetLocalCell
        ) {
            Some(usize::from(decode_u16(bytecode, pc + 1)))
        } else if op == Op::LocalChecksumChainStore {

            Some(usize::from(decode_u16(bytecode, pc + 13)))
        } else {
            None
        };
        if let Some(slot) = written_slot {
            if slot < local_count && !slots.contains(&slot) {
                slots.push(slot);
            }
        }
        pc = next_pc;
    }
    slots
}

pub(super) fn direct_condition_prefix_live_in_load_slots(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    local_count: usize,
) -> Vec<usize> {
    let mut pc = start_pc.min(bytecode.len());
    while pc < end_pc.min(bytecode.len()) {
        let Some(op) = op_at_pc(bytecode, pc) else {
            break;
        };
        let Some(next_pc) = next_pc_after(bytecode, pc) else {
            break;
        };
        if matches!(
            op,
            Op::JumpIfFalse | Op::JumpIfTrue | Op::JumpIfFalseKeep | Op::JumpIfTrueKeep
        ) {
            return direct_live_in_load_slots_until(bytecode, start_pc, next_pc, local_count);
        }
        if op == Op::LocalRelationalJump {
            if pc + 5 > bytecode.len() {
                return Vec::new();
            }
            let mut slots = direct_live_in_load_slots_until(bytecode, start_pc, pc, local_count);
            for slot in [
                usize::from(decode_u16(bytecode, pc + 1)),
                usize::from(decode_u16(bytecode, pc + 3)),
            ] {
                if slot < local_count && !slots.contains(&slot) {
                    slots.push(slot);
                }
            }
            return slots;
        }
        pc = next_pc;
    }
    Vec::new()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DirectConditionPrefixLiveinContract {
    pub(super) guard_pc: usize,
    pub(super) cursor_slot: usize,
    pub(super) bound_slot: usize,
    pub(super) comparison: Op,
    pub(super) false_target_pc: usize,
    pub(super) cursor_write_pcs: Vec<usize>,
}

pub(super) fn direct_condition_prefix_livein_contract(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
    local_count: usize,
) -> Option<DirectConditionPrefixLiveinContract> {
    let region_end = end_pc.min(bytecode.len());
    let mut guard_pc = entry_pc.min(region_end);
    while guard_pc < region_end && op_at_pc(bytecode, guard_pc) != Some(Op::LocalRelationalJump) {
        guard_pc = next_pc_after(bytecode, guard_pc)?;
    }

    if guard_pc + 12 > region_end {
        return None;
    }
    let cursor_slot = usize::from(decode_u16(bytecode, guard_pc + 1));
    let bound_slot = usize::from(decode_u16(bytecode, guard_pc + 3));
    let comparison = op_from_byte(*bytecode.get(guard_pc + 5)?)?;
    let jump = op_from_byte(*bytecode.get(guard_pc + 6)?)?;
    if cursor_slot >= local_count
        || bound_slot >= local_count
        || cursor_slot == bound_slot
        || !matches!(comparison, Op::Lt | Op::Gt | Op::Le | Op::Ge)
        || jump != Op::JumpIfFalse
    {
        return None;
    }
    let guard_end_pc = guard_pc + 12;
    let false_target_pc =
        guard_end_pc.checked_add_signed(decode_i32(bytecode, guard_pc + 7) as isize)?;
    if std::env::var_os("CRUFT_OSR_TRACE").is_some() {
        eprintln!(
            "[osr-condition-prefix-contract-probe] entry={entry_pc} end={end_pc} guard={guard_pc} guard_end={guard_end_pc} cursor={cursor_slot} bound={bound_slot} comparison={comparison:?} jump={jump:?} false_target={false_target_pc}"
        );
    }
    if false_target_pc != end_pc {
        return None;
    }

    let mut cursor_write_pcs = Vec::new();
    let mut pc = guard_end_pc;
    while pc < end_pc {
        let op = op_at_pc(bytecode, pc)?;
        let next_pc = next_pc_after(bytecode, pc)?;
        let writes_cursor = match op {
            Op::StoreLocal
            | Op::StoreLocalHoistedFunc
            | Op::InitLocal
            | Op::DefineLocal
            | Op::ResetLocalCell
            | Op::IncLocalNoResultJump
            | Op::DecLocalNoResultJump => usize::from(decode_u16(bytecode, pc + 1)) == cursor_slot,
            Op::LocalI32AddStorePop | Op::LocalI32AddStorePopJump => {
                usize::from(decode_u16(bytecode, pc + 7)) == cursor_slot
            }
            _ => false,
        };
        if writes_cursor {
            cursor_write_pcs.push(pc);
        }
        pc = next_pc;
    }
    if std::env::var_os("CRUFT_OSR_TRACE").is_some() {
        eprintln!(
            "[osr-condition-prefix-contract-probe] entry={entry_pc} end={end_pc} guard={guard_pc} cursor_write_pcs={cursor_write_pcs:?}"
        );
    }
    (!cursor_write_pcs.is_empty()).then_some(DirectConditionPrefixLiveinContract {
        guard_pc,
        cursor_slot,
        bound_slot,
        comparison,
        false_target_pc,
        cursor_write_pcs,
    })
}

pub(super) fn region_has_method_call_named(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    name: &str,
) -> bool {
    region_has_method_call_named_with_constants(&proto.constants, bytecode, start_pc, end_pc, name)
}

pub(super) fn region_has_method_call_named_with_constants(
    constants: &rusty_js_bytecode::ConstantsPool,
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
    name: &str,
) -> bool {
    let pcs = instruction_pcs(bytecode, start_pc, end_pc);
    for (idx, pc) in pcs.iter().copied().enumerate() {
        let Some(op) = op_at_pc(bytecode, pc) else {
            continue;
        };
        if !matches!(
            op,
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod
        ) {
            continue;
        }
        if pc + 3 > bytecode.len() {
            continue;
        }
        let const_idx = decode_u16(bytecode, pc + 1);
        if const_string(constants, const_idx) != Some(name) {
            continue;
        }
        if pcs.iter().skip(idx + 1).take(4).any(|next_pc| {
            matches!(
                op_at_pc(bytecode, *next_pc),
                Some(Op::CallMethod | Op::CallMethodIcCached)
            )
        }) {
            return true;
        }
    }
    false
}

pub(super) fn entry_outer_op_sequence(bc: &[u8], limit: usize) -> String {
    let mut pc = entry_outer_body_start_after_tdz(bc);
    let mut parts = Vec::new();
    for _ in 0..limit {
        let Some(op) = op_from_byte(*bc.get(pc).unwrap_or(&0)) else {
            break;
        };
        parts.push(format!("{op:?}"));
        let Some(len) = instruction_len_at(bc, pc) else {
            break;
        };
        if len == 0 {
            break;
        }
        pc += len;
    }
    parts.join(">")
}

pub(super) fn entry_outer_body_start_after_tdz(bc: &[u8]) -> usize {
    let mut pc = 0usize;
    loop {
        let prologue_pc = pc;
        if !matches!(consume_op(bc, &mut pc), Some(Op::PushTDZ)) {
            pc = prologue_pc;
            break;
        }
        let Some(store_op) = consume_op(bc, &mut pc) else {
            pc = prologue_pc;
            break;
        };
        if !matches!(store_op, Op::InitLocal | Op::StoreLocal) {
            pc = prologue_pc;
            break;
        }
        pc += 2;
    }
    pc
}

pub(super) fn entry_outer_body_shape(bc: &[u8]) -> &'static str {
    let mut pc = entry_outer_body_start_after_tdz(bc);
    match consume_op(bc, &mut pc) {
        Some(Op::LoadLocal) => "load-local",
        Some(Op::LoadUpvalue) => "load-upvalue",
        Some(
            Op::Call | Op::CallMethod | Op::CallMethodIcCached | Op::TailCall | Op::TailCallMethod,
        ) => "call",
        Some(Op::Return | Op::ReturnUndef) => "return",
        Some(_) => "other",
        None => "none",
    }
}

pub(super) fn entry_load_upvalue_next_op(bc: &[u8]) -> Option<Op> {
    let pc = entry_outer_body_start_after_tdz(bc);
    if !matches!(
        op_from_byte(*bc.get(pc).unwrap_or(&0)),
        Some(Op::LoadUpvalue)
    ) {
        return None;
    }
    let len = instruction_len_at(bc, pc)?;
    op_from_byte(*bc.get(pc + len)?)
}

pub(super) fn entry_load_upvalue_next_shape(bc: &[u8]) -> &'static str {
    match entry_load_upvalue_next_op(bc) {
        Some(Op::LoadArg | Op::LoadLocal) => "load-arg-local",
        Some(Op::Add) => "add",
        Some(
            Op::Call | Op::CallMethod | Op::CallMethodIcCached | Op::TailCall | Op::TailCallMethod,
        ) => "call",
        Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod | Op::GetIndex) => "prop",
        Some(Op::StoreUpvalue | Op::StoreUpvalueRaw) => "store-upvalue",
        Some(Op::Return | Op::ReturnUndef) => "return",
        Some(_) => "other",
        None => "none",
    }
}

pub(super) fn entry_load_upvalue_other_shape(bc: &[u8]) -> &'static str {
    let next_shape = entry_load_upvalue_next_shape(bc);
    if next_shape != "other" {
        return "non-other";
    }
    match entry_load_upvalue_next_op(bc) {
        Some(Op::Dup | Op::Pop | Op::Swap | Op::PushThis | Op::PushThisRaw) => "stack",
        Some(
            Op::PushNull
            | Op::PushUndef
            | Op::PushTrue
            | Op::PushFalse
            | Op::PushTDZ
            | Op::PushI32
            | Op::PushConst,
        ) => "const",
        Some(
            Op::NewObject
            | Op::NewObjectWithCapacity
            | Op::NewArray
            | Op::InitProp
            | Op::InitPropStaticSlot
            | Op::SetProp
            | Op::SetPropStrict
            | Op::DeleteProp
            | Op::SetPrototype
            | Op::SetClassPrototype
            | Op::SetClassConstructorParent,
        ) => "object",
        Some(Op::MakeClosure | Op::MakeArrow | Op::CaptureLocal | Op::CaptureUpvalue) => "closure",
        Some(
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep
            | Op::JumpIfNullish
            | Op::Throw
            | Op::TryEnter
            | Op::TryExit
            | Op::Await
            | Op::ModuleAwait
            | Op::Yield
            | Op::YieldDelegate
            | Op::AsyncYieldDelegate,
        ) => "control",
        Some(
            Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Mod
            | Op::Pow
            | Op::Neg
            | Op::Pos
            | Op::Inc
            | Op::Dec
            | Op::Lt
            | Op::Gt
            | Op::Le
            | Op::Ge
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::In
            | Op::Instanceof
            | Op::BitAnd
            | Op::BitOr
            | Op::BitXor
            | Op::BitNot
            | Op::Shl
            | Op::Shr
            | Op::UShr
            | Op::Not
            | Op::Typeof
            | Op::Void
            | Op::ToString
            | Op::ToPropertyKey
            | Op::ToNumeric
            | Op::ToNumberIndexCall,
        ) => "arith",
        Some(
            Op::LoadGlobal
            | Op::LoadGlobalOrUndef
            | Op::StoreGlobal
            | Op::LoadWithName
            | Op::StoreWithName
            | Op::ResolveWithName
            | Op::LoadWithNameRef
            | Op::StoreWithNameRef,
        ) => "global",
        Some(Op::SetIndex | Op::SetIndexStrict | Op::DeleteIndex | Op::InitIndex) => "index",
        Some(_) => "unknown",
        None => "none",
    }
}

pub(super) fn op_trace_detail(bytecode: &[u8], pc: usize) -> Option<String> {
    let op = op_at_pc(bytecode, pc)?;
    let detail = match op {
        Op::LoadLocal
        | Op::LoadArg
        | Op::LoadUpvalue
        | Op::InitLocal
        | Op::StoreLocal
        | Op::ResetLocalCell => {
            if pc + 3 <= bytecode.len() {
                format!("{pc}:{op:?}:{}", decode_u16(bytecode, pc + 1))
            } else {
                format!("{pc}:{op:?}:truncated")
            }
        }
        Op::PushI32 => {
            if pc + 5 <= bytecode.len() {
                format!("{pc}:{op:?}:{}", decode_i32(bytecode, pc + 1))
            } else {
                format!("{pc}:{op:?}:truncated")
            }
        }
        Op::Call
        | Op::CallMethod
        | Op::CallMethodIcCached
        | Op::TailCall
        | Op::TailCallMethod
        | Op::New => format!(
            "{pc}:{op:?}:argc{}",
            bytecode.get(pc + 1).copied().unwrap_or(0)
        ),
        _ => format!("{pc}:{op:?}"),
    };
    Some(detail)
}

pub(super) fn op_window_trace(bytecode: &[u8], center_pc: usize, radius: usize) -> Vec<String> {
    instruction_pcs(bytecode, 0, bytecode.len())
        .into_iter()
        .filter(|pc| pc.abs_diff(center_pc) <= radius)
        .filter_map(|pc| op_trace_detail(bytecode, pc))
        .collect()
}

pub(super) fn first_make_arrow_in_region(
    bytecode: &[u8],
    entry_pc: usize,
    end_pc: usize,
) -> Option<(usize, u16, usize)> {
    instruction_pcs(bytecode, entry_pc, end_pc)
        .into_iter()
        .find_map(|pc| {
            if op_at_pc(bytecode, pc) != Some(Op::MakeArrow) {
                return None;
            }
            let next_pc = next_pc_after(bytecode, pc)?;
            let constant = bytecode
                .get(pc + 1..pc + 3)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))?;
            Some((pc, constant, next_pc))
        })
}

pub(super) fn lejit_compile_error_op_window(bytecode: &[u8], compile_status: &str) -> String {
    let marker = " at pc=";
    let Some(pc) = compile_status
        .split(marker)
        .nth(1)
        .and_then(|tail| tail.split(':').next())
        .and_then(|pc| pc.parse::<usize>().ok())
    else {
        return "compile_error_window=pc-missing".to_string();
    };
    let window = op_window_trace(bytecode, pc, 96).join(";");
    format!("compile_error_window=[{window}]")
}

pub(super) fn scanner_terminal_side_effect_post_call_continuation(
    bytecode: &[u8],
    remapped_call_pc: usize,
) -> Option<(usize, usize)> {
    if matches!(op_at_pc(bytecode, remapped_call_pc), Some(Op::Call)) {
        let continuation_pc = next_pc_after(bytecode, remapped_call_pc)?;
        return Some((remapped_call_pc, continuation_pc));
    }
    if matches!(op_at_pc(bytecode, remapped_call_pc), Some(Op::Pop)) {
        let continuation_pc = next_pc_after(bytecode, remapped_call_pc)?;
        return Some((remapped_call_pc, continuation_pc));
    }
    let next_pc = next_pc_after(bytecode, remapped_call_pc)?;
    if matches!(op_at_pc(bytecode, next_pc), Some(Op::Call)) {
        let continuation_pc = next_pc_after(bytecode, next_pc)?;
        return Some((next_pc, continuation_pc));
    }
    None
}

pub(super) fn previous_instruction_pc(bytecode: &[u8], pc: usize) -> Option<usize> {
    instruction_pcs(bytecode, 0, bytecode.len())
        .into_iter()
        .take_while(|candidate| *candidate < pc)
        .last()
}

pub(super) fn osr_outer_slice_length_guard_op(op: Option<Op>) -> bool {
    matches!(
        op,
        Some(
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod | Op::GetArrayLengthDirect
        )
    )
}

pub(super) fn site182_suffix_stack_effect(op: Op) -> Option<(usize, usize)> {
    match op {
        Op::LoadLocal | Op::LoadArg | Op::LoadUpvalue => Some((0, 1)),
        Op::StoreLocal | Op::InitLocal | Op::DefineLocal => Some((1, 0)),
        Op::ResetLocalCell => Some((0, 0)),
        Op::ToNumeric | Op::Inc => Some((1, 1)),
        Op::Dup => Some((1, 2)),
        Op::Pop => Some((1, 0)),
        Op::Jump | Op::ReturnUndef => Some((0, 0)),
        _ => None,
    }
}

pub(super) fn site182_suffix_entry_stack_requirement(
    bytecode: &[u8],
    start_pc: usize,
    end_pc: usize,
) -> Option<usize> {
    let mut depth: isize = 0;
    let mut min_depth: isize = 0;
    let mut pc = start_pc.min(bytecode.len());
    while pc < end_pc.min(bytecode.len()) {
        let op = op_at_pc(bytecode, pc)?;
        let (pops, pushes) = site182_suffix_stack_effect(op)?;
        depth -= pops as isize;
        min_depth = min_depth.min(depth);
        depth += pushes as isize;
        pc = next_pc_after(bytecode, pc)?;
    }
    Some((-min_depth) as usize)
}

pub(super) fn site182_empty_stack_entry_before_resume(
    bytecode: &[u8],
    resume_pc: usize,
    end_pc: usize,
) -> Option<usize> {
    if site182_suffix_entry_stack_requirement(bytecode, resume_pc, end_pc)? == 0 {
        return Some(resume_pc);
    }
    let prev_pc = previous_instruction_pc(bytecode, resume_pc)?;
    match op_at_pc(bytecode, prev_pc)? {
        Op::LoadLocal | Op::LoadArg | Op::LoadUpvalue => {
            (site182_suffix_entry_stack_requirement(bytecode, prev_pc, end_pc)? == 0)
                .then_some(prev_pc)
        }
        _ => None,
    }
}

pub(super) fn terminal_resume_stack_requirement_until_call(
    bytecode: &[u8],
    start_pc: usize,
) -> Option<usize> {
    let mut depth: isize = 0;
    let mut min_depth: isize = 0;
    let mut pc = start_pc.min(bytecode.len());
    while pc < bytecode.len() {
        let op = op_at_pc(bytecode, pc)?;
        let (pops, pushes) = match op {
            Op::LoadLocal | Op::LoadArg | Op::LoadUpvalue | Op::PushI32 => (0, 1),
            Op::StoreLocal | Op::InitLocal | Op::DefineLocal => (1, 0),
            Op::ResetLocalCell => (0, 0),
            Op::ToNumeric | Op::Inc | Op::Not => (1, 1),
            Op::Add => (2, 1),
            Op::Dup => (1, 2),
            Op::Pop => (1, 0),
            Op::Jump | Op::ReturnUndef => (0, 0),
            Op::Call | Op::CallMethod | Op::CallMethodIcCached => {
                let argc = usize::from(*bytecode.get(pc + 1)?);
                let pops = argc.saturating_add(1);
                depth -= pops as isize;
                min_depth = min_depth.min(depth);
                depth += 1;
                break;
            }
            _ => return None,
        };
        depth -= pops as isize;
        min_depth = min_depth.min(depth);
        depth += pushes as isize;
        pc = next_pc_after(bytecode, pc)?;
    }
    Some((-min_depth) as usize)
}

pub(super) fn proto_const_string(
    proto: &rusty_js_bytecode::FunctionProto,
    idx: u16,
) -> Option<&str> {
    const_string(&proto.constants, idx)
}

pub(super) fn const_string(constants: &rusty_js_bytecode::ConstantsPool, idx: u16) -> Option<&str> {
    match constants.get(idx) {
        Some(rusty_js_bytecode::Constant::String(s)) => Some(s.as_str()),
        _ => None,
    }
}

pub(super) fn consume_load_arg_or_local_zero(bytecode: &[u8], pc: &mut usize) -> bool {
    consume_load_arg_or_local(bytecode, pc, 0)
}

pub(super) fn consume_load_arg_or_local(bytecode: &[u8], pc: &mut usize, slot: u16) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::LoadArg | Op::LoadLocal) if decode_u16(bytecode, *pc) == slot => {
            *pc += 2;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_load_arg_or_local_any(bytecode: &[u8], pc: &mut usize) -> Option<u16> {
    match consume_op(bytecode, pc) {
        Some(Op::LoadArg | Op::LoadLocal) => {
            let slot = decode_u16(bytecode, *pc);
            *pc += 2;
            Some(slot)
        }
        _ => None,
    }
}

pub(super) fn consume_store_local_any(bytecode: &[u8], pc: &mut usize) -> Option<u16> {
    match consume_op(bytecode, pc) {
        Some(Op::StoreLocal) => {
            let slot = decode_u16(bytecode, *pc);
            *pc += 2;
            Some(slot)
        }
        _ => None,
    }
}

pub(super) fn consume_new_object_with_capacity(
    bytecode: &[u8],
    pc: &mut usize,
    expected: u16,
) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::NewObjectWithCapacity) if decode_u16(bytecode, *pc) == expected => {
            *pc += 2;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_new_array_len(bytecode: &[u8], pc: &mut usize, expected: u16) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::NewArray) if decode_u16(bytecode, *pc) == expected => {
            *pc += 2;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_init_index_u32(bytecode: &[u8], pc: &mut usize, expected: u32) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::InitIndex) if decode_u32(bytecode, *pc) == expected => {
            *pc += 4;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_push_i32(bytecode: &[u8], pc: &mut usize, expected: i32) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::PushI32) if decode_i32(bytecode, *pc) == expected => {
            *pc += 4;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_push_i32_any(bytecode: &[u8], pc: &mut usize) -> Option<i32> {
    match consume_op(bytecode, pc) {
        Some(Op::PushI32) => {
            let value = decode_i32(bytecode, *pc);
            *pc += 4;
            Some(value)
        }
        _ => None,
    }
}

pub(super) fn consume_get_prop_name(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bytecode: &[u8],
    pc: &mut usize,
    expected: &str,
) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod) => {
            let idx = decode_u16(bytecode, *pc);
            *pc += 2;
            matches!(
                proto.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(name)) if name == expected
            )
        }
        _ => false,
    }
}

pub(super) fn consume_init_prop_name(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bytecode: &[u8],
    pc: &mut usize,
    expected: &str,
) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::InitProp) => {
            let idx = decode_u16(bytecode, *pc);
            *pc += 2;
            matches!(
                proto.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(name)) if name == expected
            )
        }
        Some(Op::InitPropStaticSlot) => {
            let idx = decode_u16(bytecode, *pc);
            *pc += 4;
            matches!(
                proto.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(name)) if name == expected
            )
        }
        _ => false,
    }
}

pub(super) fn consume_load_global_name(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bytecode: &[u8],
    pc: &mut usize,
    expected: &str,
) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::LoadGlobal) => {
            let idx = decode_u16(bytecode, *pc);
            *pc += 2;
            matches!(
                proto.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(name)) if name == expected
            )
        }
        _ => false,
    }
}

pub(super) fn consume_push_const_string(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bytecode: &[u8],
    pc: &mut usize,
    expected: &str,
) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::PushConst) => {
            let idx = decode_u16(bytecode, *pc);
            *pc += 2;
            matches!(
                proto.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::String(value)) if value == expected
            )
        }
        _ => false,
    }
}

pub(super) fn consume_push_const_string_value(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bytecode: &[u8],
    pc: &mut usize,
) -> Option<String> {
    match consume_op(bytecode, pc) {
        Some(Op::PushConst) => {
            let idx = decode_u16(bytecode, *pc);
            *pc += 2;
            match proto.constants.get(idx) {
                Some(rusty_js_bytecode::constants::Constant::String(value)) => {
                    Some(value.to_string())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

pub(super) fn consume_call_method(bytecode: &[u8], pc: &mut usize, expected_argc: u8) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::CallMethod) if bytecode.get(*pc).copied() == Some(expected_argc) => {
            *pc += 1;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_call_method_argc(bytecode: &[u8], pc: &mut usize, argc: u8) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::CallMethod) if bytecode.get(*pc).copied() == Some(argc) => {
            *pc += 1;
            true
        }
        Some(Op::CallMethodIcCached) => {
            *pc += 1;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_call_argc(bytecode: &[u8], pc: &mut usize, argc: u8) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::Call) if bytecode.get(*pc).copied() == Some(argc) => {
            *pc += 1;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_new_argc(bytecode: &[u8], pc: &mut usize, argc: u8) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::New) if bytecode.get(*pc).copied() == Some(argc) => {
            *pc += 1;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_push_number_const(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
    bytecode: &[u8],
    pc: &mut usize,
    expected: f64,
) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::PushI32) => {
            let value = decode_i32(bytecode, *pc) as f64;
            *pc += 4;
            value == expected
        }
        Some(Op::PushConst) => {
            let idx = decode_u16(bytecode, *pc);
            *pc += 2;
            matches!(
                proto.constants.get(idx),
                Some(rusty_js_bytecode::constants::Constant::Number(n)) if *n == expected
            )
        }
        _ => false,
    }
}

pub(super) fn consume_optional_i32_zero_bitor(bytecode: &[u8], pc: &mut usize) -> Option<bool> {
    if !matches!(op_from_byte(*bytecode.get(*pc)?), Some(Op::PushI32)) {
        return Some(false);
    }
    let mut cursor = *pc;
    if !consume_push_i32(bytecode, &mut cursor, 0) {
        return None;
    }
    if !matches!(consume_op(bytecode, &mut cursor), Some(Op::BitOr)) {
        return None;
    }
    *pc = cursor;
    Some(true)
}

pub(super) fn consume_positive_push_i32(bytecode: &[u8], pc: &mut usize) -> Option<i32> {
    match consume_op(bytecode, pc) {
        Some(Op::PushI32) => {
            let value = decode_i32(bytecode, *pc);
            *pc += 4;
            (value > 0).then_some(value)
        }
        _ => None,
    }
}

pub(super) fn consume_store_local(bytecode: &[u8], pc: &mut usize, slot: u16) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::StoreLocal) if decode_u16(bytecode, *pc) == slot => {
            *pc += 2;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_init_local(bytecode: &[u8], pc: &mut usize, slot: u16) -> bool {
    match consume_op(bytecode, pc) {
        Some(Op::InitLocal) if decode_u16(bytecode, *pc) == slot => {
            *pc += 2;
            true
        }
        _ => false,
    }
}

pub(super) fn consume_init_local_any(bytecode: &[u8], pc: &mut usize) -> Option<u16> {
    match consume_op(bytecode, pc) {
        Some(Op::InitLocal) => {
            let slot = decode_u16(bytecode, *pc);
            *pc += 2;
            Some(slot)
        }
        _ => None,
    }
}

pub(super) fn consume_loop_scoped_local_refresh(
    bytecode: &[u8],
    pc: &mut usize,
    slot: u16,
) -> bool {
    if !consume_load_arg_or_local(bytecode, pc, slot) {
        return false;
    }
    match consume_op(bytecode, pc) {
        Some(Op::ResetLocalCell) if decode_u16(bytecode, *pc) == slot => {
            *pc += 2;
        }
        _ => return false,
    }
    consume_store_local(bytecode, pc, slot)
}

pub(super) fn consume_forward_jump_if_false_keep_target(
    bytecode: &[u8],
    pc: &mut usize,
) -> Option<usize> {
    match consume_op(bytecode, pc) {
        Some(Op::JumpIfFalseKeep) => {
            let disp = decode_i32(bytecode, *pc);
            *pc += 4;
            if disp <= 0 {
                return None;
            }
            let target = *pc as i64 + disp as i64;
            (target >= 0).then_some(target as usize)
        }
        _ => None,
    }
}

pub(super) fn consume_forward_jump_if_false_target(
    bytecode: &[u8],
    pc: &mut usize,
) -> Option<usize> {
    match consume_op(bytecode, pc) {
        Some(Op::JumpIfFalse) => {
            let disp = decode_i32(bytecode, *pc);
            *pc += 4;
            if disp <= 0 {
                return None;
            }
            let target = *pc as i64 + disp as i64;
            if target < 0 {
                None
            } else {
                Some(target as usize)
            }
        }
        _ => None,
    }
}

pub(super) fn consume_forward_jump_target(bytecode: &[u8], pc: &mut usize) -> Option<usize> {
    match consume_op(bytecode, pc) {
        Some(Op::Jump) => {
            let disp = decode_i32(bytecode, *pc);
            *pc += 4;
            if disp <= 0 {
                return None;
            }
            let target = *pc as i64 + disp as i64;
            (target >= 0).then_some(target as usize)
        }
        _ => None,
    }
}

pub(super) fn consume_backward_jump_to(bytecode: &[u8], pc: &mut usize, target: usize) -> bool {
    consume_backward_jump_target(bytecode, pc) == Some(target)
}

pub(super) fn consume_backward_jump_target(bytecode: &[u8], pc: &mut usize) -> Option<usize> {
    match consume_op(bytecode, pc) {
        Some(Op::Jump) => {
            let disp = decode_i32(bytecode, *pc);
            *pc += 4;
            if disp >= 0 {
                return None;
            }
            let target = *pc as i64 + disp as i64;
            (target >= 0).then_some(target as usize)
        }
        _ => None,
    }
}

pub(super) fn consume_postfix_increment_update(
    bytecode: &[u8],
    pc: &mut usize,
    index_slot: u16,
) -> bool {
    consume_loop_index_update_step_shape(bytecode, pc, index_slot) == Some(1)
}

pub(super) fn consume_loop_index_update_step_shape(
    bytecode: &[u8],
    pc: &mut usize,
    index_slot: u16,
) -> Option<i64> {
    let refresh_pc = *pc;
    if !consume_loop_scoped_local_refresh(bytecode, pc, index_slot) {
        *pc = refresh_pc;
    }
    let compound_assign_cursor = *pc;
    if consume_load_arg_or_local(bytecode, pc, index_slot) {
        if let Some(step) = consume_positive_push_i32(bytecode, pc) {
            if matches!(consume_op(bytecode, pc), Some(Op::Add))
                && matches!(consume_op(bytecode, pc), Some(Op::Dup))
                && consume_store_local(bytecode, pc, index_slot)
                && matches!(consume_op(bytecode, pc), Some(Op::Pop))
            {
                return Some(step as i64);
            }
        }
    }
    *pc = compound_assign_cursor;
    if !consume_load_arg_or_local(bytecode, pc, index_slot) {
        return None;
    }
    if !matches!(consume_op(bytecode, pc), Some(Op::ToNumeric)) {
        return None;
    }
    if !matches!(consume_op(bytecode, pc), Some(Op::Dup)) {
        return None;
    }
    let old_slot = match consume_op(bytecode, pc) {
        Some(Op::StoreLocal) => {
            let slot = decode_u16(bytecode, *pc);
            *pc += 2;
            slot
        }
        _ => return None,
    };
    let step = match consume_op(bytecode, pc)? {
        Op::Inc => 1,
        Op::LoadArg | Op::LoadLocal => {
            if decode_u16(bytecode, *pc) != index_slot {
                return None;
            }
            *pc += 2;
            let step = consume_positive_push_i32(bytecode, pc)? as i64;
            if !matches!(consume_op(bytecode, pc), Some(Op::Add)) {
                return None;
            }
            step
        }
        _ => return None,
    };
    match consume_op(bytecode, pc)? {
        Op::StoreLocal => {
            let slot = decode_u16(bytecode, *pc);
            *pc += 2;
            if !consume_load_arg_or_local(bytecode, pc, slot) {
                return None;
            }
            if !consume_store_local(bytecode, pc, index_slot) {
                return None;
            }
            if !consume_load_arg_or_local(bytecode, pc, old_slot) {
                return None;
            }
            matches!(consume_op(bytecode, pc), Some(Op::Pop)).then_some(step)
        }
        Op::Dup => {
            if !consume_store_local(bytecode, pc, index_slot) {
                return None;
            }
            matches!(consume_op(bytecode, pc), Some(Op::Pop)).then_some(step)
        }
        _ => None,
    }
}

pub(super) fn consume_op(bytecode: &[u8], pc: &mut usize) -> Option<Op> {
    let op = op_from_byte(*bytecode.get(*pc)?)?;
    *pc += 1;
    Some(op)
}

pub(super) fn consume_return_tail(bytecode: &[u8], mut pc: usize) -> bool {
    if !matches!(
        op_from_byte(*bytecode.get(pc).unwrap_or(&0)),
        Some(Op::Return)
    ) {
        return false;
    }
    pc += 1;
    if pc < bytecode.len() && matches!(op_from_byte(bytecode[pc]), Some(Op::ReturnUndef)) {
        pc += 1;
    }
    pc == bytecode.len()
}

pub(super) fn jump_target_at(bytecode: &[u8], pc: usize, expected: Op) -> Option<usize> {
    let op = op_at_pc(bytecode, pc)?;
    if op != expected || pc + 5 > bytecode.len() {
        return None;
    }
    let disp = i32::from_le_bytes([
        bytecode[pc + 1],
        bytecode[pc + 2],
        bytecode[pc + 3],
        bytecode[pc + 4],
    ]);
    let target = (pc as i64 + 5 + i64::from(disp)).max(0) as usize;
    Some(target)
}

pub(super) fn instruction_pcs(bytecode: &[u8], start_pc: usize, end_pc: usize) -> Vec<usize> {
    instruction_pc_facts::instruction_pcs(bytecode, start_pc, end_pc)
}

pub(super) fn next_instruction_pc_at_or_after(bytecode: &[u8], needle_pc: usize) -> usize {
    let mut pc = 0usize;
    let needle_pc = needle_pc.min(bytecode.len());
    while pc < bytecode.len() {
        if pc >= needle_pc {
            return pc;
        }
        let Some(next_pc) = next_pc_after(bytecode, pc) else {
            break;
        };
        pc = next_pc;
    }
    bytecode.len()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PreheaderLocalToken {
    FreshEmptyArray,
    Other,
}

pub(super) fn fresh_empty_array_preheader_slots(bytecode: &[u8], entry_pc: usize) -> Vec<usize> {
    let mut pc = 0usize;
    let mut stack = Vec::<PreheaderLocalToken>::new();
    let mut slots = Vec::<usize>::new();
    while pc < entry_pc.min(bytecode.len()) {
        let Some(op) = consume_op(bytecode, &mut pc) else {
            break;
        };
        let operand_pc = pc;
        let Some(operand_end) = pc.checked_add(op.operand_size()) else {
            break;
        };
        if operand_end > bytecode.len() || operand_end > entry_pc {
            break;
        }
        match op {
            Op::NewArray if decode_u16(bytecode, operand_pc) == 0 => {
                stack.push(PreheaderLocalToken::FreshEmptyArray);
            }
            Op::NewArray => {
                stack.push(PreheaderLocalToken::Other);
            }
            Op::StoreLocal | Op::InitLocal => {
                let slot = usize::from(decode_u16(bytecode, operand_pc));
                match stack.pop().unwrap_or(PreheaderLocalToken::Other) {
                    PreheaderLocalToken::FreshEmptyArray => {
                        if !slots.contains(&slot) {
                            slots.push(slot);
                        }
                    }
                    PreheaderLocalToken::Other => {
                        slots.retain(|existing| *existing != slot);
                    }
                }
            }
            Op::StoreLocalHoistedFunc | Op::DefineLocal | Op::StoreArg => {
                let slot = usize::from(decode_u16(bytecode, operand_pc));
                slots.retain(|existing| *existing != slot);
                let _ = stack.pop();
            }
            Op::Pop => {
                let _ = stack.pop();
            }
            Op::Dup => {
                let top = stack.last().copied().unwrap_or(PreheaderLocalToken::Other);
                stack.push(top);
            }
            Op::PushNull
            | Op::PushUndef
            | Op::PushTrue
            | Op::PushFalse
            | Op::PushTDZ
            | Op::PushThisRaw
            | Op::PushI32
            | Op::PushConst
            | Op::LoadLocal
            | Op::LoadArg
            | Op::LoadGlobal
            | Op::LoadUpvalue
            | Op::NewObject => {
                stack.push(PreheaderLocalToken::Other);
            }
            _ => {
                stack.clear();
            }
        }
        pc = operand_end;
    }
    slots
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BranchJoinedSetIndexEntryStackPayload {
    pub(super) receiver_slot: usize,
    pub(super) index_slot: usize,
    pub(super) condition_slot: usize,
    pub(super) jump_pc: usize,
    pub(super) pop_pc: usize,
    pub(super) entry_pc: usize,
}

pub(super) enum BranchJoinedSetIndexEntryPayloadHintPlan {
    Published {
        payload: BranchJoinedSetIndexEntryStackPayload,
        specs: Vec<rusty_js_jit::translator::BranchJoinedSetIndexEntryPayloadSpec>,
    },
    Missing,
    RefusedSlotOverflow {
        payload: BranchJoinedSetIndexEntryStackPayload,
    },
}

pub(super) fn branch_joined_setindex_entry_payload_hint_plan(
    sub_bytecode: &[u8],
    source_bytecode: &[u8],
    entry_pc: usize,
) -> BranchJoinedSetIndexEntryPayloadHintPlan {
    let payload = branch_joined_setindex_entry_stack_payload(sub_bytecode, entry_pc)
        .or_else(|| branch_joined_setindex_entry_stack_payload(source_bytecode, entry_pc));
    let Some(payload) = payload else {
        return BranchJoinedSetIndexEntryPayloadHintPlan::Missing;
    };
    let (Ok(receiver_slot), Ok(index_slot)) = (
        u16::try_from(payload.receiver_slot),
        u16::try_from(payload.index_slot),
    ) else {
        return BranchJoinedSetIndexEntryPayloadHintPlan::RefusedSlotOverflow { payload };
    };
    BranchJoinedSetIndexEntryPayloadHintPlan::Published {
        payload,
        specs: vec![
            rusty_js_jit::translator::BranchJoinedSetIndexEntryPayloadSpec {
                source_entry_pc: entry_pc,
                receiver_slot,
                index_slot,
            },
        ],
    }
}

pub(super) fn trace_branch_joined_setindex_entry_payload_hint_published(
    trace: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    payload: &BranchJoinedSetIndexEntryStackPayload,
) {
    if trace {
        eprintln!(
            "[osr-entry-stack-payload-consumer] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=hint-published receiver_slot={} index_slot={} condition_slot={} execute=false next=compile-branch-joined-setindex-entry-payload",
            payload.receiver_slot, payload.index_slot, payload.condition_slot
        );
    }
}

pub(super) fn trace_branch_joined_setindex_entry_payload_missing(
    trace: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    bytecode_len: usize,
) {
    if trace {
        eprintln!(
            "[osr-entry-stack-payload-consumer] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=missing-at-precompile bytecode_len={} execute=false next=classify-entry-payload-detector-call-path",
            bytecode_len
        );
    }
}

pub(super) fn trace_branch_joined_setindex_entry_payload_refused_slot_overflow(
    trace: bool,
    site_pc: usize,
    entry_pc: usize,
    end_pc: usize,
    payload: &BranchJoinedSetIndexEntryStackPayload,
) {
    if trace {
        eprintln!(
            "[osr-entry-stack-payload-consumer] site={site_pc} source_entry_pc={entry_pc} source_end_pc={end_pc} status=refused-slot-overflow receiver_slot={} index_slot={} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-BRANCH-JOINED-SETINDEX-LHS-TARGET-AND-GENERIC-VALUE-PAYLOAD-2026-09-08",
            payload.receiver_slot, payload.index_slot
        );
    }
}

pub(super) fn branch_joined_setindex_entry_stack_payload(
    bytecode: &[u8],
    entry_pc: usize,
) -> Option<BranchJoinedSetIndexEntryStackPayload> {
    let pcs = instruction_pcs(bytecode, 0, entry_pc);
    let mut found = None;
    for window in pcs.windows(4) {
        let receiver_pc = window[0];
        let index_pc = window[1];
        let condition_pc = window[2];
        let jump_pc = window[3];
        if op_at_pc(bytecode, jump_pc) != Some(Op::JumpIfFalse) {
            continue;
        }
        let Some(receiver_slot) = local_operand_at(bytecode, receiver_pc, Op::LoadLocal) else {
            continue;
        };
        let Some(index_slot) = local_operand_at(bytecode, index_pc, Op::LoadLocal) else {
            continue;
        };
        let Some(condition_slot) = local_operand_at(bytecode, condition_pc, Op::LoadLocal) else {
            continue;
        };
        found = Some(BranchJoinedSetIndexEntryStackPayload {
            receiver_slot,
            index_slot,
            condition_slot,
            jump_pc,
            pop_pc: jump_pc,
            entry_pc,
        });
    }
    for window in pcs.windows(5) {
        let receiver_pc = window[0];
        let index_pc = window[1];
        let condition_pc = window[2];
        let jump_pc = window[3];
        let pop_pc = window[4];
        if op_at_pc(bytecode, pop_pc) != Some(Op::Pop)
            || op_at_pc(bytecode, jump_pc) != Some(Op::JumpIfFalseKeep)
        {
            continue;
        }
        let Some(receiver_slot) = local_operand_at(bytecode, receiver_pc, Op::LoadLocal) else {
            continue;
        };
        let Some(index_slot) = local_operand_at(bytecode, index_pc, Op::LoadLocal) else {
            continue;
        };
        let Some(condition_slot) = local_operand_at(bytecode, condition_pc, Op::LoadLocal) else {
            continue;
        };
        found = Some(BranchJoinedSetIndexEntryStackPayload {
            receiver_slot,
            index_slot,
            condition_slot,
            jump_pc,
            pop_pc,
            entry_pc,
        });
    }
    let payload = found?;
    Some(BranchJoinedSetIndexEntryStackPayload { ..payload })
}

pub(super) fn normalize_outer_slice_bytecode(
    bytecode: &[u8],
    entry_pc: usize,
    exit_pc: usize,
) -> Result<(Vec<u8>, Vec<String>), &'static str> {
    if entry_pc >= exit_pc || exit_pc > bytecode.len() {
        return Err("invalid-outer-slice-range");
    }
    let mut normalized = bytecode[entry_pc..exit_pc].to_vec();
    let mut rewrites = Vec::new();
    let pcs = instruction_pcs(bytecode, entry_pc, exit_pc);
    for source_pc in pcs.iter().copied() {
        let Some(op) = op_at_pc(bytecode, source_pc) else {
            return Err("invalid-op-in-outer-slice");
        };
        let (source_target, normalized_disp_offset, instruction_end) = match op {
            Op::Jump
            | Op::JumpIfTrue
            | Op::JumpIfFalse
            | Op::JumpIfTrueKeep
            | Op::JumpIfFalseKeep => {
                let Some(target) = jump_target_at(bytecode, source_pc, op) else {
                    return Err("invalid-jump-in-outer-slice");
                };
                (target, 1, source_pc + 5)
            }
            Op::LocalRelationalJump => {
                if source_pc + 11 > bytecode.len()
                    || !matches!(
                        op_from_byte(bytecode[source_pc + 6]),
                        Some(Op::JumpIfTrue | Op::JumpIfFalse)
                    )
                {
                    return Err("invalid-local-relational-jump-in-outer-slice");
                }
                let disp = i32::from_le_bytes([
                    bytecode[source_pc + 7],
                    bytecode[source_pc + 8],
                    bytecode[source_pc + 9],
                    bytecode[source_pc + 10],
                ]);
                let target = (source_pc as i64 + 12 + i64::from(disp)).max(0) as usize;
                (target, 7, source_pc + 12)
            }
            Op::LocalI32PredicateJump | Op::LocalI32PredicateJumpKeep => {
                if source_pc + 14 > bytecode.len()
                    || !matches!(
                        op_from_byte(bytecode[source_pc + 9]),
                        Some(
                            Op::JumpIfTrue
                                | Op::JumpIfFalse
                                | Op::JumpIfTrueKeep
                                | Op::JumpIfFalseKeep
                        )
                    )
                {
                    return Err("invalid-local-i32-predicate-jump-in-outer-slice");
                }
                let disp = i32::from_le_bytes([
                    bytecode[source_pc + 10],
                    bytecode[source_pc + 11],
                    bytecode[source_pc + 12],
                    bytecode[source_pc + 13],
                ]);
                let target = (source_pc as i64 + 14 + i64::from(disp)).max(0) as usize;
                (target, 10, source_pc + 14)
            }
            Op::LocalI32AddStorePopJump => {
                if source_pc + 19 > bytecode.len()
                    || op_from_byte(bytecode[source_pc + 14]) != Some(Op::Jump)
                {
                    return Err("invalid-local-i32-add-store-pop-jump-in-outer-slice");
                }
                let disp = i32::from_le_bytes([
                    bytecode[source_pc + 15],
                    bytecode[source_pc + 16],
                    bytecode[source_pc + 17],
                    bytecode[source_pc + 18],
                ]);
                let target = (source_pc as i64 + 19 + i64::from(disp)).max(0) as usize;
                (target, 15, source_pc + 19)
            }
            Op::IncLocalNoResultJump | Op::DecLocalNoResultJump => {
                if source_pc + 8 > bytecode.len()
                    || op_from_byte(bytecode[source_pc + 3]) != Some(Op::Jump)
                {
                    return Err("invalid-local-incdec-jump-in-outer-slice");
                }
                let disp = i32::from_le_bytes([
                    bytecode[source_pc + 4],
                    bytecode[source_pc + 5],
                    bytecode[source_pc + 6],
                    bytecode[source_pc + 7],
                ]);
                let target = (source_pc as i64 + 8 + i64::from(disp)).max(0) as usize;
                (target, 4, source_pc + 8)
            }
            _ => continue,
        };
        if source_target < entry_pc || source_target > exit_pc {
            return Err("jump-target-leaves-outer-slice");
        }
        let preserved_predicate_jump_entry = source_target
            .checked_sub(9)
            .and_then(|carrier_pc| op_at_pc(bytecode, carrier_pc))
            .is_some_and(|carrier| {
                matches!(
                    carrier,
                    Op::LocalI32PredicateJump | Op::LocalI32PredicateJumpKeep
                )
            })
            && matches!(
                op_at_pc(bytecode, source_target),
                Some(Op::JumpIfTrue | Op::JumpIfFalse | Op::JumpIfTrueKeep | Op::JumpIfFalseKeep)
            );
        if source_target != exit_pc
            && !pcs.contains(&source_target)
            && !preserved_predicate_jump_entry
        {
            return Err("jump-target-not-instruction-boundary");
        }
        let normalized_pc = source_pc - entry_pc;
        let normalized_target = source_target - entry_pc;
        let normalized_end = instruction_end - entry_pc;
        let Some(new_disp) = (normalized_target as i32).checked_sub(normalized_end as i32) else {
            return Err("normalized-jump-displacement-overflow");
        };
        normalized
            [normalized_pc + normalized_disp_offset..normalized_pc + normalized_disp_offset + 4]
            .copy_from_slice(&new_disp.to_le_bytes());
        rewrites.push(format!(
            "{source_pc}->{source_target}=>{normalized_pc}->{normalized_target}"
        ));
    }
    Ok((normalized, rewrites))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(out: &mut Vec<u8>, op: Op) {
        out.push(op as u8);
    }

    fn op_u16(out: &mut Vec<u8>, op: Op, operand: u16) {
        out.push(op as u8);
        out.extend_from_slice(&operand.to_le_bytes());
    }

    fn op_i32(out: &mut Vec<u8>, op: Op, operand: i32) {
        out.push(op as u8);
        out.extend_from_slice(&operand.to_le_bytes());
    }

    fn make_jump_bytecode(disp: i32) -> (Vec<u8>, usize) {
        let mut bc = vec![0u8; 5];
        bc[0] = Op::Jump as u8;
        bc[1..5].copy_from_slice(&disp.to_le_bytes());
        let site_pc = 0;
        (bc, site_pc)
    }

    #[test]
    fn osr_loop_region_basic_back_edge() {
        let mut bc = vec![0u8; 10];
        bc[5] = Op::Jump as u8;
        bc[6..10].copy_from_slice(&(-10_i32).to_le_bytes());
        let region = compute_loop_region(&bc, 5);
        assert_eq!(
            region,
            Some((0, 10)),
            "back-edge at site=5 disp=-10 should produce region (0, 10); got {:?}",
            region
        );
    }

    #[test]
    fn osr_loop_region_rejects_forward_jump() {
        let (bc, site_pc) = make_jump_bytecode(10);
        assert_eq!(
            compute_loop_region(&bc, site_pc),
            None,
            "forward jump must not be detected as a loop region"
        );
    }

    #[test]
    fn direct_condition_prefix_collects_fused_relational_operands() {
        let mut bc = vec![Op::LocalRelationalJump as u8];
        bc.extend_from_slice(&15_u16.to_le_bytes());
        bc.extend_from_slice(&14_u16.to_le_bytes());
        bc.push(Op::Lt as u8);
        bc.push(Op::JumpIfFalse as u8);
        bc.extend_from_slice(&0_i32.to_le_bytes());

        assert_eq!(
            direct_condition_prefix_live_in_load_slots(&bc, 0, bc.len(), 16),
            vec![15, 14]
        );
    }

    #[test]
    fn direct_condition_prefix_contract_requires_fused_false_exit_and_cursor_write() {
        let mut bc = vec![Op::LocalRelationalJump as u8];
        bc.extend_from_slice(&2_u16.to_le_bytes());
        bc.extend_from_slice(&0_u16.to_le_bytes());
        bc.push(Op::Lt as u8);
        bc.push(Op::JumpIfFalse as u8);
        let disp_offset = bc.len();
        bc.extend_from_slice(&0_i32.to_le_bytes());
        bc.push(Op::Nop as u8);
        let store_pc = bc.len();
        op_u16(&mut bc, Op::StoreLocal, 2);
        let end_pc = bc.len();
        let displacement = end_pc as i32 - 12;
        bc[disp_offset..disp_offset + 4].copy_from_slice(&displacement.to_le_bytes());

        assert_eq!(
            direct_condition_prefix_livein_contract(&bc, 0, end_pc, 3),
            Some(DirectConditionPrefixLiveinContract {
                guard_pc: 0,
                cursor_slot: 2,
                bound_slot: 0,
                comparison: Op::Lt,
                false_target_pc: end_pc,
                cursor_write_pcs: vec![store_pc],
            })
        );
    }

    #[test]
    fn direct_condition_prefix_contract_refuses_unproven_cursor_update() {
        let mut bc = vec![Op::LocalRelationalJump as u8];
        bc.extend_from_slice(&2_u16.to_le_bytes());
        bc.extend_from_slice(&0_u16.to_le_bytes());
        bc.push(Op::Lt as u8);
        bc.push(Op::JumpIfFalse as u8);
        let disp_offset = bc.len();
        bc.extend_from_slice(&0_i32.to_le_bytes());
        bc.push(Op::Nop as u8);
        op_u16(&mut bc, Op::StoreLocal, 1);
        let end_pc = bc.len();
        let displacement = end_pc as i32 - 12;
        bc[disp_offset..disp_offset + 4].copy_from_slice(&displacement.to_le_bytes());

        assert_eq!(
            direct_condition_prefix_livein_contract(&bc, 0, end_pc, 3),
            None
        );
    }

    #[test]
    fn direct_condition_prefix_contract_allows_normalized_prefix_before_guard() {
        let mut bc = vec![
            Op::PushTrue as u8,
            Op::Pop as u8,
            Op::LocalRelationalJump as u8,
        ];
        bc.extend_from_slice(&2_u16.to_le_bytes());
        bc.extend_from_slice(&0_u16.to_le_bytes());
        bc.push(Op::Lt as u8);
        bc.push(Op::JumpIfFalse as u8);
        let disp_offset = bc.len();
        bc.extend_from_slice(&0_i32.to_le_bytes());
        bc.push(Op::Nop as u8);
        let guard_end_pc = bc.len();
        let cursor_write_pc = bc.len();
        bc.push(Op::IncLocalNoResultJump as u8);
        bc.extend_from_slice(&2_u16.to_le_bytes());
        let end_pc = bc.len();
        let displacement = i32::try_from(end_pc - guard_end_pc).unwrap();
        bc[disp_offset..disp_offset + 4].copy_from_slice(&displacement.to_le_bytes());

        assert_eq!(
            direct_condition_prefix_livein_contract(&bc, 0, end_pc, 3),
            Some(DirectConditionPrefixLiveinContract {
                guard_pc: 2,
                cursor_slot: 2,
                bound_slot: 0,
                comparison: Op::Lt,
                false_target_pc: end_pc,
                cursor_write_pcs: vec![cursor_write_pc],
            })
        );
    }

    #[test]
    fn normalize_outer_slice_rewrites_local_i32_add_store_pop_jump() {
        let mut bc = vec![Op::PushNull as u8];
        let entry_pc = bc.len();
        bc.push(Op::LocalI32AddStorePopJump as u8);
        bc.extend_from_slice(&0_u16.to_le_bytes());
        bc.extend_from_slice(&1_i32.to_le_bytes());
        bc.extend_from_slice(&0_u16.to_le_bytes());
        bc.push(Op::Jump as u8);
        let disp_offset = bc.len();
        bc.extend_from_slice(&0_i32.to_le_bytes());
        bc.extend_from_slice(&[0; 5]);
        let exit_pc = bc.len();
        let disp = entry_pc as i32 - exit_pc as i32;
        bc[disp_offset..disp_offset + 4].copy_from_slice(&disp.to_le_bytes());

        let (normalized, rewrites) =
            normalize_outer_slice_bytecode(&bc, entry_pc, exit_pc).expect("normalizes carrier");

        assert_eq!(rewrites, vec![format!("{entry_pc}->{entry_pc}=>0->0")]);
        let normalized_disp = i32::from_le_bytes([
            normalized[15],
            normalized[16],
            normalized[17],
            normalized[18],
        ]);
        assert_eq!(19_i32 + normalized_disp, 0);
    }

    #[test]
    fn normalize_outer_slice_rewrites_local_relational_jump() {
        let mut bc = vec![Op::PushNull as u8];
        let entry_pc = bc.len();
        bc.push(Op::LocalRelationalJump as u8);
        bc.extend_from_slice(&0_u16.to_le_bytes());
        bc.extend_from_slice(&1_u16.to_le_bytes());
        bc.push(Op::Lt as u8);
        bc.push(Op::JumpIfFalse as u8);
        let disp_offset = bc.len();
        bc.extend_from_slice(&0_i32.to_le_bytes());
        bc.extend_from_slice(&[0; 5]);
        let exit_pc = bc.len();
        let disp = exit_pc as i32 - (entry_pc as i32 + 12);
        bc[disp_offset..disp_offset + 4].copy_from_slice(&disp.to_le_bytes());

        let (normalized, rewrites) =
            normalize_outer_slice_bytecode(&bc, entry_pc, exit_pc).expect("normalizes carrier");

        assert_eq!(
            rewrites,
            vec![format!("{entry_pc}->{exit_pc}=>0->{}", exit_pc - entry_pc)]
        );
        let normalized_disp =
            i32::from_le_bytes([normalized[7], normalized[8], normalized[9], normalized[10]]);
        assert_eq!(12_i32 + normalized_disp, (exit_pc - entry_pc) as i32);
    }

    #[test]
    fn normalize_outer_slice_rewrites_local_i32_predicate_jump() {
        let mut bc = vec![Op::PushNull as u8];
        let entry_pc = bc.len();
        bc.push(Op::LocalI32PredicateJump as u8);
        bc.extend_from_slice(&0_u16.to_le_bytes());
        bc.extend_from_slice(&1_i32.to_le_bytes());
        bc.push(Op::Lt as u8);
        bc.push(0);
        bc.push(Op::JumpIfFalse as u8);
        let disp_offset = bc.len();
        bc.extend_from_slice(&0_i32.to_le_bytes());
        bc.extend_from_slice(&[0; 5]);
        let exit_pc = bc.len();
        let disp = exit_pc as i32 - (entry_pc as i32 + 14);
        bc[disp_offset..disp_offset + 4].copy_from_slice(&disp.to_le_bytes());

        let (normalized, rewrites) =
            normalize_outer_slice_bytecode(&bc, entry_pc, exit_pc).expect("normalizes carrier");

        assert_eq!(
            rewrites,
            vec![format!("{entry_pc}->{exit_pc}=>0->{}", exit_pc - entry_pc)]
        );
        let normalized_disp = i32::from_le_bytes([
            normalized[10],
            normalized[11],
            normalized[12],
            normalized[13],
        ]);
        assert_eq!(14_i32 + normalized_disp, (exit_pc - entry_pc) as i32);
    }

    #[test]
    fn normalize_outer_slice_preserves_predicate_carrier_jump_entry_target() {
        fn append_predicate_keep_carrier(bytecode: &mut Vec<u8>, target: usize) {
            let pc = bytecode.len();
            bytecode.push(Op::LocalI32PredicateJumpKeep as u8);
            bytecode.extend_from_slice(&0_u16.to_le_bytes());
            bytecode.extend_from_slice(&1_i32.to_le_bytes());
            bytecode.push(Op::Lt as u8);
            bytecode.push(0);
            bytecode.push(Op::JumpIfFalseKeep as u8);
            let disp_offset = bytecode.len();
            bytecode.extend_from_slice(&0_i32.to_le_bytes());
            bytecode.push(Op::Pop as u8);
            let disp = target as i32 - (pc as i32 + 14);
            bytecode[disp_offset..disp_offset + 4].copy_from_slice(&disp.to_le_bytes());
        }

        let mut bc = Vec::new();
        append_predicate_keep_carrier(&mut bc, 24);
        append_predicate_keep_carrier(&mut bc, 30);

        let (normalized, rewrites) =
            normalize_outer_slice_bytecode(&bc, 0, bc.len()).expect("normalizes jump entry");

        assert_eq!(rewrites, vec!["0->24=>0->24", "15->30=>15->30"]);
        assert_eq!(normalized, bc);
    }

    #[test]
    fn normalize_outer_slice_rewrites_inc_local_no_result_jump() {
        let mut bc = vec![Op::PushNull as u8];
        let entry_pc = bc.len();
        bc.push(Op::IncLocalNoResultJump as u8);
        bc.extend_from_slice(&11_u16.to_le_bytes());
        bc.push(Op::Jump as u8);
        let disp_offset = bc.len();
        bc.extend_from_slice(&0_i32.to_le_bytes());
        let exit_pc = bc.len();
        let disp = entry_pc as i32 - exit_pc as i32;
        bc[disp_offset..disp_offset + 4].copy_from_slice(&disp.to_le_bytes());

        let (normalized, rewrites) =
            normalize_outer_slice_bytecode(&bc, entry_pc, exit_pc).expect("normalizes carrier");

        assert_eq!(rewrites, vec![format!("{entry_pc}->{entry_pc}=>0->0")]);
        let normalized_disp =
            i32::from_le_bytes([normalized[4], normalized[5], normalized[6], normalized[7]]);
        assert_eq!(8_i32 + normalized_disp, 0);
    }

    #[test]
    fn normalize_outer_slice_preserves_canonical_fannkuch_score_loop() {
        fn find_function(
            constants: &rusty_js_bytecode::ConstantsPool,
            name: &str,
        ) -> Option<rusty_js_bytecode::FunctionProto> {
            for constant in constants.entries() {
                let proto = match constant {
                    rusty_js_bytecode::Constant::Function(proto) => proto.clone(),
                    rusty_js_bytecode::Constant::LazyFunction(lazy) => lazy.proto_result().ok()?,
                    _ => continue,
                };
                if proto.display_name == name {
                    return Some(proto.as_ref().clone());
                }
                if let Some(found) = find_function(&proto.constants, name) {
                    return Some(found);
                }
            }
            None
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/rusty-js-runtime/fixtures/cruftbench/neutral-corpus/programs/fannkuch-redux.js");
        let source = std::fs::read_to_string(&path).expect("read canonical fannkuch source");
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            &source,
            &format!("file://{}", path.display()),
        )
        .expect("compile canonical fannkuch source");
        let fannkuch = find_function(&module.constants, "fannkuch")
            .expect("canonical source materializes fannkuch");

        let (normalized, rewrites) = normalize_outer_slice_bytecode(&fannkuch.bytecode, 218, 262)
            .expect("canonical score loop normalizes");
        assert_eq!(normalized.len(), 44);
        assert_eq!(
            rewrites,
            vec!["218->262=>0->44".to_string(), "254->218=>36->0".to_string()]
        );
        assert_eq!(12_i32 + decode_i32(&normalized, 7), 44);
        assert_eq!(44_i32 + decode_i32(&normalized, 40), 0);
    }

    #[test]
    fn canonical_nbody_nested_backedge_regions_normalize_without_losing_control_flow() {
        fn find_function(
            constants: &rusty_js_bytecode::ConstantsPool,
            name: &str,
        ) -> Option<rusty_js_bytecode::FunctionProto> {
            for constant in constants.entries() {
                let proto = match constant {
                    rusty_js_bytecode::Constant::Function(proto) => proto.clone(),
                    rusty_js_bytecode::Constant::LazyFunction(lazy) => lazy.proto_result().ok()?,
                    _ => continue,
                };
                if proto.display_name == name {
                    return Some(proto.as_ref().clone());
                }
                if let Some(found) = find_function(&proto.constants, name) {
                    return Some(found);
                }
            }
            None
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/rusty-js-runtime/fixtures/cruftbench/neutral-corpus/programs/nbody.js");
        let source = std::fs::read_to_string(&path).expect("read canonical nbody source");
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            &source,
            &format!("file://{}", path.display()),
        )
        .expect("compile canonical nbody source");
        let advance = find_function(&module.constants, "advance")
            .expect("canonical source materializes advance");

        for site_pc in [465usize, 482, 666] {
            let (entry_pc, end_pc) =
                compute_loop_region(&advance.bytecode, site_pc).expect("Nbody backedge region");
            let (normalized, rewrites) = normalize_outer_slice_bytecode(
                &advance.bytecode,
                entry_pc,
                end_pc,
            )
            .unwrap_or_else(|reason| {
                panic!(
                    "Nbody backedge must retain an independently normalized control-flow slice: site={site_pc} region={entry_pc}..{end_pc} reason={reason}"
                )
            });
            assert_eq!(normalized.len(), end_pc - entry_pc);
            assert!(
                !rewrites.is_empty(),
                "Nbody backedge must carry a rewritten control-flow edge: site={site_pc} region={entry_pc}..{end_pc}"
            );
        }
    }

    #[test]
    fn canonical_nbody_nested_region_record_preserves_exact_exit_coordinates() {
        use crate::interp::lejit_outer_slice::{
            nested_osr_region_compile_disabled_probe, nested_osr_region_forced_deopt_packet,
            nested_osr_region_mixed_domain_map, nested_osr_region_record,
            outer_slice_synthetic_proto_normalizer_probe, OsrOuterSliceContractCandidate,
            OsrOuterSliceLoweringContract,
        };

        fn find_function(
            constants: &rusty_js_bytecode::ConstantsPool,
            name: &str,
        ) -> Option<rusty_js_bytecode::FunctionProto> {
            for constant in constants.entries() {
                let proto = match constant {
                    rusty_js_bytecode::Constant::Function(proto) => proto.clone(),
                    rusty_js_bytecode::Constant::LazyFunction(lazy) => lazy.proto_result().ok()?,
                    _ => continue,
                };
                if proto.display_name == name {
                    return Some(proto.as_ref().clone());
                }
                if let Some(found) = find_function(&proto.constants, name) {
                    return Some(found);
                }
            }
            None
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/rusty-js-runtime/fixtures/cruftbench/neutral-corpus/programs/nbody.js");
        let source = std::fs::read_to_string(&path).expect("read canonical nbody source");
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            &source,
            &format!("file://{}", path.display()),
        )
        .expect("compile canonical nbody source");
        let advance = find_function(&module.constants, "advance")
            .expect("canonical source materializes advance");
        let site_pc = 465;
        let (entry_pc, end_pc) =
            compute_loop_region(&advance.bytecode, site_pc).expect("Nbody nested region");
        let candidate = OsrOuterSliceContractCandidate {
            bound_receiver_slot: 0,
            write_receiver_slot: 3,
            outer_induction_slot: 1,
            inner_induction_slot: 2,
            accumulator_slot: 4,
            inner_read_receiver_slot: 25,
            outer_guard_pc: entry_pc,
            inner_guard_pc: entry_pc,
            inner_read_pc: entry_pc,
            accumulator_store_pc: entry_pc,
            final_write_pc: entry_pc,
            final_write_resume_pc: end_pc,
            inner_backedge_pc: site_pc,
            outer_backedge_pc: site_pc,
            outer_exit_pc: end_pc,
        };
        let lowering = OsrOuterSliceLoweringContract {
            helper_setindex: "test",
            helper_deopt: "test",
            generated_entry_pc: entry_pc,
            generated_exit_pc: end_pc,
            final_write_pc: entry_pc,
            resume_pc: end_pc,
            register_payload_slots: vec![0, 1, 2, 3, 4, 25],
            padded_register_payload_slots: vec![
                Some(0),
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(25),
            ],
            frame_base_required: false,
            setindex_semantics: "test",
            execution_gate: "test",
        };
        let normalizer =
            outer_slice_synthetic_proto_normalizer_probe(&advance.bytecode, &candidate, &lowering)
                .expect("Nbody nested region normalizes");
        let record = nested_osr_region_record(
            site_pc,
            entry_pc,
            end_pc,
            &normalizer,
            &[0, 1, 2, 3, 4, 25],
            &[1, 2, 4],
            end_pc,
            end_pc,
        )
        .expect("Nbody nested region receives exact exits");
        assert_eq!(record.source_site_pc, site_pc);
        assert_eq!(record.normalized_proto.len(), end_pc - entry_pc);
        assert_eq!(
            record
                .source_coordinate_map
                .source_pc(record.normal_exit_normalized_pc, entry_pc),
            Some(end_pc)
        );
        assert_eq!(
            record
                .source_coordinate_map
                .source_pc(record.deopt_resume_normalized_pc, entry_pc),
            Some(end_pc)
        );
        assert_eq!(record.payload_slots, vec![0, 1, 2, 3, 4, 25]);
        assert_eq!(record.storeback_slots, vec![1, 2, 4]);

        let snapshot = vec![
            crate::value::Value::Object(rusty_js_gc::ObjectId(10)),
            crate::value::Value::Number(1.0),
            crate::value::Value::Number(2.0),
            crate::value::Value::Object(rusty_js_gc::ObjectId(11)),
            crate::value::Value::Number(4.0),
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Undefined,
            crate::value::Value::Object(rusty_js_gc::ObjectId(12)),
        ];
        let domains = nested_osr_region_mixed_domain_map(&record, &snapshot)
            .expect("Nbody mixed-domain payload is explicit");
        assert_eq!(domains.object_payload_slots, vec![0, 3, 25]);
        assert_eq!(domains.numeric_payload_slots, vec![1, 2, 4]);
        assert_eq!(
            domains.rooted_object_payloads,
            vec![
                (0, rusty_js_gc::ObjectId(10)),
                (3, rusty_js_gc::ObjectId(11)),
                (25, rusty_js_gc::ObjectId(12)),
            ]
        );
        assert_eq!(domains.object_rooting_owner, "interpreter-frame-snapshot");
        let forced = rusty_js_jit::DeoptRecoveredState {
            reason: rusty_js_jit::DeoptReason::RuntimeHelperBailout { helper_id: 0x4e42 },
            resume_pc: record.deopt_resume_normalized_pc as u32,
            local_values: vec![
                (1, 1.0_f64.to_bits() as i64),
                (2, 2.0_f64.to_bits() as i64),
                (4, 4.0_f64.to_bits() as i64),
            ],
            stack_values: Vec::new(),
        };
        let packet = nested_osr_region_forced_deopt_packet(&record, &domains, &forced, &snapshot)
            .expect("Nbody terminal deopt packet preserves typed frame state");
        assert_eq!(packet.source_resume_pc, end_pc);
        assert!(packet.stack_is_empty);
        assert_eq!(packet.no_replay_boundary, "terminal-normal-exit");
        assert_eq!(packet.recovered_locals.len(), 6);
        let mut normalized_proto = advance.clone();
        normalized_proto.bytecode = record.normalized_proto.clone();
        let compile_probe = nested_osr_region_compile_disabled_probe(&record, &normalized_proto);
        eprintln!(
            "[nbody-nested-region-compile-probe] status={} deopt_sites={} frame_base={} rows={:?} domain_maps={:?} associations={:?} coordinates={:?} pairs={:?} refusal={:?}",
            compile_probe.status,
            compile_probe.compiled_deopt_sites,
            compile_probe.uses_frame_base_transport,
            compile_probe.deopt_rows,
            compile_probe.domain_map_rows,
            compile_probe.deopt_domain_association_rows,
            compile_probe.emitted_deopt_coordinate_rows,
            compile_probe.emitted_deopt_pair_rows,
            compile_probe.refusal_reason,
        );
        assert!(matches!(compile_probe.status, "compiled" | "refused"));
        if compile_probe.status == "compiled" {
            assert!(compile_probe.refusal_reason.is_none());
            assert_eq!(compile_probe.deopt_domain_association_rows.len(), 12);
            assert!(compile_probe
                .deopt_domain_association_rows
                .iter()
                .all(|row| row.contains("class=unique-local-layout-match")));
            assert_eq!(compile_probe.emitted_deopt_coordinate_rows.len(), 12);
            assert!(compile_probe
                .emitted_deopt_coordinate_rows
                .iter()
                .all(|row| row.contains("record_target=false")));
            assert_eq!(compile_probe.emitted_deopt_pair_rows.len(), 6);
            assert!(compile_probe
                .emitted_deopt_pair_rows
                .iter()
                .all(|row| row.contains("replay=true:no_replay=true")));
        } else {
            assert!(compile_probe.refusal_reason.is_some());
        }
        let mut invalid_snapshot = snapshot;
        invalid_snapshot[4] = crate::value::Value::Object(rusty_js_gc::ObjectId(13));
        assert_eq!(
            nested_osr_region_mixed_domain_map(&record, &invalid_snapshot).unwrap_err(),
            "nested-region-storeback-domain-not-numeric"
        );
    }

    #[test]
    fn canonical_fannkuch_score_loop_synthetic_proto_compiles_for_osr() {
        fn find_function(
            constants: &rusty_js_bytecode::ConstantsPool,
            name: &str,
        ) -> Option<rusty_js_bytecode::FunctionProto> {
            for constant in constants.entries() {
                let proto = match constant {
                    rusty_js_bytecode::Constant::Function(proto) => proto.clone(),
                    rusty_js_bytecode::Constant::LazyFunction(lazy) => lazy.proto_result().ok()?,
                    _ => continue,
                };
                if proto.display_name == name {
                    return Some(proto.as_ref().clone());
                }
                if let Some(found) = find_function(&proto.constants, name) {
                    return Some(found);
                }
            }
            None
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/rusty-js-runtime/fixtures/cruftbench/neutral-corpus/programs/fannkuch-redux.js");
        let source = std::fs::read_to_string(&path).expect("read canonical fannkuch source");
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            &source,
            &format!("file://{}", path.display()),
        )
        .expect("compile canonical fannkuch source");
        let mut synthetic = find_function(&module.constants, "fannkuch")
            .expect("canonical source materializes fannkuch");
        let live_in_slots =
            direct_live_in_load_slots_until(&synthetic.bytecode, 218, 262, synthetic.locals.len());
        assert_eq!(live_in_slots, vec![1, 11, 2]);
        assert_eq!(
            live_in_slots
                .iter()
                .map(|slot| synthetic.locals[*slot].name.as_str())
                .collect::<Vec<_>>(),
            vec!["perm", "<scoped@11>i", "perm1"],
        );
        synthetic.bytecode = normalize_outer_slice_bytecode(&synthetic.bytecode, 218, 262)
            .expect("canonical score loop normalizes")
            .0;
        synthetic.bytecode.push(Op::ReturnUndef as u8);
        synthetic.display_name = "<fannkuch-score-loop@218>".to_string();

        assert_eq!(synthetic.locals.len(), 21);
        let compiled = rusty_js_jit::compile_function_osr(&synthetic)
            .expect("canonical Fannkuch score-loop synthetic proto compiles for OSR");
        assert!(matches!(compiled.func, rusty_js_jit::JitFn::ArityOsr(_)));
        assert_eq!(
            compiled.osr_snapshot_live_slots,
            (0..21).collect::<Vec<_>>()
        );
        assert_eq!(compiled.osr_storeback_slots, vec![11]);

        let contract = rusty_js_jit::OsrScalarStorebackContract {
            payload_slots: live_in_slots,
            i64_payload_slots: Vec::new(),
            object_payload_slots: vec![1, 2],
            string_payload_slots: Vec::new(),
            storeback_slots: Some(vec![11]),
            storeback_suffix_literals: Vec::new(),
        };
        let mixed = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
            &synthetic,
            &[],
            &contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("canonical Fannkuch score-loop compiles for the mixed payload ABI");
        assert_eq!(mixed.osr_scalar_payload_slots, vec![1, 11, 2]);
        assert_eq!(mixed.osr_storeback_slots, vec![11]);
        assert!(mixed.deopt_sites.is_empty());
        assert!(mixed.osr_resume_mode);
    }

    #[test]
    fn canonical_fannkuch_indexed_write_prefix_compiles_for_mixed_osr() {
        fn find_function(
            constants: &rusty_js_bytecode::ConstantsPool,
            name: &str,
        ) -> Option<rusty_js_bytecode::FunctionProto> {
            for constant in constants.entries() {
                let proto = match constant {
                    rusty_js_bytecode::Constant::Function(proto) => proto.clone(),
                    rusty_js_bytecode::Constant::LazyFunction(lazy) => lazy.proto_result().ok()?,
                    _ => continue,
                };
                if proto.display_name == name {
                    return Some(proto.as_ref().clone());
                }
                if let Some(found) = find_function(&proto.constants, name) {
                    return Some(found);
                }
            }
            None
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/rusty-js-runtime/fixtures/cruftbench/neutral-corpus/programs/fannkuch-redux.js");
        let source = std::fs::read_to_string(&path).expect("read canonical fannkuch source");
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            &source,
            &format!("file://{}", path.display()),
        )
        .expect("compile canonical fannkuch source");
        let mut synthetic = find_function(&module.constants, "fannkuch")
            .expect("canonical source materializes fannkuch");
        let (normalized, rewrites) = normalize_outer_slice_bytecode(&synthetic.bytecode, 230, 245)
            .expect("canonical indexed-write prefix normalizes");
        assert_eq!(normalized.len(), 15);
        assert!(rewrites.is_empty());
        synthetic.bytecode = normalized;
        synthetic.bytecode.push(Op::ReturnUndef as u8);
        synthetic.display_name = "<fannkuch-indexed-write@230>".to_string();

        let contract = rusty_js_jit::OsrScalarStorebackContract {
            payload_slots: vec![1, 11, 2],
            i64_payload_slots: Vec::new(),
            object_payload_slots: vec![1, 2],
            string_payload_slots: Vec::new(),
            storeback_slots: Some(vec![11]),
            storeback_suffix_literals: Vec::new(),
        };
        let compiled = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
            &synthetic,
            &[],
            &contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("canonical Fannkuch indexed-write prefix compiles for mixed OSR");
        assert_eq!(compiled.osr_scalar_payload_slots, vec![1, 11, 2]);
        assert_eq!(compiled.osr_storeback_slots, vec![11]);
        assert!(compiled.deopt_sites.is_empty());
        assert!(compiled.osr_resume_mode);
        assert!((0..16).all(|pc| compiled.indexed_write_status_transaction(pc).is_none()));

        let terminal_contract = rusty_js_jit::OsrScalarStorebackContract {
            payload_slots: vec![1, 11, 2],
            i64_payload_slots: Vec::new(),
            object_payload_slots: vec![1, 2],
            string_payload_slots: Vec::new(),
            storeback_slots: Some(Vec::new()),
            storeback_suffix_literals: Vec::new(),
        };
        let terminal = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
            &synthetic,
            &[],
            &terminal_contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("canonical Fannkuch terminal indexed-write prefix compiles for mixed OSR");
        assert_eq!(terminal.osr_scalar_payload_slots, vec![1, 11, 2]);
        assert!(terminal.osr_storeback_slots.is_empty());
        assert!(terminal.deopt_sites.is_empty());
        assert!(terminal.osr_resume_mode);
    }

    #[test]
    fn canonical_fannkuch_score_loop_has_direct_livein_copy_contract() {
        fn find_function(
            constants: &rusty_js_bytecode::ConstantsPool,
            name: &str,
        ) -> Option<rusty_js_bytecode::FunctionProto> {
            for constant in constants.entries() {
                let proto = match constant {
                    rusty_js_bytecode::Constant::Function(proto) => proto.clone(),
                    rusty_js_bytecode::Constant::LazyFunction(lazy) => lazy.proto_result().ok()?,
                    _ => continue,
                };
                if proto.display_name == name {
                    return Some(proto.as_ref().clone());
                }
                if let Some(found) = find_function(&proto.constants, name) {
                    return Some(found);
                }
            }
            None
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/rusty-js-runtime/fixtures/cruftbench/neutral-corpus/programs/fannkuch-redux.js");
        let source = std::fs::read_to_string(&path).expect("read canonical fannkuch source");
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            &source,
            &format!("file://{}", path.display()),
        )
        .expect("compile canonical fannkuch source");
        let fannkuch = find_function(&module.constants, "fannkuch")
            .expect("canonical source materializes fannkuch");
        let post_loop_live_slots = direct_live_in_load_slots_until(
            &fannkuch.bytecode,
            262,
            fannkuch.bytecode.len(),
            fannkuch.locals.len(),
        );
        let candidate = super::super::lejit_osr_types::direct_livein_indexed_copy_loop_candidate(
            &fannkuch.bytecode,
            218,
            262,
            fannkuch.locals.len(),
            &post_loop_live_slots,
        )
        .expect("canonical Fannkuch score loop has a complete direct-livein copy contract");

        assert_eq!(post_loop_live_slots, vec![1, 6, 7, 4, 0, 2, 3]);
        assert_eq!(candidate.object_payload_slots, [1, 2]);
        assert_eq!(candidate.numeric_payload_slots, [11, 0]);
        assert_eq!(candidate.preserved_post_loop_slots, post_loop_live_slots);
        assert_eq!(candidate.write_pc, 243);
        assert_eq!(candidate.completed_resume_pc, 245);

        let mut synthetic = fannkuch.clone();
        synthetic.bytecode = normalize_outer_slice_bytecode(&synthetic.bytecode, 218, 262)
            .expect("canonical score loop normalizes")
            .0;
        synthetic.bytecode.push(Op::ReturnUndef as u8);
        let contract = rusty_js_jit::OsrScalarStorebackContract {
            payload_slots: vec![1, 11, 2, 0],
            i64_payload_slots: Vec::new(),
            object_payload_slots: vec![1, 2],
            string_payload_slots: Vec::new(),
            storeback_slots: Some(Vec::new()),
            storeback_suffix_literals: Vec::new(),
        };
        let compiled = rusty_js_jit::compile_function_osr_mixed_scalar_storeback(
            &synthetic,
            &[],
            &contract,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("canonical Fannkuch direct-livein copy ABI compiles");
        assert_eq!(compiled.osr_scalar_payload_slots, contract.payload_slots);
        assert!(compiled.osr_storeback_slots.is_empty());
        assert!(compiled.deopt_sites.is_empty());
        assert!(compiled.osr_resume_mode);
        assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(4));
        assert_eq!(compiled.func.osr_scalar_arity(), Some(4));
    }

    #[test]
    fn canonical_fannkuch_reversal_inner_slice_publishes_only_source_bound_selector() {
        fn find_function(
            constants: &rusty_js_bytecode::ConstantsPool,
            name: &str,
        ) -> Option<rusty_js_bytecode::FunctionProto> {
            for constant in constants.entries() {
                let proto = match constant {
                    rusty_js_bytecode::Constant::Function(proto) => proto.clone(),
                    rusty_js_bytecode::Constant::LazyFunction(lazy) => lazy.proto_result().ok()?,
                    _ => continue,
                };
                if proto.display_name == name {
                    return Some(proto.as_ref().clone());
                }
                if let Some(found) = find_function(&proto.constants, name) {
                    return Some(found);
                }
            }
            None
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/rusty-js-runtime/fixtures/cruftbench/neutral-corpus/programs/fannkuch-redux.js");
        let source = std::fs::read_to_string(&path).expect("read canonical fannkuch source");
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            &source,
            &format!("file://{}", path.display()),
        )
        .expect("compile canonical fannkuch source");
        let mut reversal = find_function(&module.constants, "fannkuch")
            .expect("canonical source materializes fannkuch");
        let post_loop_live_slots = direct_live_in_load_slots_until(
            &reversal.bytecode,
            422,
            reversal.bytecode.len(),
            reversal.locals.len(),
        );

        reversal.bytecode = normalize_outer_slice_bytecode(&reversal.bytecode, 337, 414)
            .expect("canonical emitted reversal slice normalizes")
            .0;
        reversal.bytecode.push(Op::ReturnUndef as u8);
        reversal.display_name = "<fannkuch-reversal@337>".to_string();
        let region = rusty_js_jit::continuation_roles::ContinuationRegion::analyze(
            &reversal.bytecode,
            0,
            reversal.bytecode.len() - 1,
            reversal.locals.len(),
            &post_loop_live_slots,
        )
        .expect("exact emitted reversal slice must retain continuation facts");
        let error = rusty_js_jit::compile_function_osr_with_continuation(&reversal, &region)
            .expect_err("paired writes remain fail-closed before the RMW transaction tier");
        assert!(error.contains("OSR RMW not resume-eligible"));
    }

    #[test]
    fn osr_loop_region_rejects_out_of_bounds_site() {
        let (bc, _) = make_jump_bytecode(-5);
        assert_eq!(
            compute_loop_region(&bc, 100),
            None,
            "out-of-bounds site_pc must return None"
        );
    }

    #[test]
    fn osr_loop_region_rejects_negative_entry_pc() {
        let (bc, site_pc) = make_jump_bytecode(-100);
        assert_eq!(
            compute_loop_region(&bc, site_pc),
            None,
            "negative entry_pc must return None"
        );
    }

    #[test]
    fn osr_loop_region_rejects_zero_displacement() {
        let (bc, site_pc) = make_jump_bytecode(0);
        assert_eq!(
            compute_loop_region(&bc, site_pc),
            None,
            "zero displacement is not a back-edge"
        );
    }

    #[test]
    fn outer_slice_normalizer_rewrites_source_pcs_to_zero_based_proto() {
        let entry_pc = 17usize;
        let mut bc = vec![0u8; entry_pc];
        op_i32(&mut bc, Op::JumpIfFalse, 10);
        op_i32(&mut bc, Op::PushI32, 1);
        op_i32(&mut bc, Op::Jump, -15);
        let exit_pc = bc.len();

        let (normalized, rewrites) =
            normalize_outer_slice_bytecode(&bc, entry_pc, exit_pc).expect("normalizes");
        assert_eq!(normalized.len(), 15);
        assert_eq!(
            rewrites,
            vec!["17->32=>0->15".to_string(), "27->17=>10->0".to_string()]
        );
        assert_eq!(decode_i32(&normalized, 1), 10);
        assert_eq!(decode_i32(&normalized, 11), -15);
    }

    #[test]
    fn fresh_empty_array_preheader_slots_admits_store_before_entry() {
        let mut bc = Vec::new();
        op_u16(&mut bc, Op::NewArray, 0);
        op_u16(&mut bc, Op::StoreLocal, 2);
        let entry_pc = bc.len();
        op_u16(&mut bc, Op::LoadLocal, 2);

        assert_eq!(fresh_empty_array_preheader_slots(&bc, entry_pc), vec![2]);
    }

    #[test]
    fn fresh_empty_array_preheader_slots_rejects_nonempty_array() {
        let mut bc = Vec::new();
        op_u16(&mut bc, Op::NewArray, 1);
        op_u16(&mut bc, Op::StoreLocal, 2);
        let entry_pc = bc.len();

        assert!(fresh_empty_array_preheader_slots(&bc, entry_pc).is_empty());
    }

    #[test]
    fn fresh_empty_array_preheader_slots_kills_overwrite_before_entry() {
        let mut bc = Vec::new();
        op_u16(&mut bc, Op::NewArray, 0);
        op_u16(&mut bc, Op::StoreLocal, 2);
        op(&mut bc, Op::PushNull);
        op_u16(&mut bc, Op::StoreLocal, 2);
        let entry_pc = bc.len();

        assert!(fresh_empty_array_preheader_slots(&bc, entry_pc).is_empty());
    }

    #[test]
    fn fresh_empty_array_preheader_slots_ignores_post_entry_store() {
        let mut bc = Vec::new();
        op_u16(&mut bc, Op::NewArray, 0);
        op_u16(&mut bc, Op::StoreLocal, 2);
        let entry_pc = bc.len();
        op(&mut bc, Op::PushNull);
        op_u16(&mut bc, Op::StoreLocal, 2);

        assert_eq!(fresh_empty_array_preheader_slots(&bc, entry_pc), vec![2]);
    }

    #[test]
    fn fresh_empty_array_preheader_slots_stops_on_truncated_instruction() {
        let mut bc = Vec::new();
        op_u16(&mut bc, Op::NewArray, 0);
        op_u16(&mut bc, Op::StoreLocal, 2);
        let entry_pc = bc.len() + 1;
        op(&mut bc, Op::NewArray);

        assert_eq!(fresh_empty_array_preheader_slots(&bc, entry_pc), vec![2]);
    }

    #[test]
    fn branch_joined_setindex_entry_stack_payload_keeps_lhs_target_before_entry() {
        let mut bc = Vec::new();
        op_u16(&mut bc, Op::LoadLocal, 1);
        op_u16(&mut bc, Op::LoadLocal, 2);
        op_u16(&mut bc, Op::LoadLocal, 0);
        let jump_pc = bc.len();
        op_i32(&mut bc, Op::JumpIfFalseKeep, 12);
        let pop_pc = bc.len();
        op(&mut bc, Op::Pop);
        let entry_pc = bc.len();
        op_u16(&mut bc, Op::LoadUpvalue, 1);

        assert_eq!(
            branch_joined_setindex_entry_stack_payload(&bc, entry_pc),
            Some(BranchJoinedSetIndexEntryStackPayload {
                receiver_slot: 1,
                index_slot: 2,
                condition_slot: 0,
                jump_pc,
                pop_pc,
                entry_pc,
            })
        );
    }

    #[test]
    fn branch_joined_setindex_entry_stack_payload_accepts_consuming_jump() {
        let mut bc = Vec::new();
        op_u16(&mut bc, Op::LoadLocal, 1);
        op_u16(&mut bc, Op::LoadLocal, 2);
        op_u16(&mut bc, Op::LoadLocal, 0);
        let jump_pc = bc.len();
        op_i32(&mut bc, Op::JumpIfFalse, 12);
        let entry_pc = bc.len();
        op_u16(&mut bc, Op::LoadUpvalue, 1);

        assert_eq!(
            branch_joined_setindex_entry_stack_payload(&bc, entry_pc),
            Some(BranchJoinedSetIndexEntryStackPayload {
                receiver_slot: 1,
                index_slot: 2,
                condition_slot: 0,
                jump_pc,
                pop_pc: jump_pc,
                entry_pc,
            })
        );
    }
}
