use rusty_js_jit::{CompiledFn, OsrScalarStorebackContract};

pub(crate) fn publish_numeric_scalar_continuation(mut compiled: CompiledFn) -> CompiledFn {
    compiled.runtime_payload_continuation_contract =
        Some(rusty_js_jit::OsrRuntimePayloadContinuationContract {
            payload_slots: compiled.osr_scalar_payload_slots.clone(),
            object_payload_slots: Vec::new(),
            string_payload_slots: Vec::new(),
            runtime_numeric_payload_slots: compiled.osr_scalar_payload_slots.clone(),
            storeback_slots: compiled.osr_storeback_slots.clone(),
        });
    compiled
}

pub(super) fn bounded_numeric_continuation_ready(
    compiled: &CompiledFn,
    contract: &OsrScalarStorebackContract,
    numeric_slots: &[usize],
) -> bool {
    let Some(continuation) = compiled.runtime_payload_continuation_contract.as_ref() else {
        return false;
    };
    bounded_numeric_continuation_candidate_ready(compiled, contract, numeric_slots)
        && continuation.payload_slots == contract.payload_slots
        && continuation.runtime_numeric_payload_slots == numeric_slots
        && continuation.object_payload_slots.is_empty()
        && continuation.storeback_slots == compiled.osr_storeback_slots
}

pub(crate) fn bounded_numeric_continuation_candidate_ready(
    compiled: &CompiledFn,
    contract: &OsrScalarStorebackContract,
    numeric_slots: &[usize],
) -> bool {
    let payload = &contract.payload_slots;
    let storeback = &compiled.osr_storeback_slots;

    !payload.is_empty()
        && payload.windows(2).all(|pair| pair[0] < pair[1])
        && !storeback.is_empty()
        && storeback.windows(2).all(|pair| pair[0] < pair[1])
        && contract.i64_payload_slots.is_empty()
        && contract.object_payload_slots.is_empty()
        && contract.string_payload_slots.is_empty()
        && contract.storeback_suffix_literals.is_empty()
        && numeric_slots == payload
        && compiled.osr_scalar_payload_slots == *payload
        && contract.storeback_slots.as_ref() == Some(storeback)
        && storeback.iter().all(|slot| payload.contains(slot))
        && compiled.func.osr_scalar_arity() == Some(payload.len())
        && compiled.deopt_sites.is_empty()
        && !compiled.osr_resume_mode
}

pub(crate) fn bounded_numeric_continuation_dispatch_ready(compiled: &CompiledFn) -> bool {
    let Some(continuation) = compiled.runtime_payload_continuation_contract.as_ref() else {
        return false;
    };
    let contract = OsrScalarStorebackContract {
        payload_slots: continuation.payload_slots.clone(),
        i64_payload_slots: Vec::new(),
        object_payload_slots: continuation.object_payload_slots.clone(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(continuation.storeback_slots.clone()),
        storeback_suffix_literals: Vec::new(),
    };
    bounded_numeric_continuation_ready(
        compiled,
        &contract,
        &continuation.runtime_numeric_payload_slots,
    )
}
