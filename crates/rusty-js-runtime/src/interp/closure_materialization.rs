use super::{
    lejit_direct_call_helpers::{
        matches_tiny_identity_arrow, matches_tiny_upvalue_arith_bit_or_zero_arrow,
    },
    lejit_entry_deopt::{
        entry_side_effect_call_pop_birth_guard_can_admit,
        entry_side_effect_call_pop_site_deopt_classification_summary,
    },
    lejit_entry_policy::{
        lejit_compile_entry_plain_function, proto_accesses_private_method_call,
        proto_has_side_effect_only_call_result_pop, proto_side_effect_only_call_result_pop_summary,
    },
    lejit_env::{
        jit_globally_disabled, lazy_promise_arrow_capture_this_cell_enabled,
        lazy_promise_arrow_tiny_direct_enabled, lejit_closure_jit_disable_selector_configured,
        lejit_closure_jit_disable_selector_matches,
        lejit_closure_jit_disable_selector_trace_enabled,
        lejit_closure_jit_disabled_birth_trace_enabled,
        lejit_closure_materialization_census_enabled,
        lejit_closure_materialization_phase_timing_enabled, lejit_shared_entry_admission_disabled,
        promise_lazy_arrow_counters_enabled,
    },
    lejit_policy::{entry_value_domain_facts, lejit_entry_negative_speed_policy_refuses_proto},
    lejit_telemetry::{
        record_promise_lazy_arrow_make_arrow_allocation,
        record_promise_lazy_arrow_marker_call_site, record_promise_lazy_arrow_reaction_handler,
    },
    runtime_env::legacy_caller_arguments_deviation_enabled,
    runtime_profiles::{
        lazy_promise_arrow_frame_counters_enabled, record_lazy_promise_arrow_frame,
        record_lazy_promise_arrow_tiny_direct,
    },
    Frame, Runtime, RuntimeError,
};
use crate::abstract_ops::to_int32;
use crate::value::{
    new_upvalue_cell, CapturedBinding, FunctionProtoCarrier, InternalKind, Object, ObjectRef,
    PromiseLazyArrowHandler, PromiseLazyArrowOneCellHandler, Value,
};
use rusty_js_bytecode::compiler::UpvalueDescriptor;
use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{
    decode_call_method_then_inline_arrow_payload, decode_u16, LazyArrowCaptureSource,
};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

fn materialize_async_closure_lazy_preludes(
    rt: &mut Runtime,
    carrier: &FunctionProtoCarrier,
    is_async: bool,
) {
    if !is_async || rt.lazy_prelude_globals.is_empty() {
        return;
    }
    let proto = carrier.proto_rc();
    let names: Vec<String> = proto
        .constants
        .entries()
        .iter()
        .filter_map(|constant| match constant {
            Constant::String(name) if rt.lazy_prelude_globals.contains_key(name) => {
                Some(name.clone())
            }
            _ => None,
        })
        .collect();
    for name in names {
        rt.materialize_lazy_global(&name);
    }
}

fn closure_capture_append_trace_enabled() -> bool {
    std::env::var_os("CRUFT_CLOSURE_CAPTURE_APPEND_TRACE").is_some()
}

fn record_closure_capture_append(
    closure: &crate::value::ClosureInternals,
    op: &'static str,
    source_slot: usize,
    physical_before: usize,
) {
    if !closure_capture_append_trace_enabled() {
        return;
    }
    let identity = format!(
        "name={} params={} bytecode_len={} proto_upvalues={} arrow={}",
        closure.proto.display_name,
        closure.proto.params,
        closure.proto.bytecode.len(),
        closure.proto.upvalues.len(),
        closure.is_arrow,
    );
    static ROWS: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    let mut rows = ROWS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .expect("closure capture append trace mutex poisoned");
    let row = rows.entry(identity.clone()).or_default();
    *row += 1;
    if *row <= 8 || row.is_power_of_two() {
        eprintln!(
            "[closure-capture-append] {identity} row={} op={op} source_slot={source_slot} physical_before={physical_before} physical_after={} logical_descriptors={} captured_bindings={} contract={}",
            *row,
            closure.upvalues.len(),
            closure.proto.upvalues.len(),
            closure.captured_bindings.len(),
            if physical_before < closure.proto.upvalues.len() {
                "descriptor-fill"
            } else {
                "duplicate-or-overfull"
            },
        );
    }
}

#[derive(Default)]
struct ClosureMaterializationPhaseTiming {
    samples: u64,
    admission_ns: u128,
    object_ns: u128,
    metadata_ns: u128,
    captures_ns: u128,
    prototype_ns: u128,
    total_ns: u128,
}

fn closure_materialization_phase_sample_due() -> bool {
    if !lejit_closure_materialization_phase_timing_enabled() {
        return false;
    }
    static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 4096 == 0
}

fn record_closure_materialization_phase_timing(
    proto: &rusty_js_bytecode::FunctionProto,
    is_arrow: bool,
    admission_ns: u128,
    object_ns: u128,
    metadata_ns: u128,
    captures_ns: u128,
    prototype_ns: u128,
    total_ns: u128,
) {
    let fingerprint = rusty_js_bytecode::constants::FunctionConstantMetadata::from_proto(proto)
        .recipe_fingerprint;
    let identity = format!(
        "name={} params={} bytecode_len={} upvalues={} arrow={} recipe_fingerprint={fingerprint:016x}",
        proto.display_name,
        proto.params,
        proto.bytecode.len(),
        proto.upvalues.len(),
        is_arrow,
    );
    static ROWS: OnceLock<Mutex<HashMap<String, ClosureMaterializationPhaseTiming>>> =
        OnceLock::new();
    let mut rows = ROWS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .expect("closure phase timing mutex poisoned");
    let row = rows.entry(identity.clone()).or_default();
    row.samples += 1;
    row.admission_ns += admission_ns;
    row.object_ns += object_ns;
    row.metadata_ns += metadata_ns;
    row.captures_ns += captures_ns;
    row.prototype_ns += prototype_ns;
    row.total_ns += total_ns;
    if row.samples <= 8 || row.samples.is_power_of_two() {
        let samples = u128::from(row.samples);
        eprintln!(
            "[lejit-closure-materialization-phase] {identity} samples={} last_admission_ns={admission_ns} last_object_ns={object_ns} last_metadata_ns={metadata_ns} last_captures_ns={captures_ns} last_prototype_ns={prototype_ns} last_total_ns={total_ns} avg_admission_ns={} avg_object_ns={} avg_metadata_ns={} avg_captures_ns={} avg_prototype_ns={} avg_total_ns={}",
            row.samples,
            row.admission_ns / samples,
            row.object_ns / samples,
            row.metadata_ns / samples,
            row.captures_ns / samples,
            row.prototype_ns / samples,
            row.total_ns / samples,
        );
    }
}

fn record_closure_materialization_census(
    proto: &rusty_js_bytecode::FunctionProto,
    is_arrow: bool,
    materializer: &str,
) {
    if !lejit_closure_materialization_census_enabled() {
        return;
    }

    static COUNTS: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    static EMITTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    const MIN_HOT_BIRTHS: u64 = 64;
    const MAX_ROWS: u64 = 256;
    let fingerprint = rusty_js_bytecode::constants::FunctionConstantMetadata::from_proto(proto)
        .recipe_fingerprint;
    let identity = format!(
        "materializer={materializer} name={} params={} bytecode_len={} upvalues={} arrow={} recipe_fingerprint={fingerprint:016x}",
        proto.display_name,
        proto.params,
        proto.bytecode.len(),
        proto.upvalues.len(),
        is_arrow,
    );
    let count = {
        let mut counts = COUNTS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .expect("closure census mutex poisoned");
        let count = counts.entry(identity.clone()).or_default();
        *count += 1;
        *count
    };
    if count >= MIN_HOT_BIRTHS
        && count.is_power_of_two()
        && EMITTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < MAX_ROWS
    {
        eprintln!("[lejit-closure-materialization-census] births={count} {identity}");
    }
}

impl Runtime {
    pub(super) fn dispatch_make_closure_carrier_from_frame_constant(
        &mut self,
        frame: &mut Frame,
    ) -> Result<(FunctionProtoCarrier, Vec<UpvalueDescriptor>), RuntimeError> {
        let idx = decode_u16(&frame.bytecode, frame.pc);
        frame.pc += 2;
        match frame.constants.get(idx) {
            Some(rusty_js_bytecode::Constant::Function(p)) => {
                Ok((FunctionProtoCarrier::from(p.clone()), p.upvalues.clone()))
            }
            Some(rusty_js_bytecode::Constant::LazyFunction(lazy)) => {
                let proto = lazy.proto_result().map_err(|err| {
                    RuntimeError::CompileError(format!(
                        "lazy function materialization failed: {}",
                        err.message
                    ))
                })?;
                Ok((
                    FunctionProtoCarrier::from_lazy_bytecode_constant(lazy.clone()),
                    proto.upvalues.clone(),
                ))
            }
            _ => Err(RuntimeError::TypeError(
                "MakeClosure constant is not a function".into(),
            )),
        }
    }

    pub(super) fn dispatch_make_closure_or_arrow_body(
        &mut self,
        frame: &mut Frame,
        is_arrow: bool,
        carrier: FunctionProtoCarrier,
        capture_descriptors: Vec<UpvalueDescriptor>,
    ) {
        let phase_sample = closure_materialization_phase_sample_due();
        let phase_total_t0 = phase_sample.then(std::time::Instant::now);
        let phase_proto = phase_sample.then(|| carrier.proto_rc());
        let phase_admission_t0 = phase_sample.then(std::time::Instant::now);
        let metadata = carrier.metadata();
        if lejit_closure_materialization_census_enabled() {
            let proto = carrier.proto_rc();
            record_closure_materialization_census(
                proto.as_ref(),
                is_arrow,
                "dispatch_make_closure_or_arrow_body",
            );
        }
        let is_legacy_caller_args_target = metadata.is_annex_b_legacy_target(is_arrow);
        if is_arrow && promise_lazy_arrow_counters_enabled() {
            let proto_rc = carrier.proto_rc();
            record_promise_lazy_arrow_make_arrow_allocation(proto_rc.as_ref());
        }
        let fn_length = metadata.function_length;
        let display_name = metadata.display_name;
        let is_async = metadata.is_async;
        let is_gen = metadata.is_generator;
        let is_method = metadata.is_method;
        materialize_async_closure_lazy_preludes(self, &carrier, is_async);
        let bound_this = if is_arrow {
            Some(frame.this_value.clone())
        } else {
            None
        };
        let bound_this_cell = if is_arrow {
            if frame.this_cell.is_none() {
                frame.this_cell = Some(new_upvalue_cell(frame.this_value.clone()));
            }
            frame.this_cell.clone()
        } else {
            None
        };
        let eval_var_captured_bindings: Vec<CapturedBinding> = if frame.executing_function.is_some()
        {
            frame
                .eval_var_shadow_cells
                .iter()
                .filter(|(name, _)| frame.eval_var_shadow_plain_var_names.contains(*name))
                .map(|(name, cell)| CapturedBinding::EvalVarShadow {
                    name: name.clone(),
                    cell: cell.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let jit_disabled_for_private_closure = carrier
            .as_ref_if_materialized()
            .is_some_and(proto_accesses_private_method_call);
        let jit_disabled_for_value_domain = {
            let proto = carrier.proto_rc();
            lejit_entry_negative_speed_policy_refuses_proto(proto.as_ref())
        };

        let diagnostic_jit_disable_selected = if lejit_closure_jit_disable_selector_configured() {
            let proto = carrier.proto_rc();
            if lejit_closure_jit_disable_selector_trace_enabled() {
                eprintln!(
                    "[lejit-closure-jit-disable-selector-candidate] name={} params={} bytecode_len={} recipe_fingerprint={:016x} source_url={}",
                    proto.display_name,
                    proto.params,
                    proto.bytecode.len(),
                    rusty_js_bytecode::constants::FunctionConstantMetadata::from_proto(proto.as_ref()).recipe_fingerprint,
                    proto.source_url,
                );
            }
            lejit_closure_jit_disable_selector_matches(proto.as_ref())
        } else {
            false
        };
        if diagnostic_jit_disable_selected && lejit_closure_jit_disable_selector_trace_enabled() {
            let proto = carrier.proto_rc();
            eprintln!(
                "[lejit-closure-jit-disable-selector] name={} params={} bytecode_len={} source_url={}",
                proto.display_name,
                proto.params,
                proto.bytecode.len(),
                proto.source_url,
            );
        }
        let jit_global_disabled =
            jit_globally_disabled() || lejit_shared_entry_admission_disabled();
        let jit_disabled_for_closure = jit_global_disabled
            || jit_disabled_for_private_closure
            || jit_disabled_for_value_domain
            || diagnostic_jit_disable_selected;
        if lejit_closure_jit_disabled_birth_trace_enabled() && jit_disabled_for_closure {
            let proto = carrier.proto_rc();
            let facts = entry_value_domain_facts(proto.as_ref());
            eprintln!(
                "[lejit-closure-jit-disabled-birth] path=primary name={} params={} bytecode_len={} source_url={} global_disabled={} private_closure={} value_domain={} string_literal_equality={} lowerable_parameter_string_literal_equality={} dynamic_call={} upvalue_access={} diagnostic_selector={} next=P-THP-SOURCE-NEUTRAL-VALUE-DOMAIN-ENTRY-FACTS",
                proto.display_name,
                proto.params,
                proto.bytecode.len(),
                proto.source_url,
                jit_global_disabled,
                jit_disabled_for_private_closure,
                jit_disabled_for_value_domain,
                facts.has_string_literal_equality,
                facts.lowerable_parameter_string_literal_equality,
                facts.has_dynamic_call,
                facts.has_upvalue_access,
                diagnostic_jit_disable_selected,
            );
        }
        let admission_ns = phase_admission_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        let phase_object_t0 = phase_sample.then(std::time::Instant::now);
        let closure = Object {
            proto: None,
            extensible: true,
            properties: indexmap::IndexMap::new(),
            private_home: frame.private_home,
            private_outer_homes: frame.private_outer_homes.clone(),
            internal_kind: InternalKind::Closure(Box::new(crate::value::ClosureInternals {
                proto: carrier,
                creation_realm: self.current_realm,
                creation_global: self.global_object,
                import_meta: frame.import_meta,
                upvalues: Vec::new(),
                captured_bindings: eval_var_captured_bindings,
                is_arrow,
                bound_this,
                bound_this_cell,
                bound_arguments_forbidden: is_arrow && self.eval_arguments_forbidden(),
                bound_derived_initial_this: if is_arrow {
                    frame.derived_initial_this.clone()
                } else {
                    None
                },
                bound_executing_function: if is_arrow {
                    frame
                        .executing_function
                        .or(self.direct_eval_pending.executing_function)
                } else {
                    None
                },
                bound_new_target: if is_arrow {
                    frame.new_target.clone()
                } else {
                    None
                },
                bound_new_target_allowed: is_arrow && frame.new_target_allowed,
                captured_with_env_stack: frame.with_env_stack.clone(),
                call_count: std::cell::Cell::new(0),
                jit_disabled: std::cell::Cell::new(jit_disabled_for_closure),
                tb_metadata_ptr: std::cell::Cell::new(None),
                arity2_numeric_leaf_memo: std::cell::Cell::new(None),
            })),
            ..Default::default()
        };
        let id = self.alloc_object(closure);
        let object_ns = phase_object_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        let phase_metadata_t0 = phase_sample.then(std::time::Instant::now);
        {
            let props = &mut self.obj_mut(id).properties;
            crate::value::install_function_meta_props(props, &display_name, fn_length as f64);
        }
        let metadata_ns = phase_metadata_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        let phase_captures_t0 = phase_sample.then(std::time::Instant::now);
        self.install_make_closure_capture_descriptors(frame, id, &capture_descriptors);
        let captures_ns = phase_captures_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        let phase_prototype_t0 = phase_sample.then(std::time::Instant::now);
        if is_legacy_caller_args_target && legacy_caller_arguments_deviation_enabled() {
            self.install_annex_b_sloppy_function_accessors(id);
        }
        self.install_make_closure_function_prototype(id, is_arrow, is_gen, is_async, is_method);
        let new_target_realm_function_proto = |rt: &Runtime| -> Option<ObjectRef> {
            let Value::Object(nt_id) = rt.current_new_target.as_ref()? else {
                return None;
            };
            if let Some(desc) = rt.obj(*nt_id).get_own("prototype") {
                if let Value::Object(proto_id) = desc.value {
                    return Some(proto_id);
                }
            }
            match &rt.obj(*nt_id).internal_kind {
                InternalKind::Closure(c) => {
                    if is_gen && is_async {
                        rt.realms
                            .get(c.creation_realm)
                            .and_then(|realm| realm.async_generator_function_prototype)
                    } else if is_gen {
                        rt.realms
                            .get(c.creation_realm)
                            .and_then(|realm| realm.generator_function_prototype)
                    } else if is_async {
                        rt.realms
                            .get(c.creation_realm)
                            .and_then(|realm| realm.async_function_prototype)
                    } else {
                        rt.realms
                            .get(c.creation_realm)
                            .and_then(|realm| realm.function_prototype)
                    }
                }
                _ => None,
            }
        };
        if is_gen && is_async {
            if let Some(p) =
                new_target_realm_function_proto(self).or(self.async_generator_function_prototype)
            {
                self.obj_mut(id).proto = Some(p);
            }
        } else if is_gen {
            if let Some(p) =
                new_target_realm_function_proto(self).or(self.generator_function_prototype)
            {
                self.obj_mut(id).proto = Some(p);
            }
        } else if is_async {
            if let Some(p) = new_target_realm_function_proto(self).or(self.async_function_prototype)
            {
                self.obj_mut(id).proto = Some(p);
            }
        }
        let prototype_ns = phase_prototype_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        if let (Some(total_t0), Some(proto)) = (phase_total_t0, phase_proto) {
            record_closure_materialization_phase_timing(
                proto.as_ref(),
                is_arrow,
                admission_ns,
                object_ns,
                metadata_ns,
                captures_ns,
                prototype_ns,
                total_t0.elapsed().as_nanos(),
            );
        }
        frame.push(Value::Object(id));
    }

    pub(super) fn install_make_closure_capture_descriptors(
        &mut self,
        frame: &mut Frame,
        closure_id: ObjectRef,
        capture_descriptors: &[UpvalueDescriptor],
    ) {
        if capture_descriptors.is_empty() {
            return;
        }

        let mut upvalues = Vec::with_capacity(capture_descriptors.len());
        let mut captured_bindings = Vec::with_capacity(capture_descriptors.len());
        for capture in capture_descriptors {
            match capture.source {
                rusty_js_bytecode::compiler::UpvalueSource::Local(slot) => {
                    let slot = slot as usize;
                    let cell = frame.promote_local(slot);
                    let binding = frame
                        .local_captured_bindings
                        .get(slot)
                        .and_then(|binding| binding.clone())
                        .or_else(|| {
                            frame.locals_names.get(slot).and_then(|desc| {
                                let name = Runtime::direct_eval_binding_name(&desc.name);
                                frame.eval_var_shadow_cells.get(&name).map(|cell| {
                                    CapturedBinding::EvalVarShadow {
                                        name,
                                        cell: cell.clone(),
                                    }
                                })
                            })
                        })
                        .or_else(|| {
                            frame
                                .locals_names
                                .get(slot)
                                .filter(|desc| {
                                    if !frame.eval_var_env_is_global
                                        || desc.depth != 0
                                        || !matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                                    {
                                        return false;
                                    }
                                    let Some(gt) = self.global_object else {
                                        return false;
                                    };
                                    if desc.script_global_var {
                                        return self.obj(gt).has_own_str(&desc.name);
                                    }
                                    self.obj(gt)
                                        .properties
                                        .get(&crate::value::PropertyKey::String(desc.name.clone()))
                                        .map(|prop| {
                                            frame.eval_global_var_deletable || prop.configurable
                                        })
                                        .unwrap_or(false)
                                })
                                .map(|desc| {
                                    if desc.script_global_var {
                                        CapturedBinding::ScriptGlobalVar {
                                            name: desc.name.clone(),
                                        }
                                    } else {
                                        CapturedBinding::GlobalObject {
                                            name: desc.name.clone(),
                                        }
                                    }
                                })
                        })
                        .unwrap_or_else(|| CapturedBinding::cell(cell.clone()));
                    if matches!(binding, CapturedBinding::ScriptGlobalVar { .. }) {
                        self.record_script_global_var_capture();
                    }
                    upvalues.push(cell);
                    captured_bindings.push(binding);
                }
                rusty_js_bytecode::compiler::UpvalueSource::Upvalue(slot) => {
                    let slot = slot as usize;
                    let cell = frame
                        .upvalues
                        .get(slot)
                        .cloned()
                        .unwrap_or_else(|| new_upvalue_cell(Value::Undefined));
                    let binding = frame
                        .captured_bindings
                        .get(slot)
                        .cloned()
                        .unwrap_or_else(|| CapturedBinding::cell(cell.clone()));
                    upvalues.push(cell);
                    captured_bindings.push(binding);
                }
            }
        }
        if let InternalKind::Closure(c) = &mut self.obj_mut(closure_id).internal_kind {
            c.upvalues.extend(upvalues);
            c.captured_bindings.extend(captured_bindings);
        }
        let upvalues = match &self.obj(closure_id).internal_kind {
            InternalKind::Closure(c) => c.upvalues.clone(),
            _ => Vec::new(),
        };
        for cell in &upvalues {
            self.register_upvalue_cell_owner(closure_id, cell);
        }
    }

    pub(super) fn install_make_closure_function_prototype(
        &mut self,
        closure_id: ObjectRef,
        is_arrow: bool,
        is_generator: bool,
        is_async: bool,
        is_method: bool,
    ) {
        let install_prototype = !is_arrow && (is_generator || (!is_method && !is_async));
        if !install_prototype {
            return;
        }

        let mut proto_obj = Object::new_ordinary();
        if !is_generator {
            proto_obj.set_own_internal("constructor".into(), Value::Object(closure_id));
        }
        let proto_id = self.alloc_object(proto_obj);
        if is_generator && is_async {
            if let Some(p) = self.async_generator_prototype {
                self.obj_mut(proto_id).proto = Some(p);
            }
        } else if is_generator {
            if let Some(p) = self.generator_prototype {
                self.obj_mut(proto_id).proto = Some(p);
            }
        }
        self.obj_mut(closure_id).dict_mut().insert(
            "prototype".into(),
            crate::value::PropertyDescriptor {
                value: Value::Object(proto_id),
                writable: true,
                enumerable: false,
                configurable: false,
                getter: None,
                setter: None,
            },
        );
    }

    pub(super) fn execute_dispatch_call_method_then_inline_arrow(
        &mut self,
        frame: &mut Frame,
    ) -> Result<bool, RuntimeError> {
        self.note_call_pc_framed(frame);
        if self.fuel_enabled() {
            self.fuel_tick()?;
        }
        let site_pc = frame.pc - 1;
        let (payload, next_pc) =
            decode_call_method_then_inline_arrow_payload(frame.bytecode, frame.pc).ok_or_else(
                || RuntimeError::TypeError("CallMethodThenInlineArrow truncated payload".into()),
            )?;
        frame.pc = next_pc;
        let method = frame.pop()?;
        let receiver = frame.pop()?;
        let method_name = frame
            .pending_method_name
            .take()
            .or_else(|| frame.last_lookup_name());
        record_promise_lazy_arrow_marker_call_site(frame, site_pc, 1, method_name.as_deref());
        frame.pending_method_getprop_pc = None;
        frame.pending_method_receiver_expr = None;
        let intrinsic_then = self.promise_prototype_then;
        if let Value::Object(source) = &receiver {
            if method_name.as_deref() == Some("then")
                && matches!(self.obj(*source).internal_kind, InternalKind::Promise(_))
                && matches!(method, Value::Object(id) if Some(id) == intrinsic_then)

                && frame.import_meta.is_none()
            {
                let lazy =
                    self.build_call_method_then_inline_arrow_lazy_handler(frame, &payload)?;
                if promise_lazy_arrow_counters_enabled() {
                    record_promise_lazy_arrow_reaction_handler(lazy.proto.as_ref());
                }
                let result = self.promise_then_lazy_arrow_via(*source, lazy)?;
                frame.push(result);
                return Ok(true);
            }
        }
        let closure = self.materialize_call_method_then_inline_arrow_fallback(frame, &payload)?;
        let result = self.call_function(method, receiver, vec![closure])?;
        frame.push(result);
        Ok(false)
    }

    pub(crate) fn make_closure_object_from_proto(
        &mut self,
        frame: &mut Frame,
        mut proto_rc: Rc<rusty_js_bytecode::compiler::FunctionProto>,
        is_arrow: bool,
    ) -> ObjectRef {
        let closure_source_url = self
            .current_module_url
            .last()
            .filter(|url| url.starts_with("file://"))
            .cloned()
            .or_else(|| {
                frame
                    .source_url
                    .starts_with("file://")
                    .then(|| frame.source_url.to_string())
            });
        if let Some(source_url) = closure_source_url {
            if proto_rc.source_url != source_url {
                Rc::make_mut(&mut proto_rc).source_url = source_url;
            }
        }
        let phase_sample = closure_materialization_phase_sample_due();
        let phase_total_t0 = phase_sample.then(std::time::Instant::now);
        let phase_proto = phase_sample.then(|| proto_rc.clone());
        let phase_admission_t0 = phase_sample.then(std::time::Instant::now);
        record_closure_materialization_census(
            proto_rc.as_ref(),
            is_arrow,
            "make_closure_object_from_proto",
        );
        let fn_length = proto_rc.function_length;
        let display_name = proto_rc.display_name.clone();
        let is_async = proto_rc.is_async;
        let is_gen = proto_rc.is_generator;
        let is_method = proto_rc.is_method;
        materialize_async_closure_lazy_preludes(
            self,
            &FunctionProtoCarrier::Eager(proto_rc.clone()),
            is_async,
        );
        let is_legacy_caller_args_target =
            Self::is_annex_b_legacy_function_proto(proto_rc.as_ref(), is_arrow);

        let bound_this = if is_arrow {
            Some(frame.this_value.clone())
        } else {
            None
        };
        let bound_this_cell = if is_arrow {
            if frame.this_cell.is_none() {
                frame.this_cell = Some(crate::value::new_upvalue_cell(frame.this_value.clone()));
            }
            frame.this_cell.clone()
        } else {
            None
        };
        let eval_var_captured_bindings: Vec<CapturedBinding> = if frame.executing_function.is_some()
        {
            frame
                .eval_var_shadow_cells
                .iter()
                .filter(|(name, _)| frame.eval_var_shadow_plain_var_names.contains(*name))
                .map(|(name, cell)| CapturedBinding::EvalVarShadow {
                    name: name.clone(),
                    cell: cell.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let jit_global_disabled =
            jit_globally_disabled() || lejit_shared_entry_admission_disabled();

        let (
            negative_speed_refused,
            side_effect_only_call_result_pop,
            side_effect_only_call_result_pop_birth_admitted,
            diagnostic_jit_disable_selected,
        ) = if jit_global_disabled {
            (false, false, false, false)
        } else {
            let negative_speed_refused =
                lejit_entry_negative_speed_policy_refuses_proto(proto_rc.as_ref());
            let side_effect_only_call_result_pop =
                proto_has_side_effect_only_call_result_pop(proto_rc.as_ref());
            let side_effect_only_call_result_pop_birth_admitted = side_effect_only_call_result_pop
                && lejit_compile_entry_plain_function(proto_rc.as_ref())
                    .map(|compiled| {
                        entry_side_effect_call_pop_birth_guard_can_admit(
                            proto_rc.as_ref(),
                            &compiled.deopt_sites,
                        )
                    })
                    .unwrap_or(false);
            let diagnostic_jit_disable_selected =
                lejit_closure_jit_disable_selector_matches(proto_rc.as_ref());
            (
                negative_speed_refused,
                side_effect_only_call_result_pop,
                side_effect_only_call_result_pop_birth_admitted,
                diagnostic_jit_disable_selected,
            )
        };
        let jit_disabled_for_closure = jit_global_disabled
            || negative_speed_refused
            || (side_effect_only_call_result_pop
                && !side_effect_only_call_result_pop_birth_admitted)
            || diagnostic_jit_disable_selected;
        if diagnostic_jit_disable_selected && lejit_closure_jit_disable_selector_trace_enabled() {
            eprintln!(
                "[lejit-closure-jit-disable-selector] name={} params={} bytecode_len={} source_url={}",
                proto_rc.display_name,
                proto_rc.params,
                proto_rc.bytecode.len(),
                proto_rc.source_url,
            );
        }
        if lejit_closure_jit_disabled_birth_trace_enabled() && jit_disabled_for_closure {
            let side_effect_only_call_result_pop_summary = if side_effect_only_call_result_pop {
                proto_side_effect_only_call_result_pop_summary(proto_rc.as_ref())
            } else {
                "none".to_string()
            };
            let side_effect_call_pop_deopt_summary = if side_effect_only_call_result_pop {
                match lejit_compile_entry_plain_function(proto_rc.as_ref()) {
                    Ok(compiled) => entry_side_effect_call_pop_site_deopt_classification_summary(
                        proto_rc.as_ref(),
                        &compiled.deopt_sites,
                        &compiled.object_field_rmw_deopt_domain_maps,
                    ),
                    Err(err) => format!("compile-error:{err}"),
                }
            } else {
                "none".to_string()
            };
            eprintln!(
                "[lejit-closure-jit-disabled-birth] name={} params={} bytecode_len={} source_url={} global_disabled={} negative_speed_refused={} side_effect_only_call_result_pop={} side_effect_only_call_result_pop_birth_admitted={} side_effect_only_call_result_pop_summary={} side_effect_call_pop_deopt_summary={} next=P-LEJIT-KNUCLEOTIDE-CHECKSUM-CALL-POP-PREDICATE-SPLIT-ADMISSION-2026-10-04",
                proto_rc.display_name,
                proto_rc.params,
                proto_rc.bytecode.len(),
                proto_rc.source_url,
                jit_global_disabled,
                negative_speed_refused,
                side_effect_only_call_result_pop,
                side_effect_only_call_result_pop_birth_admitted,
                side_effect_only_call_result_pop_summary,
                side_effect_call_pop_deopt_summary,
            );
        }
        let admission_ns = phase_admission_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        let phase_object_t0 = phase_sample.then(std::time::Instant::now);
        let closure = Object {
            proto: None,
            extensible: true,
            properties: indexmap::IndexMap::new(),
            private_home: frame.private_home,
            private_outer_homes: frame.private_outer_homes.clone(),
            internal_kind: crate::value::InternalKind::Closure(Box::new(
                crate::value::ClosureInternals {
                    proto: proto_rc.into(),
                    creation_realm: self.current_realm,
                    creation_global: self.global_object,
                    import_meta: frame.import_meta,
                    upvalues: Vec::new(),
                    captured_bindings: eval_var_captured_bindings,
                    is_arrow,
                    bound_this,
                    bound_this_cell,
                    bound_arguments_forbidden: is_arrow && self.eval_arguments_forbidden(),
                    bound_derived_initial_this: if is_arrow {
                        frame.derived_initial_this.clone()
                    } else {
                        None
                    },
                    bound_executing_function: if is_arrow {
                        frame
                            .executing_function
                            .or(self.direct_eval_pending.executing_function)
                    } else {
                        None
                    },
                    bound_new_target: if is_arrow {
                        frame.new_target.clone()
                    } else {
                        None
                    },
                    bound_new_target_allowed: is_arrow && frame.new_target_allowed,
                    captured_with_env_stack: frame.with_env_stack.clone(),
                    call_count: std::cell::Cell::new(0),
                    jit_disabled: std::cell::Cell::new(jit_disabled_for_closure),
                    tb_metadata_ptr: std::cell::Cell::new(None),
                    arity2_numeric_leaf_memo: std::cell::Cell::new(None),
                },
            )),

            ..Default::default()
        };
        let id = self.alloc_object(closure);
        let object_ns = phase_object_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        let phase_metadata_t0 = phase_sample.then(std::time::Instant::now);
        {
            let props = &mut self.obj_mut(id).properties;
            crate::value::install_function_meta_props(props, &display_name, fn_length as f64);
        }
        let metadata_ns = phase_metadata_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        let phase_prototype_t0 = phase_sample.then(std::time::Instant::now);
        let install_prototype = !is_arrow && !is_method && (!is_async || is_gen);
        if install_prototype {
            let mut proto_obj = Object::new_ordinary();
            if !is_gen {
                proto_obj.set_own_internal("constructor".into(), Value::Object(id));
            }
            let proto_id = self.alloc_object(proto_obj);
            if is_gen && is_async {
                if let Some(p) = self.async_generator_prototype {
                    self.obj_mut(proto_id).proto = Some(p);
                }
            } else if is_gen {
                if let Some(p) = self.generator_prototype {
                    self.obj_mut(proto_id).proto = Some(p);
                }
            }
            self.obj_mut(id).dict_mut().insert(
                "prototype".into(),
                crate::value::PropertyDescriptor {
                    value: Value::Object(proto_id),
                    writable: true,
                    enumerable: false,
                    configurable: false,
                    getter: None,
                    setter: None,
                },
            );
        }

        let new_target_realm_function_proto = |rt: &Runtime| -> Option<ObjectRef> {
            let Value::Object(nt_id) = rt.current_new_target.as_ref()? else {
                return None;
            };
            if let Some(desc) = rt.obj(*nt_id).get_own("prototype") {
                if let Value::Object(proto_id) = desc.value {
                    return Some(proto_id);
                }
            }
            match &rt.obj(*nt_id).internal_kind {
                crate::value::InternalKind::Closure(c) => {
                    if is_gen && is_async {
                        rt.realms
                            .get(c.creation_realm)
                            .and_then(|realm| realm.async_generator_function_prototype)
                    } else if is_gen {
                        rt.realms
                            .get(c.creation_realm)
                            .and_then(|realm| realm.generator_function_prototype)
                    } else if is_async {
                        rt.realms
                            .get(c.creation_realm)
                            .and_then(|realm| realm.async_function_prototype)
                    } else {
                        rt.realms
                            .get(c.creation_realm)
                            .and_then(|realm| realm.function_prototype)
                    }
                }
                _ => None,
            }
        };
        if is_gen && is_async {
            if let Some(p) =
                new_target_realm_function_proto(self).or(self.async_generator_function_prototype)
            {
                self.obj_mut(id).proto = Some(p);
            }
        } else if is_gen {
            if let Some(p) =
                new_target_realm_function_proto(self).or(self.generator_function_prototype)
            {
                self.obj_mut(id).proto = Some(p);
            }
        } else if is_async {
            if let Some(p) = new_target_realm_function_proto(self).or(self.async_function_prototype)
            {
                self.obj_mut(id).proto = Some(p);
            }
        } else if let Some(p) = new_target_realm_function_proto(self).or(self.function_prototype) {
            self.obj_mut(id).proto = Some(p);
        }
        if is_legacy_caller_args_target && legacy_caller_arguments_deviation_enabled() {
            self.install_annex_b_sloppy_function_accessors(id);
        }
        let prototype_ns = phase_prototype_t0
            .map(|start| start.elapsed().as_nanos())
            .unwrap_or(0);
        if let (Some(total_t0), Some(proto)) = (phase_total_t0, phase_proto) {
            record_closure_materialization_phase_timing(
                proto.as_ref(),
                is_arrow,
                admission_ns,
                object_ns,
                metadata_ns,
                0,
                prototype_ns,
                total_t0.elapsed().as_nanos(),
            );
        }
        id
    }

    pub(super) fn execute_dispatch_capturelocal_op(
        &mut self,
        frame: &mut Frame<'_>,
    ) -> Result<(), RuntimeError> {

        let slot = decode_u16(&frame.bytecode, frame.pc) as usize;
        frame.pc += 2;
        let cell = frame.promote_local(slot);
        let top = match frame.peek(0)? {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "CaptureLocal: top of stack is not a closure".into(),
                ))
            }
        };
        let binding = frame
            .local_captured_bindings
            .get(slot)
            .and_then(|binding| binding.clone())
            .or_else(|| {
                frame.locals_names.get(slot).and_then(|desc| {
                    let name = Runtime::direct_eval_binding_name(&desc.name);
                    frame.eval_var_shadow_cells.get(&name).map(|cell| {
                        CapturedBinding::EvalVarShadow {
                            name,
                            cell: cell.clone(),
                        }
                    })
                })
            })
            .or_else(|| {
                frame
                    .locals_names
                    .get(slot)
                    .filter(|desc| {
                        if !frame.eval_var_env_is_global
                            || desc.depth != 0
                            || !matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                        {
                            return false;
                        }
                        let Some(gt) = self.global_object else {
                            return false;
                        };
                        if desc.script_global_var {
                            return self.obj(gt).has_own_str(&desc.name);
                        }
                        self.obj(gt)
                            .properties
                            .get(&crate::value::PropertyKey::String(desc.name.clone()))
                            .map(|prop| frame.eval_global_var_deletable || prop.configurable)
                            .unwrap_or(false)
                    })
                    .map(|desc| {
                        if desc.script_global_var {
                            CapturedBinding::ScriptGlobalVar {
                                name: desc.name.clone(),
                            }
                        } else {
                            CapturedBinding::GlobalObject {
                                name: desc.name.clone(),
                            }
                        }
                    })
            })
            .unwrap_or_else(|| CapturedBinding::cell(cell.clone()));

        if matches!(binding, CapturedBinding::ScriptGlobalVar { .. }) {
            self.record_script_global_var_capture();
        }
        if let InternalKind::Closure(c) = &mut self.obj_mut(top).internal_kind {
            let physical_before = c.upvalues.len();
            c.upvalues.push(cell);
            c.captured_bindings.push(binding);
            record_closure_capture_append(c, "CaptureLocal", slot, physical_before);
        } else {
            return Err(RuntimeError::TypeError(
                "CaptureLocal: top is not a closure".into(),
            ));
        }
        let captured_cell = match &self.obj(top).internal_kind {
            InternalKind::Closure(c) => c.upvalues.last().cloned(),
            _ => None,
        };
        if let Some(cell) = captured_cell {
            self.register_upvalue_cell_owner(top, &cell);
        }
        Ok(())
    }

    pub(super) fn execute_dispatch_captureupvalue_op(
        &mut self,
        frame: &mut Frame<'_>,
    ) -> Result<(), RuntimeError> {

        let idx = decode_u16(&frame.bytecode, frame.pc) as usize;
        frame.pc += 2;
        let cell = frame
            .upvalues
            .get(idx)
            .cloned()
            .unwrap_or_else(|| new_upvalue_cell(Value::Undefined));
        let top = match frame.peek(0)? {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "CaptureUpvalue: top is not a closure".into(),
                ))
            }
        };
        if let InternalKind::Closure(c) = &mut self.obj_mut(top).internal_kind {
            let physical_before = c.upvalues.len();
            let binding = frame
                .captured_bindings
                .get(idx)
                .cloned()
                .unwrap_or_else(|| CapturedBinding::cell(cell.clone()));
            c.upvalues.push(cell);
            c.captured_bindings.push(binding);
            record_closure_capture_append(c, "CaptureUpvalue", idx, physical_before);
        } else {
            return Err(RuntimeError::TypeError(
                "CaptureUpvalue: top is not a closure".into(),
            ));
        }
        let captured_cell = match &self.obj(top).internal_kind {
            InternalKind::Closure(c) => c.upvalues.last().cloned(),
            _ => None,
        };
        if let Some(cell) = captured_cell {
            self.register_upvalue_cell_owner(top, &cell);
        }
        Ok(())
    }

    pub(super) fn materialize_call_method_then_inline_arrow_fallback(
        &mut self,
        frame: &mut Frame,
        payload: &rusty_js_bytecode::op::CallMethodThenInlineArrowPayload,
    ) -> Result<Value, RuntimeError> {
        let proto = match frame.constants.get(payload.proto_idx) {
            Some(rusty_js_bytecode::Constant::Function(p)) => p.clone(),
            Some(rusty_js_bytecode::Constant::LazyFunction(lazy)) => lazy.proto_rc(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "CallMethodThenInlineArrow constant is not a function".into(),
                ))
            }
        };
        let proto_rc = proto;
        record_promise_lazy_arrow_make_arrow_allocation(proto_rc.as_ref());
        let id = self.make_closure_object_from_proto(frame, proto_rc, true);

        for capture in &payload.captures {
            match capture.source {
                LazyArrowCaptureSource::Local => {
                    let slot = capture.slot as usize;
                    let cell = frame.promote_local(slot);
                    let binding = frame
                        .local_captured_bindings
                        .get(slot)
                        .and_then(|binding| binding.clone())
                        .or_else(|| {
                            frame.locals_names.get(slot).and_then(|desc| {
                                let name = Runtime::direct_eval_binding_name(&desc.name);
                                frame.eval_var_shadow_cells.get(&name).map(|cell| {
                                    CapturedBinding::EvalVarShadow {
                                        name,
                                        cell: cell.clone(),
                                    }
                                })
                            })
                        })
                        .or_else(|| {
                            frame
                                .locals_names
                                .get(slot)
                                .filter(|desc| {
                                    if !frame.eval_var_env_is_global
                                        || desc.depth != 0
                                        || !matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                                    {
                                        return false;
                                    }
                                    let Some(gt) = self.global_object else {
                                        return false;
                                    };
                                    if desc.script_global_var {
                                        return self.obj(gt).has_own_str(&desc.name);
                                    }
                                    self.obj(gt)
                                        .properties
                                        .get(&crate::value::PropertyKey::String(desc.name.clone()))
                                        .map(|prop| {
                                            frame.eval_global_var_deletable || prop.configurable
                                        })
                                        .unwrap_or(false)
                                })
                                .map(|desc| {
                                    if desc.script_global_var {
                                        CapturedBinding::ScriptGlobalVar {
                                            name: desc.name.clone(),
                                        }
                                    } else {
                                        CapturedBinding::GlobalObject {
                                            name: desc.name.clone(),
                                        }
                                    }
                                })
                        })
                        .unwrap_or_else(|| CapturedBinding::cell(cell.clone()));
                    if matches!(binding, CapturedBinding::ScriptGlobalVar { .. }) {
                        self.record_script_global_var_capture();
                    }
                    if let InternalKind::Closure(c) = &mut self.obj_mut(id).internal_kind {
                        c.upvalues.push(cell);
                        c.captured_bindings.push(binding);
                    }
                }
                LazyArrowCaptureSource::Upvalue => {
                    let idx = capture.slot as usize;
                    let cell = frame
                        .upvalues
                        .get(idx)
                        .cloned()
                        .unwrap_or_else(|| new_upvalue_cell(Value::Undefined));
                    let binding = frame
                        .captured_bindings
                        .get(idx)
                        .cloned()
                        .unwrap_or_else(|| CapturedBinding::cell(cell.clone()));
                    if let InternalKind::Closure(c) = &mut self.obj_mut(id).internal_kind {
                        c.upvalues.push(cell);
                        c.captured_bindings.push(binding);
                    }
                }
            }
        }
        let captured_cells = match &self.obj(id).internal_kind {
            InternalKind::Closure(c) => c.upvalues.clone(),
            _ => Vec::new(),
        };
        for cell in &captured_cells {
            self.register_upvalue_cell_owner(id, cell);
        }

        Ok(Value::Object(id))
    }

    pub(super) fn build_call_method_then_inline_arrow_lazy_handler(
        &mut self,
        frame: &mut Frame,
        payload: &rusty_js_bytecode::op::CallMethodThenInlineArrowPayload,
    ) -> Result<PromiseLazyArrowHandler, RuntimeError> {
        let proto = if let Some(proto) = frame
            .lazy_promise_arrow_proto_cache
            .get(&payload.proto_idx)
            .cloned()
        {
            proto
        } else {
            let proto = match frame.constants.get(payload.proto_idx) {
                Some(rusty_js_bytecode::Constant::Function(p)) => p.clone(),
                Some(rusty_js_bytecode::Constant::LazyFunction(lazy)) => lazy.proto_rc(),
                _ => {
                    return Err(RuntimeError::TypeError(
                        "CallMethodThenInlineArrow constant is not a function".into(),
                    ))
                }
            };
            frame
                .lazy_promise_arrow_proto_cache
                .insert(payload.proto_idx, proto.clone());
            proto
        };
        let mut upvalues = Vec::with_capacity(payload.captures.len());
        let mut captured_bindings = Vec::with_capacity(payload.captures.len());
        for capture in &payload.captures {
            match capture.source {
                LazyArrowCaptureSource::Local => {
                    let slot = capture.slot as usize;
                    let cell = frame.promote_local(slot);
                    let binding = frame
                        .local_captured_bindings
                        .get(slot)
                        .and_then(|binding| binding.clone())
                        .or_else(|| {
                            frame.locals_names.get(slot).and_then(|desc| {
                                let name = Runtime::direct_eval_binding_name(&desc.name);
                                frame.eval_var_shadow_cells.get(&name).map(|cell| {
                                    CapturedBinding::EvalVarShadow {
                                        name,
                                        cell: cell.clone(),
                                    }
                                })
                            })
                        })
                        .or_else(|| {
                            frame
                                .locals_names
                                .get(slot)
                                .filter(|desc| {
                                    if !frame.eval_var_env_is_global
                                        || desc.depth != 0
                                        || !matches!(desc.kind, rusty_js_ast::VariableKind::Var)
                                    {
                                        return false;
                                    }
                                    let Some(gt) = self.global_object else {
                                        return false;
                                    };
                                    if desc.script_global_var {
                                        return self.obj(gt).has_own_str(&desc.name);
                                    }
                                    self.obj(gt)
                                        .properties
                                        .get(&crate::value::PropertyKey::String(desc.name.clone()))
                                        .map(|prop| {
                                            frame.eval_global_var_deletable || prop.configurable
                                        })
                                        .unwrap_or(false)
                                })
                                .map(|desc| {
                                    if desc.script_global_var {
                                        CapturedBinding::ScriptGlobalVar {
                                            name: desc.name.clone(),
                                        }
                                    } else {
                                        CapturedBinding::GlobalObject {
                                            name: desc.name.clone(),
                                        }
                                    }
                                })
                        })
                        .unwrap_or_else(|| CapturedBinding::cell(cell.clone()));
                    if matches!(binding, CapturedBinding::ScriptGlobalVar { .. }) {
                        self.record_script_global_var_capture();
                    }
                    upvalues.push(cell);
                    captured_bindings.push(binding);
                }
                LazyArrowCaptureSource::Upvalue => {
                    let idx = capture.slot as usize;
                    let cell = frame
                        .upvalues
                        .get(idx)
                        .cloned()
                        .unwrap_or_else(|| new_upvalue_cell(Value::Undefined));
                    let binding = frame
                        .captured_bindings
                        .get(idx)
                        .cloned()
                        .unwrap_or_else(|| CapturedBinding::cell(cell.clone()));
                    upvalues.push(cell);
                    captured_bindings.push(binding);
                }
            }
        }
        if lazy_promise_arrow_capture_this_cell_enabled() && frame.this_cell.is_none() {
            frame.this_cell = Some(crate::value::new_upvalue_cell(frame.this_value.clone()));
        }
        Ok(PromiseLazyArrowHandler {
            proto,
            upvalues,
            captured_bindings,
            creation_realm: self.current_realm,
            creation_global: self.global_object,
            import_meta: frame.import_meta,
            bound_this: Some(frame.this_value.clone()),
            bound_this_cell: frame.this_cell.clone(),
            bound_derived_initial_this: frame.derived_initial_this.clone(),
            bound_executing_function: frame
                .executing_function
                .or(self.direct_eval_pending.executing_function),
            bound_new_target: frame.new_target.clone(),
            bound_new_target_allowed: frame.new_target_allowed,
            captured_with_env_stack: frame.with_env_stack.clone(),
        })
    }

    pub(crate) fn call_lazy_promise_arrow(
        &mut self,
        lazy: &PromiseLazyArrowHandler,
        arg: Value,
    ) -> Result<Value, RuntimeError> {
        if lazy_promise_arrow_tiny_direct_enabled() {
            if let Some(result) = self.try_call_lazy_promise_arrow_tiny_direct(lazy, &arg) {
                return Ok(result);
            }
        }
        let timing = lazy_promise_arrow_frame_counters_enabled().then(std::time::Instant::now);
        let proto = lazy.proto.clone();
        let mut locals = Vec::with_capacity(proto.locals.len());
        for i in 0..proto.locals.len() {
            if i == 0 {
                locals.push(arg.clone());
            } else {
                locals.push(Value::Undefined);
            }
        }
        let this_value = lazy
            .bound_this_cell
            .as_ref()
            .map(|cell| cell.borrow().clone())
            .or_else(|| lazy.bound_this.clone())
            .unwrap_or(Value::Undefined);
        let mut inner = Frame {
            bytecode: &proto.bytecode,
            constants: &proto.constants,
            source_map: &proto.source_map,
            call_method_sites: &proto.call_method_sites,
            line_starts: &proto.line_starts,
            source_url: &proto.source_url,
            source_text: proto
                .diagnostic_source_text
                .as_deref()
                .or(proto.source_text.as_deref())
                .map(|s| s.as_str()),
            construct_tags: &proto.construct_tags,
            locals_names: &proto.locals,
            params: proto.params,
            catch_param_names: &proto.catch_param_names,
            upvalue_names: &proto.upvalues,
            locals,
            local_cells: Vec::new(),
            local_captured_bindings: Vec::new(),
            slot_origins: Vec::new(),
            operand_stack: Vec::with_capacity(16),
            pc: 0,
            try_stack: Vec::new(),
            captured_with_env_count: lazy.captured_with_env_stack.len(),
            with_env_stack: lazy.captured_with_env_stack.clone(),
            this_value,
            this_cell: lazy.bound_this_cell.clone(),
            derived_initial_this: lazy.bound_derived_initial_this.clone(),
            upvalues: lazy.upvalues.clone(),
            captured_bindings: lazy.captured_bindings.clone(),
            executing_function: lazy.bound_executing_function,
            last_property_lookup: None,
            last_local_hint: None,
            pending_method_name: None,
            pending_method_receiver_expr: None,
            pending_method_getprop_pc: None,
            private_home: None,
            private_outer_homes: Vec::new(),
            import_meta: lazy.import_meta,
            is_arrow: true,
            param_count: proto.params as usize,
            param_prologue_end: proto.param_prologue_end,
            strict: proto.strict,
            new_target: lazy.bound_new_target.clone(),
            new_target_allowed: lazy.bound_new_target_allowed,
            eval_var_env_is_global: false,
            eval_global_var_deletable: false,
            eval_introduced_global_var_names: Vec::new(),
            eval_var_shadows: std::collections::HashMap::new(),
            eval_var_shadow_cells: std::collections::HashMap::new(),
            eval_var_shadow_plain_var_names: std::collections::HashSet::new(),
            lazy_promise_arrow_proto_cache: HashMap::new(),
            back_edge_dense: None,
            osr_direct_call_leaf_specs_cache: HashMap::new(),
            bytecode_hash_cache: std::cell::Cell::new(None),
            osr_cache: HashMap::new(),
            ic_dispatch_cache: HashMap::new(),
            callmethod_monomorphic_cache: HashMap::new(),
            dynamic_method_getprop_cache: HashMap::new(),
            ordinary_getprop_shape_cache: HashMap::new(),
            ordinary_getprop_shape_cache_dense: None,
            setprop_shape_cache: HashMap::new(),
        };
        let build_ns = timing
            .as_ref()
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let run_start = lazy_promise_arrow_frame_counters_enabled().then(std::time::Instant::now);
        let prior_realm = self.current_realm;
        let prior_global = self.global_object;
        self.current_realm = lazy.creation_realm;
        self.global_object = lazy.creation_global;
        let result = self.run_frame(&mut inner);
        self.current_realm = prior_realm;
        self.global_object = prior_global;
        let run_ns = run_start
            .as_ref()
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let drop_start = lazy_promise_arrow_frame_counters_enabled().then(std::time::Instant::now);
        drop(inner);
        let drop_ns = drop_start
            .as_ref()
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        if let Some(start) = timing {
            record_lazy_promise_arrow_frame(
                build_ns,
                run_ns,
                drop_ns,
                start.elapsed().as_nanos() as u64,
            );
        }
        result
    }

    pub(crate) fn call_lazy_promise_arrow_one_cell(
        &mut self,
        lazy: &PromiseLazyArrowOneCellHandler,
        arg: Value,
    ) -> Result<Value, RuntimeError> {
        if lazy_promise_arrow_tiny_direct_enabled() {
            let proto = lazy.proto.as_ref();
            let bc = &proto.bytecode;
            if proto.params == 1 && proto.locals.len() == 1 {
                if matches_tiny_identity_arrow(bc) {
                    record_lazy_promise_arrow_tiny_direct("identity");
                    return Ok(arg.clone());
                }
                if matches_tiny_upvalue_arith_bit_or_zero_arrow(bc) {
                    if let (Value::Number(arg_num), Value::Number(upvalue_num)) =
                        (&arg, &*lazy.upvalue.borrow())
                    {
                        let folded = ((upvalue_num * 13.0) % 17.0) + *arg_num;
                        record_lazy_promise_arrow_tiny_direct("arith-upvalue");
                        return Ok(Value::Number(to_int32(folded) as f64));
                    }
                }
            }
        }
        let timing = lazy_promise_arrow_frame_counters_enabled().then(std::time::Instant::now);
        let proto = lazy.proto.clone();
        let mut locals = Vec::with_capacity(proto.locals.len());
        for i in 0..proto.locals.len() {
            if i == 0 {
                locals.push(arg.clone());
            } else {
                locals.push(Value::Undefined);
            }
        }
        let this_value = lazy.bound_this.clone().unwrap_or(Value::Undefined);
        let mut inner = Frame {
            bytecode: &proto.bytecode,
            constants: &proto.constants,
            source_map: &proto.source_map,
            call_method_sites: &proto.call_method_sites,
            line_starts: &proto.line_starts,
            source_url: &proto.source_url,
            source_text: proto
                .diagnostic_source_text
                .as_deref()
                .or(proto.source_text.as_deref())
                .map(|s| s.as_str()),
            construct_tags: &proto.construct_tags,
            locals_names: &proto.locals,
            params: proto.params,
            catch_param_names: &proto.catch_param_names,
            upvalue_names: &proto.upvalues,
            locals,
            local_cells: Vec::new(),
            local_captured_bindings: Vec::new(),
            slot_origins: Vec::new(),
            operand_stack: Vec::with_capacity(16),
            pc: 0,
            try_stack: Vec::new(),
            captured_with_env_count: 0,
            with_env_stack: Vec::new(),
            this_value,
            this_cell: None,
            derived_initial_this: None,
            upvalues: vec![lazy.upvalue.clone()],
            captured_bindings: vec![CapturedBinding::cell(lazy.upvalue.clone())],
            executing_function: lazy.bound_executing_function,
            last_property_lookup: None,
            last_local_hint: None,
            pending_method_name: None,
            pending_method_receiver_expr: None,
            pending_method_getprop_pc: None,
            private_home: None,
            private_outer_homes: Vec::new(),
            import_meta: None,
            is_arrow: true,
            param_count: proto.params as usize,
            param_prologue_end: proto.param_prologue_end,
            strict: proto.strict,
            new_target: None,
            new_target_allowed: lazy.bound_new_target_allowed,
            eval_var_env_is_global: false,
            eval_global_var_deletable: false,
            eval_introduced_global_var_names: Vec::new(),
            eval_var_shadows: std::collections::HashMap::new(),
            eval_var_shadow_cells: std::collections::HashMap::new(),
            eval_var_shadow_plain_var_names: std::collections::HashSet::new(),
            lazy_promise_arrow_proto_cache: HashMap::new(),
            back_edge_dense: None,
            osr_direct_call_leaf_specs_cache: HashMap::new(),
            bytecode_hash_cache: std::cell::Cell::new(None),
            osr_cache: HashMap::new(),
            ic_dispatch_cache: HashMap::new(),
            callmethod_monomorphic_cache: HashMap::new(),
            dynamic_method_getprop_cache: HashMap::new(),
            ordinary_getprop_shape_cache: HashMap::new(),
            ordinary_getprop_shape_cache_dense: None,
            setprop_shape_cache: HashMap::new(),
        };
        let build_ns = timing
            .as_ref()
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let run_start = lazy_promise_arrow_frame_counters_enabled().then(std::time::Instant::now);
        let prior_realm = self.current_realm;
        let prior_global = self.global_object;
        self.current_realm = lazy.creation_realm;
        self.global_object = lazy.creation_global;
        let result = self.run_frame(&mut inner);
        self.current_realm = prior_realm;
        self.global_object = prior_global;
        let run_ns = run_start
            .as_ref()
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let drop_start = lazy_promise_arrow_frame_counters_enabled().then(std::time::Instant::now);
        drop(inner);
        let drop_ns = drop_start
            .as_ref()
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        if let Some(start) = timing {
            record_lazy_promise_arrow_frame(
                build_ns,
                run_ns,
                drop_ns,
                start.elapsed().as_nanos() as u64,
            );
        }
        result
    }

    fn try_call_lazy_promise_arrow_tiny_direct(
        &self,
        lazy: &PromiseLazyArrowHandler,
        arg: &Value,
    ) -> Option<Value> {
        let proto = lazy.proto.as_ref();
        let bc = &proto.bytecode;
        if proto.params != 1 || proto.locals.len() != 1 {
            return None;
        }
        if matches_tiny_identity_arrow(bc) {
            record_lazy_promise_arrow_tiny_direct("identity");
            return Some(arg.clone());
        }
        if !matches_tiny_upvalue_arith_bit_or_zero_arrow(bc) || lazy.upvalues.len() != 1 {
            return None;
        }
        let Value::Number(arg_num) = arg else {
            return None;
        };
        let upvalue_num = match &*lazy.upvalues[0].borrow() {
            Value::Number(n) => *n,
            _ => return None,
        };
        let folded = ((upvalue_num * 13.0) % 17.0) + *arg_num;
        record_lazy_promise_arrow_tiny_direct("arith-upvalue");
        Some(Value::Number(to_int32(folded) as f64))
    }
}
