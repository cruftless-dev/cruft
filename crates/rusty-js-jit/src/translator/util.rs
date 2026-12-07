pub(super) fn push_unique_sorted(v: &mut Vec<u16>, slot: u16) {
    if !v.contains(&slot) {
        v.push(slot);
        v.sort_unstable();
    }
}
