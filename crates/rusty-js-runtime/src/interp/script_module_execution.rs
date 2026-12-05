use super::direct_eval_receiver_target_home::PendingEvalFrameReceiverMode;
use super::lejit_osr_invoke_telemetry::{
    trace_entry_jit_module_blocked_compile_probe_err,
    trace_entry_jit_module_blocked_compile_probe_ok, trace_entry_jit_module_blocked_during_gc,
    trace_entry_jit_module_compile_err, trace_entry_jit_module_compile_ok,
    trace_entry_jit_module_deopt, trace_entry_jit_module_disabled, trace_entry_jit_module_fired,
    trace_entry_jit_module_script_global_declaration_bail,
};
use super::runtime_env::{cruft_env_var, runtime_env_truthy};
use super::{Frame, Runtime, RuntimeError};
use crate::value::{CapturedBinding, Value};
use rusty_js_bytecode::CompiledModule;

impl Runtime {

    pub fn run_module(&mut self, m: &CompiledModule) -> Result<Value, RuntimeError> {
        self.run_module_with_source_url(m, "")
    }

    pub fn run_module_with_source_url(
        &mut self,
        m: &CompiledModule,
        source_url: &str,
    ) -> Result<Value, RuntimeError> {

        if !m.eval_expression_completion_return && self.try_jit_run_module(m).is_some() {
            return Ok(Value::Undefined);
        }
        let mut frame = Frame::new_module(m);
        frame.source_url = source_url;

        frame.this_value = match self.current_this {
            Value::Object(_) => self.current_this.clone(),
            _ => self.global_get("globalThis"),
        };
        if self.pending_eval_is_direct() {
            self.apply_pending_eval_receiver_target_home_to_frame(
                &mut frame,
                PendingEvalFrameReceiverMode::ScriptDirectEval,
            );
            for (name, slot) in &m.eval_outer_locals {
                let slot = *slot as usize;
                if let Some((_, cell)) = self
                    .direct_eval_pending
                    .outer_local_cells
                    .iter()
                    .find(|(outer_name, _)| outer_name == name)
                {
                    while frame.local_cells.len() <= slot {
                        frame.local_cells.push(None);
                    }
                    frame.local_cells[slot] = Some(cell.clone());
                    if let Some(local) = frame.locals.get_mut(slot) {
                        *local = cell.borrow().clone();
                    }
                }
            }
            for (name, slot) in &m.eval_outer_locals {
                let slot = *slot as usize;
                if let Some((_, binding)) = self
                    .direct_eval_pending
                    .outer_captured_bindings
                    .iter()
                    .find(|(outer_name, _)| outer_name == name)
                {
                    while frame.local_captured_bindings.len() <= slot {
                        frame.local_captured_bindings.push(None);
                    }
                    frame.local_captured_bindings[slot] = Some(binding.clone());
                    if let CapturedBinding::EvalVarShadow { name, cell } = binding {
                        frame
                            .eval_var_shadow_cells
                            .insert(name.clone(), cell.clone());
                    }
                }
            }
        }
        self.run_frame(&mut frame)
    }

    fn module_jit_synth_proto(
        &self,
        m: &CompiledModule,
    ) -> rusty_js_bytecode::compiler::FunctionProto {
        rusty_js_bytecode::compiler::FunctionProto {
            bytecode: m.bytecode.clone(),
            constants: m.constants.clone(),
            params: 0,
            display_name: "<module>".into(),
            function_length: 0,
            has_simple_parameters: true,
            locals: m.locals.clone(),
            catch_param_names: m.catch_param_names.clone(),
            upvalues: Vec::new(),
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: None,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: 0,
            is_generator: false,
            line_starts: std::rc::Rc::new(m.line_starts.clone()),
            source_map: m.source_map.clone(),
            call_method_sites: m.call_method_sites.clone(),
            construct_tags: m.construct_tags.clone(),
            source_url: String::new(),
            source_text: None,
            diagnostic_source_text: None,
            is_async: false,
            strict: m.strict,
            is_method: false,
            arguments_forbidden: false,
            is_class_constructor: false,
        }
    }

    fn try_jit_run_module(&mut self, m: &CompiledModule) -> Option<()> {
        let trace_entry = cruft_env_var("CRUFT_LEJIT_ENTRY_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let compile_probe = cruft_env_var("CRUFT_LEJIT_ENTRY_COMPILE_PROBE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let jit_disabled = cruft_env_var("CRUFT_JIT_DISABLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
            || runtime_env_truthy("CRUFT_LEJIT_ENTRY_EXECUTE_DISABLE");
        if jit_disabled {
            trace_entry_jit_module_disabled(trace_entry);
            return None;
        }

        if !module_entry_execution_admitted() {
            return None;
        }

        if module_entry_requires_interpreter_global_declaration_materialization(m) {
            trace_entry_jit_module_script_global_declaration_bail(trace_entry);
            return None;
        }
        if !self.jit_entry_allowed_during_gc() {
            trace_entry_jit_module_blocked_during_gc(
                trace_entry,
                self.collect_requested,
                &self.active_owner_mark,
            );
            if compile_probe {
                let synth = self.module_jit_synth_proto(m);
                match rusty_js_jit::compile_function(&synth) {
                    Ok(_) => trace_entry_jit_module_blocked_compile_probe_ok(
                        true,
                        synth.locals.len(),
                        synth.bytecode.len(),
                    ),
                    Err(reason) => trace_entry_jit_module_blocked_compile_probe_err(
                        true,
                        synth.locals.len(),
                        synth.bytecode.len(),
                        reason,
                    ),
                }
            }
            return None;
        }
        let synth = self.module_jit_synth_proto(m);
        let compiled = match rusty_js_jit::compile_function(&synth) {
            Ok(compiled) => {
                trace_entry_jit_module_compile_ok(
                    trace_entry,
                    synth.locals.len(),
                    synth.bytecode.len(),
                );
                compiled
            }
            Err(reason) => {
                trace_entry_jit_module_compile_err(
                    trace_entry,
                    synth.locals.len(),
                    synth.bytecode.len(),
                    reason,
                );
                return None;
            }
        };
        let rt_ptr_usize = self as *mut Runtime as usize;
        let proto_ptr_usize = &synth as *const _ as usize;
        rusty_js_jit::set_current_deopt_sites(&compiled.deopt_sites);
        rusty_js_jit::set_current_runtime(rt_ptr_usize);
        rusty_js_jit::set_current_proto(proto_ptr_usize);
        let _r = compiled.func.call0();
        rusty_js_jit::clear_current_runtime();
        rusty_js_jit::clear_current_proto();
        rusty_js_jit::clear_current_deopt_sites();

        if rusty_js_jit::take_last_deopt().is_some() {
            trace_entry_jit_module_deopt(trace_entry);
            return None;
        }
        trace_entry_jit_module_fired(trace_entry);
        Some(())
    }
}

fn module_entry_execution_admitted() -> bool {
    false
}

fn module_entry_requires_interpreter_global_declaration_materialization(
    m: &CompiledModule,
) -> bool {
    m.eval_var_env_is_global
        && m.locals.iter().any(|d| {
            d.script_global_var || (d.top_level_lexical && !d.name.starts_with("<scoped@"))
        })
}

#[cfg(test)]
mod module_entry_contract_tests {
    use super::*;

    #[test]
    fn effect_free_module_call0_control_compiles_and_returns_cleanly() {
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            "0;",
            "file://module-entry-effect-free-control.js",
        )
        .expect("effect-free Script control should compile");
        assert!(
            !module_entry_requires_interpreter_global_declaration_materialization(&module),
            "control must not need Script-global materialization"
        );

        let runtime = Runtime::new();
        let proto = runtime.module_jit_synth_proto(&module);
        let compiled = rusty_js_jit::compile_function(&proto)
            .expect("effect-free module control should compile through call0 ABI");
        assert_eq!(compiled.func.call0(), 0.0);
        assert!(
            !module_entry_execution_admitted(),
            "the control proves only a no-effect call0 boundary, never general module admission"
        );
    }

    #[test]
    fn script_global_declaration_remains_an_explicit_module_entry_refusal() {
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            "var scannerCounter = 0;",
            "file://module-entry-script-global-negative.js",
        )
        .expect("Script-global negative control should compile");

        assert!(module.eval_var_env_is_global);
        assert!(module.locals.iter().any(|local| local.script_global_var));
        assert!(module_entry_requires_interpreter_global_declaration_materialization(&module));
    }

    #[test]
    fn effectful_script_object_literal_requires_global_materialization() {
        let module = rusty_js_bytecode::compile_script_goal_with_url(
            "({ value: 1 });",
            "file://module-entry-nonglobal-effect-probe.js",
        )
        .expect("effectful Script control should compile");
        assert!(
            module.eval_var_env_is_global,
            "Script goal must retain its global variable environment"
        );
        assert!(
            module_entry_requires_interpreter_global_declaration_materialization(&module),
            "an effectful Script cannot bypass global-frame materialization merely because it has no user var declaration"
        );
    }
}
