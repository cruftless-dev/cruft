
thread_local! {

    static NATIVE_STACK_FLOOR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn publish_native_stack_bounds(stack_size_bytes: usize) {
    const MAX_RESERVE: usize = 1024 * 1024;
    let reserve = (stack_size_bytes / 8).min(MAX_RESERVE);
    let usable = stack_size_bytes.saturating_sub(reserve);

    let anchor = 0usize;
    let here = &anchor as *const usize as usize;
    NATIVE_STACK_FLOOR.with(|cell| cell.set(here.saturating_sub(usable)));
}

pub const DEFAULT_JS_THREAD_STACK_BYTES: usize = 2 * 1024 * 1024;

#[inline]
pub(super) fn native_stack_exhausted() -> bool {
    let floor = NATIVE_STACK_FLOOR.with(|cell| cell.get());
    if floor == 0 {
        return false;
    }
    let probe = 0usize;
    (&probe as *const usize as usize) <= floor
}
