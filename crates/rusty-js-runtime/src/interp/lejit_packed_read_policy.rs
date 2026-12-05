use rusty_js_jit::CompiledFn;

pub(super) fn ready(compiled: &CompiledFn) -> bool {
    let Some(c) = compiled.runtime_payload_continuation_contract.as_ref() else {
        return false;
    };
    let sorted = |slots: &[usize]| slots.windows(2).all(|w| w[0] < w[1]);
    let trace_enabled = {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| super::runtime_env_truthy("CRUFT_LEJIT_PACKED_READ_POLICY_TRACE"))
    };
    if !trace_enabled {
        return compiled.has_bounded_packed_read_loop_proof()
            && compiled.deopt_sites.is_empty()
            && !compiled.osr_resume_mode
            && c.object_payload_slots.len() == 1
            && !c.runtime_numeric_payload_slots.is_empty()
            && sorted(&c.payload_slots)
            && sorted(&c.runtime_numeric_payload_slots)
            && sorted(&c.storeback_slots)
            && c.payload_slots.len() == c.runtime_numeric_payload_slots.len() + 1
            && c.payload_slots.iter().all(|s| {
                c.object_payload_slots.contains(s) ^ c.runtime_numeric_payload_slots.contains(s)
            })
            && c.payload_slots == compiled.osr_scalar_payload_slots
            && c.storeback_slots == compiled.osr_storeback_slots
            && !c.storeback_slots.is_empty()
            && c.storeback_slots
                .iter()
                .all(|s| c.runtime_numeric_payload_slots.contains(s))
            && compiled.func.osr_scalar_mixed_i64_arity() == Some(c.payload_slots.len())
            && compiled
                .packed_read_all_safe_i64_slots
                .iter()
                .map(|s| usize::from(*s))
                .collect::<Vec<_>>()
                == c.object_payload_slots
            && !compiled
                .packed_read_masked_index_bound_requirements
                .is_empty()
            && !compiled.packed_read_accumulator_range_guards.is_empty()
            && compiled
                .packed_read_masked_index_bound_requirements
                .iter()
                .all(|b| {
                    c.object_payload_slots
                        .contains(&usize::from(b.receiver_slot))
                })
            && compiled
                .packed_read_accumulator_range_guards
                .iter()
                .all(|r| {
                    c.object_payload_slots
                        .contains(&usize::from(r.receiver_slot))
                        && c.runtime_numeric_payload_slots
                            .contains(&usize::from(r.accumulator_slot))
                        && c.runtime_numeric_payload_slots
                            .contains(&usize::from(r.induction_slot))
                });
    }

    let bounded_loop = compiled.has_bounded_packed_read_loop_proof();
    let no_deopt = compiled.deopt_sites.is_empty();
    let no_resume = !compiled.osr_resume_mode;
    let one_object = c.object_payload_slots.len() == 1;
    let numeric_payload = !c.runtime_numeric_payload_slots.is_empty();
    let sorted_payload = sorted(&c.payload_slots);
    let sorted_numeric = sorted(&c.runtime_numeric_payload_slots);
    let sorted_storeback = sorted(&c.storeback_slots);
    let arity_shape = c.payload_slots.len() == c.runtime_numeric_payload_slots.len() + 1;
    let payload_partition = c
        .payload_slots
        .iter()
        .all(|s| c.object_payload_slots.contains(s) ^ c.runtime_numeric_payload_slots.contains(s));
    let payload_matches_scalar = c.payload_slots == compiled.osr_scalar_payload_slots;
    let storeback_matches = c.storeback_slots == compiled.osr_storeback_slots;
    let nonempty_storeback = !c.storeback_slots.is_empty();
    let numeric_storeback = c
        .storeback_slots
        .iter()
        .all(|s| c.runtime_numeric_payload_slots.contains(s));
    let mixed_arity = compiled.func.osr_scalar_mixed_i64_arity() == Some(c.payload_slots.len());
    let all_safe_slots = compiled
        .packed_read_all_safe_i64_slots
        .iter()
        .map(|s| usize::from(*s))
        .collect::<Vec<_>>();
    let receiver_matches_object = all_safe_slots == c.object_payload_slots;
    let masked_requirements = !compiled
        .packed_read_masked_index_bound_requirements
        .is_empty();
    let accumulator_guards = !compiled.packed_read_accumulator_range_guards.is_empty();
    let masked_receivers_match = compiled
        .packed_read_masked_index_bound_requirements
        .iter()
        .all(|b| {
            c.object_payload_slots
                .contains(&usize::from(b.receiver_slot))
        });
    let accumulator_slots_match = compiled
        .packed_read_accumulator_range_guards
        .iter()
        .all(|r| {
            c.object_payload_slots
                .contains(&usize::from(r.receiver_slot))
                && c.runtime_numeric_payload_slots
                    .contains(&usize::from(r.accumulator_slot))
                && c.runtime_numeric_payload_slots
                    .contains(&usize::from(r.induction_slot))
        });
    let ready = bounded_loop
        && no_deopt
        && no_resume
        && one_object
        && numeric_payload
        && sorted_payload
        && sorted_numeric
        && sorted_storeback
        && arity_shape
        && payload_partition
        && payload_matches_scalar
        && storeback_matches
        && nonempty_storeback
        && numeric_storeback
        && mixed_arity
        && receiver_matches_object
        && masked_requirements
        && accumulator_guards
        && masked_receivers_match
        && accumulator_slots_match;

    static ROWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if row <= 32 || row.is_power_of_two() {
        eprintln!(
            "[lejit-packed-read-policy] row={row} ready={ready} payload={:?} objects={:?} numeric={:?} storeback={:?} all_safe={all_safe_slots:?} bounded_loop={bounded_loop} no_deopt={no_deopt} no_resume={no_resume} one_object={one_object} numeric_payload={numeric_payload} sorted_payload={sorted_payload} sorted_numeric={sorted_numeric} sorted_storeback={sorted_storeback} arity_shape={arity_shape} payload_partition={payload_partition} payload_matches_scalar={payload_matches_scalar} storeback_matches={storeback_matches} nonempty_storeback={nonempty_storeback} numeric_storeback={numeric_storeback} mixed_arity={mixed_arity} receiver_matches_object={receiver_matches_object} masked_requirements={masked_requirements} accumulator_guards={accumulator_guards} masked_receivers_match={masked_receivers_match} accumulator_slots_match={accumulator_slots_match}",
            c.payload_slots,
            c.object_payload_slots,
            c.runtime_numeric_payload_slots,
            c.storeback_slots,
        );
    }

    ready
}
