
pub(crate) fn extend_readonly_object_payloads(
    payload: &mut Vec<usize>,
    local_count: usize,
    is_object: impl Fn(usize) -> bool,
    first_access: impl Fn(usize) -> (Option<usize>, Option<usize>),
) {
    for slot in 0..local_count {
        if !is_object(slot) {
            continue;
        }
        let (read, write) = first_access(slot);
        if read.is_some() && write.is_none() {
            payload.push(slot);
        }
    }
    payload.sort_unstable();
    payload.dedup();
}
