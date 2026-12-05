
use rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap;

#[derive(Debug)]
pub(super) enum StackValue {
    Number(f64),
    Object(u32),
}

pub(super) fn decode(
    map: &ObjectFieldRmwDeoptDomainMap,
    raw: &[(u16, i64)],
) -> Option<Vec<StackValue>> {
    if !map.ready_for_mixed_domain_frame_snapshot || !map.owned_string_stack_indices.is_empty() {
        return None;
    }
    let mut classified = std::collections::HashSet::new();
    for &index in map
        .object_stack_indices
        .iter()
        .chain(&map.f64_bits_stack_indices)
    {
        if usize::from(index) >= raw.len() || !classified.insert(index) {
            return None;
        }
    }
    raw.iter()
        .enumerate()
        .map(|(index, &(slot, bits))| {
            if usize::from(slot) != index {
                return None;
            }
            let index = u8::try_from(index).ok()?;
            Some(if map.object_stack_indices.contains(&index) {
                StackValue::Object(u32::try_from(bits).ok()?)
            } else if map.f64_bits_stack_indices.contains(&index) {
                StackValue::Number(f64::from_bits(bits as u64))
            } else {
                StackValue::Number(bits as f64)
            })
        })
        .collect()
}
