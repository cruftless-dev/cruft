
use super::bytecode_utils::post_loop_direct_load_local_slots;
use crate::value::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DeadObjectStorebackElisionFact {
    pub(super) dead_object_storeback_slots: Vec<usize>,
    pub(super) numeric_storeback_slots: Vec<usize>,
}

pub(super) fn dead_object_storeback_elision_fact(
    snapshot: &[Value],
    storeback_slots: &[usize],
    source_bytecode: &[u8],
    source_end_pc: usize,
) -> Option<DeadObjectStorebackElisionFact> {
    if storeback_slots.is_empty() || storeback_slots.windows(2).any(|pair| pair[0] >= pair[1]) {
        return None;
    }
    let post_slice_loads =
        post_loop_direct_load_local_slots(source_bytecode, source_end_pc, snapshot.len());
    let mut dead_object_storeback_slots = Vec::new();
    let mut numeric_storeback_slots = Vec::new();
    for &slot in storeback_slots {
        match snapshot.get(slot)? {
            Value::Object(_) if !post_slice_loads.contains(&slot) => {
                dead_object_storeback_slots.push(slot);
            }
            Value::Object(_) => return None,
            Value::Number(number) if number.is_finite() => numeric_storeback_slots.push(slot),
            _ => return None,
        }
    }
    (!dead_object_storeback_slots.is_empty()).then_some(DeadObjectStorebackElisionFact {
        dead_object_storeback_slots,
        numeric_storeback_slots,
    })
}

#[cfg(test)]
mod tests {
    use super::dead_object_storeback_elision_fact;
    use crate::value::{Object, Value};

    fn bytecode_after_slice(load_slot: Option<u16>) -> Vec<u8> {
        use rusty_js_bytecode::op::Op;
        let mut code = Vec::new();
        if let Some(slot) = load_slot {
            code.push(Op::LoadLocal as u8);
            code.extend_from_slice(&slot.to_le_bytes());
        }
        code.push(Op::ReturnUndef as u8);
        code
    }

    #[test]
    fn elides_only_an_object_storeback_dead_in_the_source_continuation() {
        let mut rt = super::super::Runtime::new();
        let object = rt.alloc_object(Object::new_array());
        let snapshot = vec![
            Value::Number(4.0),
            Value::Object(object),
            Value::Number(9.0),
        ];
        let fact = dead_object_storeback_elision_fact(
            &snapshot,
            &[0, 1, 2],
            &bytecode_after_slice(None),
            0,
        )
        .expect("dead object slot with finite numeric peers must classify");
        assert_eq!(fact.dead_object_storeback_slots, vec![1]);
        assert_eq!(fact.numeric_storeback_slots, vec![0, 2]);
    }

    #[test]
    fn refuses_a_post_slice_observable_object_or_non_numeric_peer() {
        let mut rt = super::super::Runtime::new();
        let object = rt.alloc_object(Object::new_array());
        let snapshot = vec![Value::Number(4.0), Value::Object(object)];
        assert!(dead_object_storeback_elision_fact(
            &snapshot,
            &[0, 1],
            &bytecode_after_slice(Some(1)),
            0,
        )
        .is_none());
        assert!(dead_object_storeback_elision_fact(
            &[Value::Undefined, Value::Object(object)],
            &[0, 1],
            &bytecode_after_slice(None),
            0,
        )
        .is_none());
    }
}
