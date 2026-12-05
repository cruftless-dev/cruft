
use rusty_js_bytecode::op::{op_from_byte, Op};
use std::cell::RefCell;
#[derive(Default)]
struct Entry {
    bytes: Vec<u8>,
    value: bool,
}
#[derive(Default)]
pub(super) struct Cache {
    entries: [Entry; 16],
}
pub(super) fn scan(bc: &[u8]) -> bool {
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            break;
        };
        let operand_end = pc + 1 + op.operand_size();
        if operand_end > bc.len() {
            break;
        }
        if matches!(
            op,
            Op::Call
                | Op::CallMethod
                | Op::CallMethodIcCached
                | Op::TailCall
                | Op::TailCallMethod
                | Op::New
        ) {
            let pop_scan_end = operand_end
                .saturating_add(2)
                .min(bc.len().saturating_sub(1));
            if pc + 1 <= pop_scan_end
                && (pc + 1..=pop_scan_end)
                    .any(|candidate_pc| matches!(op_from_byte(bc[candidate_pc]), Some(Op::Pop)))
            {
                return true;
            }
        }
        pc = operand_end;
    }
    false
}
impl Cache {
    pub(super) fn lookup(&mut self, bc: &[u8]) -> (bool, bool) {
        if bc.len() > 4096 {
            return (scan(bc), false);
        }
        let entry = &mut self.entries[(bc.as_ptr() as usize >> 4) % 16];
        if entry.bytes == bc {
            return (entry.value, true);
        }
        let value = scan(bc);
        entry.bytes = bc.to_vec();
        entry.value = value;
        (value, false)
    }
}
pub(super) fn has_call_result_pop(bc: &[u8]) -> bool {
    thread_local! { static CACHE: RefCell<Cache> = RefCell::new(Cache::default()); }
    CACHE.with(|cache| cache.borrow_mut().lookup(bc).0)
}
