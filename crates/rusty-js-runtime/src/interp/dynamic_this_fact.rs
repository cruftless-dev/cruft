
use rusty_js_bytecode::op::{op_from_byte, Op};
use std::cell::RefCell;

const SLOTS: usize = 16;
const MAX_BYTES: usize = 4096;

#[derive(Default)]
struct Entry {
    bytes: Vec<u8>,
    value: bool,
}

#[derive(Default)]
pub(super) struct Cache {
    entries: [Entry; SLOTS],
}

pub(super) fn scan(bytes: &[u8]) -> bool {
    let mut pc = 0;
    while pc < bytes.len() {
        let Some(op) = op_from_byte(bytes[pc]) else {
            break;
        };
        if matches!(op, Op::PushThis | Op::PushThisRaw) {
            return true;
        }
        pc += 1 + op.operand_size();
    }
    false
}

impl Cache {
    pub(super) fn lookup(&mut self, bytes: &[u8]) -> (bool, bool) {
        if bytes.len() > MAX_BYTES {
            return (scan(bytes), false);
        }
        let slot = (bytes.as_ptr() as usize >> 4) % SLOTS;
        let entry = &mut self.entries[slot];
        if entry.bytes == bytes {
            return (entry.value, true);
        }
        let value = scan(bytes);
        entry.bytes = bytes.to_vec();
        entry.value = value;
        (value, false)
    }
}

pub(super) fn reads_dynamic_this(bytes: &[u8]) -> bool {
    thread_local! {
        static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
    }
    CACHE.with(|cache| cache.borrow_mut().lookup(bytes).0)
}
