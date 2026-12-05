
use super::lejit_entry_policy::{
    spectral_row_store_pair_array_facts_for_compiled,
    spectral_row_store_pair_array_facts_match_args, spectral_row_store_pair_array_facts_valid,
    SpectralRowStorePairArrayFacts,
};
use super::Runtime;
use super::RuntimeError;
use crate::value::Value;
use rusty_js_bytecode::compiler::FunctionProto;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpectralRowStorePairPayload {
    pub(super) read_object_payload: i64,
    pub(super) write_object_payload: i64,
    pub(super) read_packed_data: usize,
    pub(super) write_packed_data: usize,
    pub(super) length: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SpectralRowStorePairEntryOutcome {
    Refused,
    Invoked { result: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpectralRowStorePairDispatchOutcome {
    RefusedBeforeEffect,
    Committed,
    ContractViolation,
}

pub(super) fn with_spectral_row_store_pair_roots<T>(
    rt: &mut Runtime,
    args: &[Value],
    read_object_param_slot: u16,
    write_object_param_slot: u16,
    facts: SpectralRowStorePairArrayFacts,
    consume: impl FnOnce(&mut Runtime, SpectralRowStorePairPayload) -> T,
) -> Option<T> {
    if !spectral_row_store_pair_array_facts_valid(rt, facts)
        || !spectral_row_store_pair_array_facts_match_args(
            facts,
            args,
            read_object_param_slot,
            write_object_param_slot,
        )
    {
        return None;
    }
    let root_values = [
        args.get(usize::from(read_object_param_slot))?.clone(),
        args.get(usize::from(write_object_param_slot))?.clone(),
    ];
    let (read_packed_data, write_packed_data) = {
        let read = rt.heap.get(facts.read.receiver())?;
        let write = rt.heap.get(facts.write.receiver())?;
        if !read.array_dense
            || !read.array_packed
            || !write.array_dense
            || !write.array_packed
            || read.dense_doubles.len() != facts.read.len()
            || write.dense_doubles.len() != facts.write.len()
        {
            return None;
        }
        (
            read.dense_doubles.as_ptr() as usize,
            write.dense_doubles.as_ptr() as usize,
        )
    };
    let payload = SpectralRowStorePairPayload {
        read_object_payload: i64::from(facts.read.receiver().0),
        write_object_payload: i64::from(facts.write.receiver().0),
        read_packed_data,
        write_packed_data,
        length: facts.read.len(),
    };
    let roots = rt.push_borrowed_value_roots(&root_values);
    let result = consume(rt, payload);
    drop(roots);
    Some(result)
}

pub(super) fn invoke_spectral_row_store_pair_entry(
    rt: &mut Runtime,
    entry: &rusty_js_jit::JitFn,
    args: &[Value],
    read_object_param_slot: u16,
    write_object_param_slot: u16,
    facts: SpectralRowStorePairArrayFacts,
) -> SpectralRowStorePairEntryOutcome {
    let trace = std::env::var_os("CRUFT_LEJIT_SPECTRAL_PAIR_ENTRY_TRACE").is_some();
    let outcome = with_spectral_row_store_pair_roots(
        rt,
        args,
        read_object_param_slot,
        write_object_param_slot,
        facts,
        |_, payload| {
            entry
                .call_spectral_row_store_pair_payload(
                    payload.read_object_payload,
                    payload.write_object_payload,
                    payload.read_packed_data as i64,
                    payload.write_packed_data as i64,
                    payload.length as i64,
                )
                .map(|result| SpectralRowStorePairEntryOutcome::Invoked { result })
                .unwrap_or(SpectralRowStorePairEntryOutcome::Refused)
        },
    )
    .unwrap_or(SpectralRowStorePairEntryOutcome::Refused);
    if trace {
        let disposition = match outcome {
            SpectralRowStorePairEntryOutcome::Invoked { result } if result == 1.0 => "committed",
            SpectralRowStorePairEntryOutcome::Invoked { .. } => "noncommit-token",
            SpectralRowStorePairEntryOutcome::Refused => "refused",
        };
        eprintln!(
            "[lejit-spectral-pair-entry] disposition={disposition} read_slot={read_object_param_slot} write_slot={write_object_param_slot} common_length={}",
            facts.read.len()
        );
    }
    outcome
}

pub(super) fn compile_and_invoke_spectral_row_store_pair_entry(
    rt: &mut Runtime,
    proto: &FunctionProto,
    args: &[Value],
    direct_call_leafs: &[rusty_js_jit::DirectCallLeafSpec],
    stable_callee_preloads: &[rusty_js_jit::StableCalleePreloadSpec],
) -> SpectralRowStorePairDispatchOutcome {
    let trace = std::env::var_os("CRUFT_LEJIT_SPECTRAL_PAIR_ENTRY_TRACE").is_some();
    let compiled = match rusty_js_jit::compile_spectral_row_store_pair_entry(
        proto,
        direct_call_leafs,
        stable_callee_preloads,
    ) {
        Ok(compiled) => compiled,
        Err(reason) => {
            if trace {
                eprintln!(
                    "[lejit-spectral-pair-entry-compile] status=refused name={} reason={reason}",
                    proto.display_name
                );
            }
            return SpectralRowStorePairDispatchOutcome::RefusedBeforeEffect;
        }
    };
    let Some(request) = compiled.spectral_row_store_entry_request else {
        if trace {
            eprintln!("[lejit-spectral-pair-entry-request] status=refused name={} reason=missing-published-request", proto.display_name);
        }
        return SpectralRowStorePairDispatchOutcome::RefusedBeforeEffect;
    };
    let Some(facts) = spectral_row_store_pair_array_facts_for_compiled(rt, &compiled, args) else {
        if trace {
            eprintln!("[lejit-spectral-pair-entry-facts] status=refused name={} reason=pair-facts-unavailable", proto.display_name);
        }
        return SpectralRowStorePairDispatchOutcome::RefusedBeforeEffect;
    };
    match invoke_spectral_row_store_pair_entry(
        rt,
        &compiled.func,
        args,
        request.read_object_param_slot,
        request.write_object_param_slot,
        facts,
    ) {
        SpectralRowStorePairEntryOutcome::Refused => {
            SpectralRowStorePairDispatchOutcome::RefusedBeforeEffect
        }
        SpectralRowStorePairEntryOutcome::Invoked { result } if result == 0.0 => {
            SpectralRowStorePairDispatchOutcome::RefusedBeforeEffect
        }
        SpectralRowStorePairEntryOutcome::Invoked { result } if result == 1.0 => {
            SpectralRowStorePairDispatchOutcome::Committed
        }
        SpectralRowStorePairEntryOutcome::Invoked { .. } => {
            SpectralRowStorePairDispatchOutcome::ContractViolation
        }
    }
}

impl Runtime {

    pub(super) fn try_lejit_spectral_row_store_pair_entry_probe(
        &mut self,
        callee: &Value,
        args: &[Value],
    ) -> Option<Result<Value, RuntimeError>> {
        if std::env::var_os("CRUFT_LEJIT_SPECTRAL_PAIR_ENTRY_EXECUTE_PROBE").is_none()
            || self.pending_new_target.is_some()
            || args.len() != 2
            || !self.jit_entry_allowed_during_gc()
        {
            return None;
        }
        let Value::Object(callee_id) = callee else {
            return None;
        };
        let (proto, stable_preloads) = {
            let callee_object = self.obj(*callee_id);
            let crate::value::InternalKind::Closure(closure) = &callee_object.internal_kind else {
                return None;
            };
            if closure.is_arrow
                || closure.proto.is_class_constructor
                || closure.proto.is_async
                || closure.proto.is_generator
                || closure.jit_disabled.get()
            {
                return None;
            }
            let probe =
                super::lejit_entry_policy::entry_stable_preload_probe_for_closure(self, closure)?;

            (probe.proto.clone(), probe)
        };
        let direct_call_leafs =
            super::lejit_direct_call_helpers::entry_stable_preload_direct_call_leaf_specs(
                self,
                &stable_preloads,
                args,
            );
        let outcome = compile_and_invoke_spectral_row_store_pair_entry(
            self,
            &proto,
            args,
            &direct_call_leafs,
            &stable_preloads.stable_callee_preloads,
        );
        if std::env::var_os("CRUFT_LEJIT_SPECTRAL_PAIR_ENTRY_TRACE").is_some() {
            eprintln!(
                "[lejit-spectral-pair-entry-probe] name={} direct_leafs={} stable_callees={} outcome={outcome:?}",
                proto.display_name,
                direct_call_leafs.len(),
                stable_preloads.stable_callee_preloads.len(),
            );
        }
        match outcome {
            SpectralRowStorePairDispatchOutcome::RefusedBeforeEffect => None,
            SpectralRowStorePairDispatchOutcome::Committed => Some(Ok(Value::Undefined)),
            SpectralRowStorePairDispatchOutcome::ContractViolation => {
                Some(Err(RuntimeError::Unimplemented(
                    "LeJIT spectral pair entry produced an invalid completion token".into(),
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::lejit_entry_policy::spectral_row_store_pair_array_facts;
    use super::*;

    fn numeric_array(rt: &mut Runtime, values: &[f64]) -> rusty_js_gc::ObjectId {
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.dense_elements = values.iter().copied().map(Value::Number).collect();
        array.dense_doubles = values.to_vec();
        rt.alloc_object(array)
    }

    extern "C" fn pair_payload_entry(
        read_object: i64,
        write_object: i64,
        read_data: i64,
        write_data: i64,
        length: i64,
    ) -> f64 {
        (read_object + write_object + read_data + write_data + length) as f64
    }

    extern "C" fn generic_object_pair_entry(_: i64, _: i64) -> f64 {
        0.0
    }

    #[test]
    fn bridge_roots_exact_pair_only_for_current_matching_arguments() {
        let mut rt = Runtime::new();
        let read = numeric_array(&mut rt, &[1.0, 2.0]);
        let write = numeric_array(&mut rt, &[0.0, 0.0]);
        let args = [Value::Object(read), Value::Object(write)];
        let facts = spectral_row_store_pair_array_facts(&rt, &args, 0, 1).expect("pair facts");

        let payload =
            with_spectral_row_store_pair_roots(&mut rt, &args, 0, 1, facts, |_, payload| payload)
                .expect("current matching pair should root");
        assert_eq!(payload.read_object_payload, i64::from(read.0));
        assert_eq!(payload.write_object_payload, i64::from(write.0));
        assert_ne!(payload.read_packed_data, 0);
        assert_ne!(payload.write_packed_data, 0);
        assert_eq!(payload.length, 2);

        let other = numeric_array(&mut rt, &[0.0, 0.0]);
        assert!(with_spectral_row_store_pair_roots(
            &mut rt,
            &[Value::Object(read), Value::Object(other)],
            0,
            1,
            facts,
            |_, _| (),
        )
        .is_none());
    }

    #[test]
    fn typed_entry_invokes_only_with_a_live_pair_lease() {
        let mut rt = Runtime::new();
        let read = numeric_array(&mut rt, &[1.0, 2.0]);
        let write = numeric_array(&mut rt, &[0.0, 0.0]);
        let args = [Value::Object(read), Value::Object(write)];
        let facts = spectral_row_store_pair_array_facts(&rt, &args, 0, 1).expect("pair facts");
        let entry = rusty_js_jit::JitFn::SpectralRowStorePairPayload(pair_payload_entry);

        assert!(matches!(
            invoke_spectral_row_store_pair_entry(&mut rt, &entry, &args, 0, 1, facts),
            SpectralRowStorePairEntryOutcome::Invoked { .. }
        ));

        let generic = rusty_js_jit::JitFn::Arity2ObjectPair(generic_object_pair_entry);
        assert_eq!(
            invoke_spectral_row_store_pair_entry(&mut rt, &generic, &args, 0, 1, facts),
            SpectralRowStorePairEntryOutcome::Refused
        );
    }
}
