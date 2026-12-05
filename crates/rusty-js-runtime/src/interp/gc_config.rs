pub(super) fn gc_between_jobs_trace_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        std::env::var("CRUFT_GC_BETWEEN_JOBS_TRACE")
            .or_else(|_| std::env::var("CRUFT_PROFILE_GC_BETWEEN_JOBS"))
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub(super) fn trace_gc_between_jobs_begin(collect_requested: bool, active_job_roots: usize) {
    eprintln!(
        "[gc-between-jobs-trace] phase=begin collect_requested={} active_job_roots={}",
        collect_requested, active_job_roots
    );
}

pub(super) fn trace_gc_between_jobs_end(
    elapsed_ms: f64,
    collect_requested: bool,
    active_job_roots: usize,
) {
    eprintln!(
        "[gc-between-jobs-trace] phase=end elapsed_ms={:.3} collect_requested={} active_job_roots={}",
        elapsed_ms, collect_requested, active_job_roots
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn trace_realm_gc_debug_edge(
    owner: usize,
    from: impl std::fmt::Debug,
    from_owner: usize,
    from_kind: &str,
    from_name: &str,
    to: impl std::fmt::Debug,
    to_owner: usize,
    to_kind: &str,
    to_name: &str,
    edge: &str,
) {
    eprintln!(
        "realm_gc_debug owner={} from={:?}/owner{} kind={}{} to={:?}/owner{} kind={}{} edge={}",
        owner, from, from_owner, from_kind, from_name, to, to_owner, to_kind, to_name, edge
    );
}

pub(super) const GC_INCREMENTAL_OWNER_MARK_SLICE_BUDGET: usize = 256;
pub(super) const GC_INCREMENTAL_OWNER_SWEEP_SLICE_BUDGET: usize = 256;

pub(super) const GC_INCREMENTAL_GLOBAL_MARK_SLICE_BUDGET: usize = 8;
pub(super) const GC_INCREMENTAL_GLOBAL_EPHEMERON_SLICE_BUDGET: usize = 256;
pub(super) const GC_INCREMENTAL_GLOBAL_SWEEP_SLICE_BUDGET: usize = 8;

pub(super) const GC_INCREMENTAL_YOUNG_MARK_SLICE_BUDGET: usize = 8;
pub(super) const GC_INCREMENTAL_YOUNG_SWEEP_SLICE_BUDGET: usize = 8;
pub(super) const GC_STRESS_AUTO_COLLECTION_ALLOC_INTERVAL: usize = 512;
