
use super::{
    push_unique_sorted, BranchJoinedSetIndexEntryPayload, BranchJoinedSetIndexEntryPayloadSpec,
    DirectCallLeaf, Origin, OsrLiveInNumericConst,
};

thread_local! {

    static STRING_SLOT_HINT: std::cell::RefCell<Vec<u16>> = const { std::cell::RefCell::new(Vec::new()) };
    static DIRECT_CALL_STRING_RETURN_SLOT_HINT: std::cell::RefCell<Vec<(u16, u8)>> = const { std::cell::RefCell::new(Vec::new()) };
    static PREHEADER_FRESH_ARRAY_SLOT_HINT: std::cell::RefCell<Vec<u16>> = const { std::cell::RefCell::new(Vec::new()) };
    static OSR_LIVEIN_NUMERIC_CONST_HINT: std::cell::RefCell<Vec<OsrLiveInNumericConst>> = const { std::cell::RefCell::new(Vec::new()) };
    static BRANCH_JOINED_SETINDEX_ENTRY_PAYLOAD_HINT: std::cell::RefCell<Vec<BranchJoinedSetIndexEntryPayloadSpec>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn set_string_slot_hint(slots: &[u16]) {
    STRING_SLOT_HINT.with(|h| {
        let mut h = h.borrow_mut();
        h.clear();
        h.extend_from_slice(slots);
    });
}

pub fn clear_string_slot_hint() {
    STRING_SLOT_HINT.with(|h| h.borrow_mut().clear());
}

pub(super) fn string_slot_hint_contains(slot: u16) -> bool {
    STRING_SLOT_HINT.with(|h| h.borrow().contains(&slot))
}

pub(super) fn string_slot_hint_snapshot() -> Vec<u16> {
    STRING_SLOT_HINT.with(|h| h.borrow().clone())
}

pub(super) fn with_additional_string_slot_hints<R>(slots: &[u16], f: impl FnOnce() -> R) -> R {
    if slots.is_empty() {
        return f();
    }
    STRING_SLOT_HINT.with(|h| {
        let previous = h.borrow().clone();
        {
            let mut merged = previous.clone();
            for &slot in slots {
                push_unique_sorted(&mut merged, slot);
            }
            *h.borrow_mut() = merged;
        }
        let result = f();
        *h.borrow_mut() = previous;
        result
    })
}

pub(super) fn with_direct_call_string_return_slot_hints<R>(
    hints: &[(u16, u8)],
    f: impl FnOnce() -> R,
) -> R {
    DIRECT_CALL_STRING_RETURN_SLOT_HINT.with(|h| {
        let previous = h.borrow().clone();
        let mut merged = previous.clone();
        merged.extend_from_slice(hints);
        merged.sort_unstable();
        merged.dedup();
        h.replace(merged);
        let result = f();
        h.replace(previous);
        result
    })
}

pub(super) fn direct_call_string_return_slot_hint_contains(callee_slot: u16, arity: u8) -> bool {
    DIRECT_CALL_STRING_RETURN_SLOT_HINT.with(|h| h.borrow().contains(&(callee_slot, arity)))
}

pub(super) fn direct_call_result_origin(callee_slot: u16, arity: u8) -> Origin {
    if direct_call_string_return_slot_hint_contains(callee_slot, arity) {
        Origin::OwnedStringResult
    } else {
        Origin::DirectCallResult { arity, callee_slot }
    }
}

pub(super) fn direct_call_leaf_result_origin(leaf: DirectCallLeaf) -> Origin {
    if leaf == DirectCallLeaf::StringFromCodePoint {
        Origin::OwnedStringResult
    } else {
        Origin::Other
    }
}

pub fn set_preheader_fresh_array_slot_hint(slots: &[u16]) {
    PREHEADER_FRESH_ARRAY_SLOT_HINT.with(|h| {
        let mut h = h.borrow_mut();
        h.clear();
        h.extend_from_slice(slots);
    });
}

pub fn clear_preheader_fresh_array_slot_hint() {
    PREHEADER_FRESH_ARRAY_SLOT_HINT.with(|h| h.borrow_mut().clear());
}

pub(super) fn preheader_fresh_array_slot_hint_contains(slot: u16) -> bool {
    PREHEADER_FRESH_ARRAY_SLOT_HINT.with(|h| h.borrow().contains(&slot))
}

pub fn set_osr_livein_numeric_const_hint(constants: &[OsrLiveInNumericConst]) {
    OSR_LIVEIN_NUMERIC_CONST_HINT.with(|h| {
        let mut h = h.borrow_mut();
        h.clear();
        h.extend_from_slice(constants);
    });
}

pub fn clear_osr_livein_numeric_const_hint() {
    OSR_LIVEIN_NUMERIC_CONST_HINT.with(|h| h.borrow_mut().clear());
}

pub fn with_osr_livein_numeric_const_hint<R>(
    constants: &[OsrLiveInNumericConst],
    f: impl FnOnce() -> R,
) -> R {
    struct Restore(Vec<OsrLiveInNumericConst>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OSR_LIVEIN_NUMERIC_CONST_HINT.with(|h| {
                *h.borrow_mut() = std::mem::take(&mut self.0);
            });
        }
    }
    let _restore = Restore(OSR_LIVEIN_NUMERIC_CONST_HINT.with(|h| h.replace(constants.to_vec())));
    f()
}

pub fn set_branch_joined_setindex_entry_payload_hint(
    specs: &[BranchJoinedSetIndexEntryPayloadSpec],
) {
    BRANCH_JOINED_SETINDEX_ENTRY_PAYLOAD_HINT.with(|h| {
        let mut h = h.borrow_mut();
        h.clear();
        h.extend_from_slice(specs);
    });
}

pub fn clear_branch_joined_setindex_entry_payload_hint() {
    BRANCH_JOINED_SETINDEX_ENTRY_PAYLOAD_HINT.with(|h| h.borrow_mut().clear());
}

pub(super) fn branch_joined_setindex_entry_payload_hint() -> Option<BranchJoinedSetIndexEntryPayload>
{
    BRANCH_JOINED_SETINDEX_ENTRY_PAYLOAD_HINT.with(|h| {
        h.borrow()
            .iter()
            .next()
            .map(|spec| BranchJoinedSetIndexEntryPayload {
                receiver_slot: spec.receiver_slot,
                index_slot: spec.index_slot,
            })
    })
}

pub(super) fn osr_livein_numeric_const_hint(slot: u16) -> Option<f64> {
    OSR_LIVEIN_NUMERIC_CONST_HINT.with(|h| {
        h.borrow()
            .iter()
            .find_map(|entry| (entry.slot == slot).then_some(entry.value))
    })
}

pub(super) fn preheader_fresh_array_slot_hint_snapshot() -> Vec<u16> {
    PREHEADER_FRESH_ARRAY_SLOT_HINT.with(|h| h.borrow().clone())
}
