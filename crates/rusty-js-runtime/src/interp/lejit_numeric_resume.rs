
pub(super) fn numeric_resume_values(
    numeric_slots: &[usize],
    local_values: &[(u16, i64)],
    f64_bitcast_local_slots: &[u16],
    frame_local_count: usize,
) -> Vec<(usize, i64, f64)> {
    numeric_slots
        .iter()
        .copied()
        .filter(|slot| *slot < frame_local_count)
        .filter_map(|slot| {
            let (encoded_slot, raw) = local_values
                .iter()
                .find(|(encoded_slot, _)| usize::from(*encoded_slot) == slot)?;
            let value = if f64_bitcast_local_slots.contains(encoded_slot) {
                f64::from_bits(*raw as u64)
            } else {
                *raw as f64
            };
            Some((slot, *raw, value))
        })
        .collect()
}
