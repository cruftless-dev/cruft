use super::runtime_env::runtime_env_truthy;
use super::Runtime;
use std::sync::atomic::{AtomicU64, Ordering};

const NEGATIVE_COST_THRESHOLD: u16 = 32;
static FILTERED_TRACE_ROWS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
pub(super) struct CallProbeNegativeCostPolicy {
    enabled: bool,
    pre_root_enabled: bool,
    post_root_enabled: bool,
    trace: bool,
}

impl CallProbeNegativeCostPolicy {
    pub(super) fn read() -> Self {
        let enabled = runtime_env_truthy("CRUFT_LEJIT_CALL_PROBE_NEGATIVE_COST_FILTER");
        let pre_root_only =
            runtime_env_truthy("CRUFT_LEJIT_CALL_PROBE_NEGATIVE_COST_FILTER_PRE_ROOT_ONLY");
        let post_root_only =
            runtime_env_truthy("CRUFT_LEJIT_CALL_PROBE_NEGATIVE_COST_FILTER_POST_ROOT_ONLY");
        Self {
            enabled,
            pre_root_enabled: enabled && !post_root_only,
            post_root_enabled: enabled && !pre_root_only,
            trace: runtime_env_truthy("CRUFT_LEJIT_CALL_PROBE_NEGATIVE_COST_FILTER_TRACE"),
        }
    }
}

impl Runtime {
    pub(super) fn call_probe_negative_cost_should_filter(
        &self,
        policy: CallProbeNegativeCostPolicy,
        phase: &'static str,
        proto_key: Option<usize>,
        argc: usize,
    ) -> bool {
        if !policy.enabled {
            return false;
        }
        if matches!(phase, "pre-root-shell-skip") && !policy.pre_root_enabled {
            return false;
        }
        if matches!(phase, "post-root-shell-skip") && !policy.post_root_enabled {
            return false;
        }
        let filtered = proto_key.is_some_and(|proto_key| {
            self.call_probe_negative_cost_hits
                .get(&(proto_key, argc))
                .copied()
                .unwrap_or(0)
                == 0
                && self
                    .call_probe_negative_cost_misses
                    .get(&(proto_key, argc))
                    .copied()
                    .unwrap_or(0)
                    >= NEGATIVE_COST_THRESHOLD
        });
        if filtered && policy.trace {
            let trace_row = FILTERED_TRACE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
            if trace_row <= 4 || trace_row.is_power_of_two() {
                let action = match phase {
                    "pre-root-shell-skip" => "skip-miss-only-pre-root-shells",
                    "post-root-shell-skip" => "skip-miss-only-post-root-shells",
                    _ => "skip-miss-only-shells",
                };
                eprintln!(
                    "[lejit-call-probe-negative-cost-filter] row={trace_row} phase={phase} argc={argc} proto_key={proto_key:?} threshold={NEGATIVE_COST_THRESHOLD} action={action} next=P-WEBTOOLING-ACORN-MICRO-CALL-PROBE-NEGATIVE-COST-FILTER-2026-09-10",
                );
            }
        }
        filtered
    }

    pub(super) fn record_call_probe_negative_cost_hit(
        &mut self,
        policy: CallProbeNegativeCostPolicy,
        proto_key: Option<usize>,
        argc: usize,
    ) {
        if !policy.enabled {
            return;
        }
        let Some(proto_key) = proto_key else {
            return;
        };
        let hits = self
            .call_probe_negative_cost_hits
            .entry((proto_key, argc))
            .or_insert(0);
        *hits = (*hits).saturating_add(1);
    }

    pub(super) fn record_call_probe_negative_cost_miss(
        &mut self,
        policy: CallProbeNegativeCostPolicy,
        phase: &'static str,
        proto_key: Option<usize>,
        argc: usize,
    ) {
        if !policy.enabled {
            return;
        }
        let Some(proto_key) = proto_key else {
            return;
        };
        let misses = self
            .call_probe_negative_cost_misses
            .entry((proto_key, argc))
            .or_insert(0);
        *misses = misses.saturating_add(1);
        if policy.trace
            && match phase {
                "pre-root-shell-miss" => {
                    *misses <= 4 || *misses == NEGATIVE_COST_THRESHOLD || misses.is_power_of_two()
                }
                "post-root-shell-miss" => *misses <= NEGATIVE_COST_THRESHOLD + 1,
                _ => false,
            }
        {
            match phase {
                "pre-root-shell-miss" => {
                    eprintln!(
                        "[lejit-call-probe-negative-cost-filter] phase={phase} argc={argc} proto_key={proto_key} misses={} threshold={NEGATIVE_COST_THRESHOLD} action=record-miss next=P-WEBTOOLING-ACORN-MICRO-CALL-PROBE-NEGATIVE-COST-FILTER-2026-09-10",
                        *misses,
                    );
                }
                "post-root-shell-miss" => {
                    eprintln!(
                        "[lejit-call-probe-negative-cost-filter] phase={phase} argc={argc} proto_key={proto_key} misses={} next=P-WEBTOOLING-ACORN-MICRO-CALL-PROBE-NEGATIVE-COST-FILTER-2026-09-10",
                        *misses,
                    );
                }
                _ => {}
            }
        }
    }
}
