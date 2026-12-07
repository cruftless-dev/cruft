
use rusty_js_bytecode::op::op_from_byte;
use std::cell::RefCell;

const SLOTS: usize = 16;
const MAX_BYTES: usize = 4096;

#[derive(Default)]
struct Entry {
    bytes: Vec<u8>,
    start: usize,
    end: usize,
    pcs: Vec<usize>,
}

#[derive(Default)]
pub(super) struct Cache {
    entries: [Entry; SLOTS],
}

pub(super) fn scan(bytes: &[u8], start: usize, end: usize) -> Vec<usize> {
    let mut pcs = Vec::new();
    let mut pc = start.min(bytes.len());
    while pc < end.min(bytes.len()) {
        let Some(op) = op_from_byte(bytes[pc]) else {
            break;
        };
        let next = pc + 1 + op.operand_size();
        if next > bytes.len() {
            break;
        }
        pcs.push(pc);
        pc = next;
    }
    pcs
}

impl Cache {
    pub(super) fn lookup(&mut self, bytes: &[u8], start: usize, end: usize) -> (Vec<usize>, bool) {
        if bytes.len() > MAX_BYTES {
            return (scan(bytes, start, end), false);
        }

        let slot = ((bytes.as_ptr() as usize >> 4) ^ start ^ end) % SLOTS;
        let entry = &mut self.entries[slot];
        if entry.start == start && entry.end == end && entry.bytes == bytes {
            return (entry.pcs.clone(), true);
        }
        let pcs = scan(bytes, start, end);
        *entry = Entry {
            bytes: bytes.to_vec(),
            start,
            end,
            pcs: pcs.clone(),
        };
        (pcs, false)
    }
}

pub(super) fn instruction_pcs(bytes: &[u8], start: usize, end: usize) -> Vec<usize> {
    thread_local! {
        static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
    }
    CACHE.with(|cache| cache.borrow_mut().lookup(bytes, start, end).0)
}

#[cfg(test)]
mod tests {
    use super::super::runtime_ic_bytecode_hash;
    use super::{scan, Cache};
    use rusty_js_bytecode::op::{encode_op, Op};

    #[test]
    fn cache_validates_bytes_and_range_before_reuse() {
        let mut bytes = Vec::new();
        encode_op(&mut bytes, Op::PushI32);
        bytes.extend_from_slice(&1_i32.to_le_bytes());
        encode_op(&mut bytes, Op::ReturnUndef);
        let len = bytes.len();
        let mut cache = Cache::default();

        let (first, hit) = cache.lookup(&bytes, 0, len);
        assert!(!hit);
        assert_eq!(first, scan(&bytes, 0, len));
        assert!(cache.lookup(&bytes, 0, len).1);

        bytes[1] = 2;
        let (changed, hit) = cache.lookup(&bytes, 0, len);
        assert!(!hit);
        assert_eq!(changed, scan(&bytes, 0, len));
        assert!(cache.lookup(&bytes, 0, len).1);

        let (short, _) = cache.lookup(&bytes, 5, len);
        assert_eq!(short, scan(&bytes, 5, len));
        assert_ne!(short, changed);
    }

    #[test]
    fn cache_revalidates_same_width_array_length_rewrite_and_deopt() {
        let mut bytes = Vec::new();
        encode_op(&mut bytes, Op::GetProp);
        bytes.extend_from_slice(&7_u16.to_le_bytes());
        encode_op(&mut bytes, Op::ReturnUndef);
        let len = bytes.len();
        let ptr = bytes.as_ptr();
        let mut cache = Cache::default();

        let (original, hit) = cache.lookup(&bytes, 0, len);
        assert!(!hit);
        assert!(cache.lookup(&bytes, 0, len).1);

        bytes[0] = Op::GetArrayLengthDirect as u8;
        assert_eq!(bytes.as_ptr(), ptr);
        assert_eq!(&bytes[1..3], &7_u16.to_le_bytes());
        let (specialized, hit) = cache.lookup(&bytes, 0, len);
        assert!(!hit);
        assert_eq!(specialized, original);
        assert!(cache.lookup(&bytes, 0, len).1);

        bytes[0] = Op::GetProp as u8;
        assert_eq!(bytes.as_ptr(), ptr);
        let (deoptimized, hit) = cache.lookup(&bytes, 0, len);
        assert!(!hit);
        assert_eq!(deoptimized, original);
        assert!(cache.lookup(&bytes, 0, len).1);
    }

    #[test]
    fn colliding_ranges_evict_without_reusing_wrong_boundaries() {
        let mut bytes = Vec::new();
        for _ in 0..24 {
            encode_op(&mut bytes, Op::ReturnUndef);
        }
        let mut cache = Cache::default();
        let a = (0, 16);
        let b = (1, 17);
        assert_eq!((a.0 ^ a.1) % 16, (b.0 ^ b.1) % 16);
        assert_eq!(
            cache.lookup(&bytes, a.0, a.1),
            (scan(&bytes, a.0, a.1), false)
        );
        assert!(cache.lookup(&bytes, a.0, a.1).1);
        assert_eq!(
            cache.lookup(&bytes, b.0, b.1),
            (scan(&bytes, b.0, b.1), false)
        );
        assert_eq!(
            cache.lookup(&bytes, a.0, a.1),
            (scan(&bytes, a.0, a.1), false)
        );
    }

    #[test]
    fn hash_tracks_prefix_length_and_changed_bytes() {
        let mut bytes = [1_u8, 2, 3, 4];
        let prefix = &bytes[..2];
        assert_eq!(prefix.as_ptr(), bytes.as_ptr());
        assert_ne!(
            runtime_ic_bytecode_hash(prefix),
            runtime_ic_bytecode_hash(&bytes)
        );
        let original = runtime_ic_bytecode_hash(&bytes);
        bytes[1] = 9;
        assert_ne!(original, runtime_ic_bytecode_hash(&bytes));
    }
}
