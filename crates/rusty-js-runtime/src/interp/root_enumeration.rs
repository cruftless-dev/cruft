use super::direct_eval_pending_roots;
use super::frame::{
    RootSource, JIT_ARRAY_PUSH_OBJ_POSTSTATE_QUEUE, JIT_STATIC_INIT_ROOTS, ROOT_SCOPES,
    TEMP_VALUE_ROOTS,
};
use super::Runtime;
use crate::value::{UpvalueCell, Value};

impl Runtime {

    pub fn enumerate_roots(&self) -> Vec<rusty_js_gc::ObjectId> {
        let mut roots: Vec<rusty_js_gc::ObjectId> = Vec::new();

        roots.extend(self.inflight_error_roots.iter().copied());

        roots.push(
            self.global_object
                .expect("global_object eager-allocated in Runtime::new"),
        );

        for v in self.engine_helpers.values() {
            if let Value::Object(id) = v {
                roots.push(*id);
            }
        }

        for value in self.primordial_realm_templates.values() {
            Self::push_value_root(value, &mut roots);
        }
        if let Value::Object(id) = &self.last_value {
            roots.push(*id);
        }
        for call_site in &self.call_chain {
            roots.push(call_site.function);
            if let Some(arguments) = call_site.arguments_object {
                roots.push(arguments);
            }
            if let Some(values) = &call_site.legacy_arguments_values {
                for value in values {
                    Self::push_value_root(value, &mut roots);
                }
            }
        }
        Self::push_value_root(&self.current_this, &mut roots);
        if let Some(value) = &self.current_new_target {
            Self::push_value_root(value, &mut roots);
        }
        if let Some(value) = &self.pending_new_target {
            Self::push_value_root(value, &mut roots);
        }
        if let Some(id) = self.current_frame_global {
            roots.push(id);
        }
        self.json_stringify_state.collect_roots(&mut roots);
        for id in &self.pending_unhandled {
            roots.push(*id);
        }
        for registration in &self.promise_hooks {
            for callback in [
                registration.init.as_ref(),
                registration.before.as_ref(),
                registration.after.as_ref(),
                registration.settled.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                Self::push_value_root(callback, &mut roots);
            }
        }
        for cell in &self.finalization_cells {
            if cell.enqueued {
                roots.push(cell.registry);
                Self::push_value_root(&cell.held_value, &mut roots);
            }
        }
        for registration in self.ctor_id_registry.values() {
            roots.push(registration.ctor);
            roots.push(registration.reconstruct);
        }
        for id in [
            self.object_prototype,
            self.array_prototype,
            self.function_prototype,
            self.async_function_prototype,
            self.promise_prototype,
            self.promise_prototype_then,
            self.string_prototype,
            self.number_prototype,
            self.boolean_prototype,
            self.bigint_prototype,
            self.symbol_prototype,
            self.regexp_prototype,
            self.iterator_prototype,
            self.wrap_for_valid_iterator_prototype,
            self.array_iterator_prototype,
            self.string_iterator_prototype,
            self.regexp_string_iterator_prototype,
            self.generator_prototype,
            self.generator_function_prototype,
            self.async_iterator_prototype,
            self.async_generator_prototype,
            self.async_generator_function_prototype,
            self.intrinsic_string_charcodeat_id,
            self.intrinsic_string_charat_id,
            self.intrinsic_string_to_lower_case_id,
            self.intrinsic_string_trim_id,
            self.intrinsic_string_index_of_id,
            self.intrinsic_string_code_point_at_id,
            self.intrinsic_string_to_upper_case_id,
            self.intrinsic_string_starts_with_id,
            self.intrinsic_string_ends_with_id,
            self.intrinsic_string_includes_id,
            self.intrinsic_regexp_exec_ihi_id,
            self.intrinsic_number_constructor_id,
        ]
        .into_iter()
        .flatten()
        {
            roots.push(id);
        }
        for realm in &self.realms {
            for id in [
                realm.global,
                realm.vm_context,
                realm.object_prototype,
                realm.array_prototype,
                realm.function_prototype,
                realm.async_function_prototype,
                realm.promise_prototype,
                realm.promise_prototype_then,
                realm.string_prototype,
                realm.regexp_prototype,
                realm.iterator_prototype,
                realm.array_iterator_prototype,
                realm.string_iterator_prototype,
                realm.regexp_string_iterator_prototype,
                realm.generator_prototype,
                realm.generator_function_prototype,
                realm.async_iterator_prototype,
                realm.async_generator_prototype,
                realm.async_generator_function_prototype,
            ]
            .into_iter()
            .flatten()
            {
                roots.push(id);
            }
            for value in realm.globals_overrides.values() {
                Self::push_value_root(value, &mut roots);
            }
            for value in &realm.membrane_roots {
                Self::push_value_root(value, &mut roots);
            }
            for value in realm.global_lexical_bindings.values() {
                Self::push_value_root(value, &mut roots);
            }
            for snapshot in &realm.primordial_snapshot {
                for value in snapshot.values() {
                    Self::push_value_root(value, &mut roots);
                }
            }
            for snapshot in &realm.primordial_full_snapshot {
                for descriptor in snapshot.values() {
                    Self::push_value_root(&descriptor.value, &mut roots);
                    if let Some(getter) = &descriptor.getter {
                        Self::push_value_root(getter, &mut roots);
                    }
                    if let Some(setter) = &descriptor.setter {
                        Self::push_value_root(setter, &mut roots);
                    }
                }
            }
        }
        for value in self.template_registry.values() {
            Self::push_value_root(value, &mut roots);
        }
        for value in self.global_lexical_bindings.values() {
            Self::push_value_root(value, &mut roots);
        }
        direct_eval_pending_roots::push_pending_direct_eval_roots(
            &mut roots,
            direct_eval_pending_roots::PendingDirectEvalRoots {
                outer_locals: &self.direct_eval_pending.outer_locals,
                outer_local_cells: &self.direct_eval_pending.outer_local_cells,
                this_cell: self.direct_eval_pending.this_cell.as_ref(),
                outer_captured_bindings: &self.direct_eval_pending.outer_captured_bindings,
                with_env_stack: &self.direct_eval_pending.with_env_stack,
                executing_function: self.direct_eval_pending.executing_function,
                this_value: self.direct_eval_pending.this_value.as_ref(),
                derived_initial_this: self.direct_eval_pending.derived_initial_this.as_ref(),
                new_target: self.direct_eval_pending.new_target.as_ref(),
                private_home: self.direct_eval_pending.private_home,
            },
        );
        for id in self.module_namespace_urls.keys() {
            roots.push(*id);
        }
        for id in self.deferred_namespaces.keys() {
            roots.push(*id);
        }
        for waiters in self.pending_dynamic_imports.values() {
            for (promise, namespace) in waiters {
                roots.push(*promise);
                roots.push(*namespace);
            }
        }
        for (owner, hook) in self.vm_dynamic_import_hooks.values() {
            roots.push(*owner);
            if let Some(Value::Object(hook)) = hook {
                roots.push(*hook);
            }
        }
        for id in self.cjs_live_module_exports.keys() {
            roots.push(*id);
        }
        for id in self.cjs_original_exports.values() {
            roots.push(*id);
        }
        self.napi_state
            .collect_roots(Self::push_value_root, &mut roots);
        for id in self.compartment_module_routing.module_roots() {
            roots.push(id);
        }
        for value in self.als_context.values() {
            Self::push_value_root(value, &mut roots);
        }
        for id in self.als_context.keys() {
            roots.push(*id);
        }
        if let Some(context) = &self.uncaught_als_context {
            for value in context.values() {
                Self::push_value_root(value, &mut roots);
            }
            roots.extend(context.keys().copied());
        }
        self.host_roots.collect_roots(self, &mut roots);
        self.job_queue.collect_roots(&mut roots);
        self.active_job_roots.collect_roots(&mut roots);
        self.promise_capability_roots.collect_roots(&mut roots);
        if let Some(id) = self.active_generator_for_yield {
            roots.push(id);
        }
        for id in &self.gen_yields_stack {
            roots.push(*id);
        }
        for bindings in self.pending_live_bindings.values() {
            for binding in bindings {
                Self::push_cell_root(&binding.cell, &mut roots);
            }
        }
        for rec in self.modules.values() {
            Self::push_module_record_roots(&rec.borrow(), &mut roots);
        }
        for registry in self.realm_module_registries.values() {
            for rec in registry.values() {
                Self::push_module_record_roots(&rec.borrow(), &mut roots);
            }
        }
        ROOT_SCOPES.with(|scopes| {
            for source in scopes.borrow().iter().copied() {
                unsafe { (&*source).collect_roots(&mut roots) };
            }
        });

        TEMP_VALUE_ROOTS.with(|s| {
            for value in s.borrow().iter() {
                Self::push_value_root(value, &mut roots);
            }
        });
        JIT_STATIC_INIT_ROOTS.with(|s| {
            for (id, _) in s.borrow().iter() {
                roots.push(*id);
            }
        });
        JIT_ARRAY_PUSH_OBJ_POSTSTATE_QUEUE.with(|queue| {
            for record in queue.borrow().iter() {
                Self::push_value_root(&record.receiver, &mut roots);
                Self::push_value_root(&record.pushed_value, &mut roots);
            }
        });
        roots
    }

    pub(super) fn push_value_root(value: &Value, roots: &mut Vec<rusty_js_gc::ObjectId>) {
        if let Value::Object(id) = value {
            roots.push(*id);
        }
    }

    fn push_cell_root(cell: &UpvalueCell, roots: &mut Vec<rusty_js_gc::ObjectId>) {
        Self::push_value_root(&cell.borrow(), roots);
    }

    fn push_module_record_roots(
        record: &crate::module::ModuleRecord,
        roots: &mut Vec<rusty_js_gc::ObjectId>,
    ) {
        if let Some(namespace) = record.namespace {
            roots.push(namespace);
        }
        if let Some(value) = &record.cjs_exports {
            Self::push_value_root(value, roots);
        }
        for cell in record.export_cells.values() {
            Self::push_cell_root(cell, roots);
        }
        if let Some(snapshot) = &record.pending_body_start {
            snapshot.collect_roots(roots);
        }
    }
}
