
use crate::value::Value;

use super::{Runtime, TemporaryValueRootGuard};

pub(super) struct FrameArrayObjectRootCarrier {
    pub(super) slots: Vec<usize>,
    pub(super) object_ids: Vec<rusty_js_gc::ObjectId>,
    _roots: TemporaryValueRootGuard,
}

pub(super) fn frame_array_object_root_carrier(
    rt: &mut Runtime,
    slots: &[usize],
    snapshot: &[Value],
) -> Option<FrameArrayObjectRootCarrier> {
    if slots.is_empty() || slots.windows(2).any(|pair| pair[0] >= pair[1]) {
        return None;
    }
    let mut roots = Vec::with_capacity(slots.len());
    let mut object_ids = Vec::with_capacity(slots.len());
    for &slot in slots {
        let Value::Object(object_id) = snapshot.get(slot)? else {
            return None;
        };
        if rt.heap.get(*object_id).is_none() {
            return None;
        }
        roots.push(Value::Object(*object_id));
        object_ids.push(*object_id);
    }
    let root_guard = rt.push_temporary_value_roots(&roots);
    Some(FrameArrayObjectRootCarrier {
        slots: slots.to_vec(),
        object_ids,
        _roots: root_guard,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_exact_ordered_object_slots_for_the_call_lifetime() {
        let mut rt = Runtime::new();
        let source = rt.alloc_object(crate::value::Object::new_array());
        let destination = rt.alloc_object(crate::value::Object::new_array());
        let snapshot = vec![
            Value::Object(source),
            Value::Number(1.0),
            Value::Object(destination),
        ];
        let roots_before = super::super::frame::TEMP_VALUE_ROOTS.with(|roots| roots.borrow().len());

        let carrier = frame_array_object_root_carrier(&mut rt, &[0, 2], &snapshot)
            .expect("two live object inputs must receive scoped roots");
        assert_eq!(carrier.slots, vec![0, 2]);
        assert_eq!(carrier.object_ids, vec![source, destination]);
        assert_eq!(
            super::super::frame::TEMP_VALUE_ROOTS.with(|roots| roots.borrow().len()),
            roots_before + 2,
        );

        let module = rusty_js_bytecode::compile_module("0;").expect("collection probe module");
        let mut frame = super::super::Frame::new_module(&module);
        rt.request_collect();
        rt.run_frame(&mut frame)
            .expect("rooted collection probe must complete");
        assert!(rt.heap.get(source).is_some());
        assert!(rt.heap.get(destination).is_some());

        drop(carrier);
        assert_eq!(
            super::super::frame::TEMP_VALUE_ROOTS.with(|roots| roots.borrow().len()),
            roots_before,
        );
    }

    #[test]
    fn refuses_unordered_duplicate_or_non_object_slot_contracts() {
        let mut rt = Runtime::new();
        let object = rt.alloc_object(crate::value::Object::new_array());
        let snapshot = vec![Value::Object(object), Value::Number(1.0)];

        assert!(frame_array_object_root_carrier(&mut rt, &[0, 0], &snapshot).is_none());
        assert!(frame_array_object_root_carrier(&mut rt, &[1], &snapshot).is_none());
    }
}
