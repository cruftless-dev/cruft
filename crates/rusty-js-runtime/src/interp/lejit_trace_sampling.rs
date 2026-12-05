
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) fn lejit_cached_refusal_trace_sampled(counter: &'static AtomicU64) -> bool {
    let row = counter.fetch_add(1, Ordering::Relaxed) + 1;
    row <= 8 || row.is_power_of_two() || row % 4096 == 0
}
