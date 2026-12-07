use super::{
    FrameSnapshot, RealmCollectionError, Runtime, Value, GC_INCREMENTAL_OWNER_MARK_SLICE_BUDGET,
};
use std::rc::Rc;
use std::sync::Mutex;

static GC_OWNER_REALM_TEST_LOCK: Mutex<()> = Mutex::new(());

struct ScopedEnv {
    saved: Vec<(&'static str, Option<String>)>,
}

impl ScopedEnv {
    fn set(vars: &[(&'static str, &'static str)]) -> Self {
        let saved = vars
            .iter()
            .map(|(key, _)| (*key, std::env::var(key).ok()))
            .collect();
        for (key, value) in vars {
            std::env::set_var(key, value);
        }
        Self { saved }
    }
}

impl Drop for ScopedEnv {
    fn drop(&mut self) {
        for (key, value) in self.saved.drain(..) {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn run_test_on_large_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(f)
        .expect("spawn large-stack test runner")
        .join()
        .expect("large-stack test runner must not panic");
}

#[test]
fn alloc_object_stamps_current_realm_owner() {
    let mut rt = Runtime::new();
    let root_owned = rt.alloc_object(crate::value::Object::new_ordinary());
    let realm_idx = rt.allocate_realm();
    let prior = rt.current_realm;
    rt.current_realm = realm_idx;
    let realm_owned = rt.alloc_object(crate::value::Object::new_ordinary());
    let realm_null_proto =
        rt.alloc_object_with_explicit_null_proto(crate::value::Object::new_ordinary());
    rt.current_realm = prior;

    assert_eq!(rt.heap.owner(root_owned), Some(0));
    assert_eq!(rt.heap.owner(realm_owned), Some(realm_idx));
    assert_eq!(rt.heap.owner(realm_null_proto), Some(realm_idx));
}

#[test]
fn canonical_property_writes_remember_admitted_cohort_edges_only() {
    let mut rt = Runtime::new();
    let old = rt.alloc_object(crate::value::Object::new_ordinary());
    let ceiling = rt.heap.allocation_serial_ceiling();
    let young = rt.alloc_object(crate::value::Object::new_ordinary());

    rt.object_set(old, "young".into(), Value::Object(young));
    assert!(
        rt.heap.take_remembered_cohort_edges().is_empty(),
        "the future cohort barrier must remain inert before admission"
    );

    rt.young_cohort_ceiling = Some(ceiling);
    rt.object_set(old, "young".into(), Value::Object(young));
    assert_eq!(
        rt.heap.take_remembered_cohort_edges(),
        vec![(old, young)],
        "an old holder writing an admitted young object must be remembered"
    );

    rt.object_set(young, "self".into(), Value::Object(young));
    assert!(
        rt.heap.take_remembered_cohort_edges().is_empty(),
        "young-to-young writes must not enter the remembered set"
    );
}

#[test]
fn define_property_remembers_admitted_descriptor_value_edge() {
    let mut rt = Runtime::new();
    let old_root = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(old_root);
    assert!(rt.begin_young_cohort_at_safepoint());
    let young_live = rt.alloc_object(crate::value::Object::new_ordinary());
    let young_dead = rt.alloc_object(crate::value::Object::new_ordinary());
    let desc = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(desc, "value".into(), Value::Object(young_live));
    rt.object_set(desc, "writable".into(), Value::Boolean(true));
    rt.object_set(desc, "enumerable".into(), Value::Boolean(true));
    rt.object_set(desc, "configurable".into(), Value::Boolean(true));

    rt.object_define_property_via(
        &Value::Object(old_root),
        &Value::String(std::rc::Rc::new(crate::value::JsString::from("young"))),
        &Value::Object(desc),
    )
    .expect("define property on old root");

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(young_live).is_some());
    assert!(rt.heap.get(young_dead).is_none());
}

#[test]
fn global_definition_remembers_admitted_value_edge() {
    let mut rt = Runtime::new();
    assert!(rt.begin_young_cohort_at_safepoint());
    let young_live = rt.alloc_object(crate::value::Object::new_ordinary());
    let young_dead = rt.alloc_object(crate::value::Object::new_ordinary());

    rt.define_global_property("young", Value::Object(young_live));

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(young_live).is_some());
    assert!(rt.heap.get(young_dead).is_none());
}

#[test]
fn immutable_and_sloppy_global_definitions_remember_admitted_value_edges() {
    let mut rt = Runtime::new();
    let global = rt.global_object.expect("eager global root");
    assert!(rt.begin_young_cohort_at_safepoint());
    let immutable = rt.alloc_object(crate::value::Object::new_ordinary());
    let sloppy = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());

    rt.define_global_immutable_value("__young_immutable", Value::Object(immutable));
    rt.define_sloppy_assignment_global("__young_sloppy", Value::Object(sloppy));

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(global).is_some());
    assert!(rt.heap.get(immutable).is_some());
    assert!(rt.heap.get(sloppy).is_some());
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn cached_global_descriptor_update_remembers_admitted_value_edge() {
    let mut rt = Runtime::new();
    let global = rt.global_object.expect("eager global root");
    rt.define_global_property("__young_cached_global", Value::Undefined);
    let index = rt
        .obj(global)
        .properties
        .position_by_hash_match(
            &crate::value::BorrowedStringPropertyKey("__young_cached_global"),
            |key| matches!(key, crate::value::PropertyKey::String(name) if name == "__young_cached_global"),
        )
        .expect("installed global property index");
    rt.remember_global_var_property_slot("__young_cached_global", index);

    assert!(rt.begin_young_cohort_at_safepoint());
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.mirror_eval_global_var("__young_cached_global", Value::Object(live));

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(live).is_some());
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn global_descriptor_snapshot_restore_remembers_admitted_value_edge() {
    let mut rt = Runtime::new();
    assert!(rt.begin_young_cohort_at_safepoint());
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    let mut snapshot = std::collections::HashMap::new();
    snapshot.insert(
        "__young_restored".to_string(),
        crate::value::PropertyDescriptor {
            value: Value::Object(live),
            writable: true,
            enumerable: false,
            configurable: true,
            getter: None,
            setter: None,
        },
    );

    rt.replace_global_string_descriptors(snapshot);

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(live).is_some());
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn attributed_data_property_definition_remembers_admitted_value_edge() {
    let mut rt = Runtime::new();
    let holder = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(holder);
    assert!(rt.begin_young_cohort_at_safepoint());
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());

    rt.define_data_property_attrs(
        holder,
        "__young_attributed",
        Value::Object(live),
        true,
        false,
        true,
    );

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(live).is_some());
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn private_field_write_remembers_admitted_value_edge() {
    let mut rt = Runtime::new();
    let holder = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(holder).set_private("#value", Value::Undefined);
    rt.global_object = Some(holder);
    let module = rusty_js_bytecode::compile_module("").expect("empty module");
    let frame = super::Frame::new_module(&module);

    assert!(rt.begin_young_cohort_at_safepoint());
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    super::private_member_resolution::set_private_for_frame(
        &mut rt,
        &frame,
        holder,
        "#value",
        Value::Object(live),
    );

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(live).is_some());
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn engine_sentinel_remembers_admitted_value_edge() {
    let mut rt = Runtime::new();
    let old_root = rt.global_object.expect("eager global root");
    assert!(rt.begin_young_cohort_at_safepoint());
    let young_live = rt.alloc_object(crate::value::Object::new_ordinary());
    let young_dead = rt.alloc_object(crate::value::Object::new_ordinary());

    rt.set_engine_sentinel(old_root, "__young_test_sidecar", Value::Object(young_live));

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(young_live).is_some());
    assert!(rt.heap.get(young_dead).is_none());
}

#[test]
fn realm_intrinsic_detachment_remembers_its_published_global_clone() {
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    let global = rt.global_object.expect("intrinsics install a global root");
    let realm_idx = rt.allocate_realm();

    rt.realms[realm_idx].global = Some(global);
    rt.current_realm = realm_idx;
    let array = match rt.object_get(global, "Array") {
        Value::Object(id) => id,
        other => panic!("Array intrinsic must be object, got {other:?}"),
    };

    assert!(rt.begin_young_cohort_at_safepoint());
    let cloned = rt.detach_current_realm_intrinsic_target_for_write(array);

    assert_eq!(
        rt.heap.take_remembered_cohort_edges(),
        vec![(global, cloned)],
        "copy-on-write intrinsic publication must remember old realm global -> young clone"
    );
}

#[test]
fn young_cohort_admission_is_idle_only_and_major_collection_retires_it() {
    let mut rt = Runtime::new();
    assert!(rt.begin_young_cohort_at_safepoint());
    let ceiling = rt.young_cohort_ceiling.expect("admitted cohort ceiling");
    assert_eq!(rt.heap.active_allocation_cohort_ceiling(), Some(ceiling));
    assert!(
        !rt.begin_young_cohort_at_safepoint(),
        "only one cohort may be active at a time"
    );

    rt.collect();
    assert_eq!(rt.young_cohort_ceiling, None);
    assert_eq!(rt.heap.active_allocation_cohort_ceiling(), None);

    rt.active_global_mark = true;
    assert!(
        !rt.begin_young_cohort_at_safepoint(),
        "a global mark owns the collector boundary"
    );
}

#[test]
fn young_cohort_marks_remembered_old_to_young_edges_and_admits_weak_runtime() {
    let mut rt = Runtime::new();
    let old_root = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(old_root);
    assert!(rt.begin_young_cohort_at_safepoint());
    let young_live = rt.alloc_object(crate::value::Object::new_ordinary());
    let young_dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(old_root, "young".into(), Value::Object(young_live));

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(old_root).is_some());
    assert!(rt.heap.get(young_live).is_some());
    assert!(rt.heap.get(young_dead).is_none());

    assert!(rt.begin_young_cohort_at_safepoint());
    rt.has_weak_refs = true;
    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(0));
    assert!(rt.young_cohort_ceiling.is_none());
}

#[test]
fn young_cohort_weakmap_ephemerons_retain_live_values_and_clear_dead_entries() {
    let mut rt = Runtime::new();
    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let weak_map = rt.alloc_object(crate::value::Object::new_ordinary());
    let storage = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(root);
    rt.object_set(root, "weak_map".into(), Value::Object(weak_map));
    rt.object_set(weak_map, "__is_weakmap".into(), Value::Boolean(true));
    rt.object_set(weak_map, "__map_data".into(), Value::Object(storage));
    rt.set_engine_sentinel(storage, "__weak_collection_storage", Value::Boolean(true));
    rt.register_weak_collection_object(weak_map);

    assert!(rt.begin_young_cohort_at_safepoint());
    let live_key = rt.alloc_object(crate::value::Object::new_ordinary());
    let live_value = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead_key = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead_value = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(root, "live_key".into(), Value::Object(live_key));

    rt.current_this = Value::Object(weak_map);
    rt.map_proto_set_via(&[Value::Object(live_key), Value::Object(live_value)])
        .expect("live WeakMap#set");
    rt.map_proto_set_via(&[Value::Object(dead_key), Value::Object(dead_value)])
        .expect("dead WeakMap#set");

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(2));
    assert!(rt.heap.get(live_key).is_some());
    assert!(rt.heap.get(live_value).is_some());
    assert!(rt.heap.get(dead_key).is_none());
    assert!(rt.heap.get(dead_value).is_none());
    assert!(matches!(
        rt.object_get(storage, &format!("__objkey@{}", live_key.0)),
        Value::Object(id) if id == live_value
    ));
    assert!(matches!(
        rt.object_get(storage, &format!("__objkey@{}", dead_key.0)),
        Value::Undefined
    ));
}

#[test]
fn young_cohort_finalization_registry_retains_held_value_and_enqueues_dead_target() {
    let mut rt = Runtime::new();
    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let registry = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(root);
    rt.object_set(root, "registry".into(), Value::Object(registry));

    assert!(rt.begin_young_cohort_at_safepoint());
    let target = rt.alloc_object(crate::value::Object::new_ordinary());
    let held_value = rt.alloc_object(crate::value::Object::new_ordinary());
    let unrelated = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.register_finalization_cell(
        registry,
        Value::Object(target),
        Value::Object(held_value),
        None,
    );

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(2));
    assert!(rt.heap.get(held_value).is_some());
    assert!(rt.heap.get(target).is_none());
    assert!(rt.heap.get(unrelated).is_none());
    assert!(matches!(
        rt.finalization_cells.as_slice(),
        [cell] if cell.enqueued && cell.registry == registry
    ));
}

#[test]
fn create_data_property_dense_array_write_remembers_young_value() {
    let mut rt = Runtime::new();
    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let array = rt.alloc_object(crate::value::Object::new_array());
    let fresh_array = rt.alloc_object(crate::value::Object::new_array());
    rt.global_object = Some(root);
    rt.object_set(root, "array".into(), Value::Object(array));
    rt.object_set(root, "fresh_array".into(), Value::Object(fresh_array));
    rt.create_data_property(&Value::Object(array), "0", Value::Number(0.0))
        .expect("pre-admission dense-array seed");

    assert!(rt.begin_young_cohort_at_safepoint());
    let retained = rt.alloc_object(crate::value::Object::new_ordinary());
    let appended = rt.alloc_object(crate::value::Object::new_ordinary());
    let unrelated = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.create_data_property(&Value::Object(array), "0", Value::Object(retained))
        .expect("dense overwrite");
    rt.create_data_property(&Value::Object(fresh_array), "0", Value::Object(appended))
        .expect("fresh dense append");

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(retained).is_some());
    assert!(rt.heap.get(appended).is_some());
    assert!(rt.heap.get(unrelated).is_none());
}

#[test]
fn dense_array_push_remembers_young_value() {
    let mut rt = Runtime::new();
    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let array = rt.alloc_object(crate::value::Object::new_array());
    rt.global_object = Some(root);
    rt.object_set(root, "array".into(), Value::Object(array));
    rt.create_data_property(&Value::Object(array), "0", Value::Number(0.0))
        .expect("pre-admission dense-array seed");

    assert!(rt.begin_young_cohort_at_safepoint());
    let retained = rt.alloc_object(crate::value::Object::new_ordinary());
    let unrelated = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.current_this = Value::Object(array);
    rt.array_proto_push_via(&[Value::Object(retained)])
        .expect("dense Array#push");

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(retained).is_some());
    assert!(rt.heap.get(unrelated).is_none());
}

#[test]
fn upvalue_cell_write_remembers_each_registered_old_closure_owner() {
    let mut rt = Runtime::new();
    let old_closure = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(old_closure);
    let cell = crate::value::new_upvalue_cell(Value::Undefined);
    rt.register_upvalue_cell_owner(old_closure, &cell);

    assert!(rt.begin_young_cohort_at_safepoint());
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.remember_upvalue_cell_write(&cell, &Value::Object(live));
    *cell.borrow_mut() = Value::Object(live);

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(live).is_some());
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn raw_upvalue_cell_pointer_write_remembers_registered_old_owner() {
    let mut rt = Runtime::new();
    let old_closure = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(old_closure);
    let cell = crate::value::new_upvalue_cell(Value::Undefined);
    rt.register_upvalue_cell_owner(old_closure, &cell);

    assert!(rt.begin_young_cohort_at_safepoint());
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.remember_upvalue_cell_ptr_write(std::rc::Rc::as_ptr(&cell) as usize, &Value::Object(live));
    *cell.borrow_mut() = Value::Object(live);

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(live).is_some());
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn mapped_arguments_cell_write_remembers_the_arguments_holder() {
    let mut rt = Runtime::new();
    let cell = crate::value::new_upvalue_cell(Value::Undefined);
    let mut parameter_map = indexmap::IndexMap::new();
    parameter_map.insert("0".to_string(), cell.clone());
    let mut arguments = crate::value::Object::new_ordinary();
    arguments.internal_kind = crate::value::InternalKind::MappedArguments {
        parameter_map: Box::new(parameter_map),
    };
    let old_arguments = rt.alloc_object(arguments);
    rt.global_object = Some(old_arguments);

    assert!(rt.begin_young_cohort_at_safepoint());
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(old_arguments, "0".to_string(), Value::Object(live));

    assert!(matches!(*cell.borrow(), Value::Object(id) if id == live));
    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(live).is_some());
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn pending_lazy_reaction_cells_remember_their_old_promise_holder() {
    let mut rt = Runtime::new();
    let old_promise = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(old_promise);
    let upvalue = crate::value::new_upvalue_cell(Value::Undefined);
    let bound_this = crate::value::new_upvalue_cell(Value::Undefined);
    rt.register_pending_lazy_reaction_cells(
        old_promise,
        std::slice::from_ref(&upvalue),
        Some(&bound_this),
    );

    assert!(rt.begin_young_cohort_at_safepoint());
    let upvalue_live = rt.alloc_object(crate::value::Object::new_ordinary());
    let bound_this_live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.remember_upvalue_cell_write(&upvalue, &Value::Object(upvalue_live));
    *upvalue.borrow_mut() = Value::Object(upvalue_live);
    rt.remember_upvalue_cell_write(&bound_this, &Value::Object(bound_this_live));
    *bound_this.borrow_mut() = Value::Object(bound_this_live);

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    assert!(rt.heap.get(upvalue_live).is_some());
    assert!(rt.heap.get(bound_this_live).is_some());
    assert!(rt.heap.get(dead).is_none());
}

fn snapshot_with_local_and_cell(local: Value, cell: crate::value::UpvalueCell) -> FrameSnapshot {
    FrameSnapshot {
        als_context: Default::default(),
        creation_realm: 0,
        creation_global: None,
        function_proto: None,
        bytecode: Vec::new(),
        constants: Default::default(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        line_starts: Vec::new(),
        source_url: String::new(),
        source_text: None,
        construct_tags: Vec::new(),
        locals_names: Vec::new(),
        catch_param_names: Vec::new(),
        upvalue_names: Vec::new(),
        locals: vec![local],
        local_cells: vec![Some(cell)],
        local_captured_bindings: Vec::new(),
        slot_origins: Vec::new(),
        operand_stack: Vec::new(),
        pc: 0,
        try_stack: Vec::new(),
        with_env_stack: Vec::new(),
        captured_with_env_count: 0,
        this_value: Value::Undefined,
        derived_initial_this: None,
        this_cell: None,
        upvalues: Vec::new(),
        captured_bindings: Vec::new(),
        executing_function: None,
        last_property_lookup: None,
        last_local_hint: None,
        pending_method_name: None,
        pending_method_receiver_expr: None,
        pending_method_getprop_pc: None,
        private_home: None,
        private_outer_homes: Vec::new(),
        import_meta: None,
        is_arrow: false,
        param_count: 0,
        param_prologue_end: 0,
        strict: false,
        new_target: None,
        new_target_allowed: false,
        eval_var_env_is_global: false,
        eval_global_var_deletable: false,
        eval_introduced_global_var_names: Vec::new(),
        eval_var_shadows: Default::default(),
        eval_var_shadow_cells: Default::default(),
        eval_var_shadow_plain_var_names: Default::default(),
    }
}

#[test]
fn pending_async_snapshot_remembers_old_awaited_promise_edges_and_cells() {
    let mut rt = Runtime::new();
    let awaited = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(awaited);
    assert!(rt.begin_young_cohort_at_safepoint());
    let local_live = rt.alloc_object(crate::value::Object::new_ordinary());
    let cell = crate::value::new_upvalue_cell(Value::Undefined);
    let snapshot = snapshot_with_local_and_cell(Value::Object(local_live), cell.clone());
    let continuation = rt.alloc_object(crate::value::Object::new_ordinary());
    let chain = rt.alloc_object(crate::value::Object::new_ordinary());
    let cell_live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.remember_pending_async_snapshot(awaited, continuation, chain, &snapshot);
    rt.remember_upvalue_cell_write(&cell, &Value::Object(cell_live));
    *cell.borrow_mut() = Value::Object(cell_live);

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    for id in [local_live, continuation, chain, cell_live] {
        assert!(rt.heap.get(id).is_some());
    }
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn pending_promise_reactions_remember_all_admitted_object_edges() {
    let mut rt = Runtime::new();
    let source = crate::promise::new_promise(&mut rt);
    rt.global_object = Some(source);
    assert!(rt.begin_young_cohort_at_safepoint());
    let fulfilled_handler = rt.alloc_object(crate::value::Object::new_ordinary());
    let rejected_handler = rt.alloc_object(crate::value::Object::new_ordinary());
    let chain = rt.alloc_object(crate::value::Object::new_ordinary());
    let cap_resolve = rt.alloc_object(crate::value::Object::new_ordinary());
    let cap_reject = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());

    rt.promise_then_push_pending_reactions(
        source,
        Some(crate::value::PromiseReactionHandler::Callable(
            Value::Object(fulfilled_handler),
        )),
        Some(crate::value::PromiseReactionHandler::Callable(
            Value::Object(rejected_handler),
        )),
        chain,
        Some(Value::Object(cap_resolve)),
        Some(Value::Object(cap_reject)),
    );

    assert_eq!(rt.collect_young_cohort_at_safepoint_for_test(), Some(1));
    for id in [
        fulfilled_handler,
        rejected_handler,
        chain,
        cap_resolve,
        cap_reject,
    ] {
        assert!(rt.heap.get(id).is_some());
    }
    assert!(rt.heap.get(dead).is_none());
}

#[test]
fn young_cohort_mark_and_sweep_resume_across_safe_points() {
    let mut rt = Runtime::new();
    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(root);
    assert!(rt.begin_young_cohort_at_safepoint());
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(root, "live".into(), Value::Object(live));

    assert!(rt.begin_young_cohort_mark_at_safepoint());
    assert_eq!(
        rt.young_incremental_phase,
        super::gc_orchestration::YoungIncrementalGcPhase::Mark
    );
    assert!(rt.young_cohort_mark_epoch.is_some());
    assert!(rt.young_cohort_collection_ceiling.is_some());

    let mut saw_sweep = false;
    let freed = loop {
        if rt.young_incremental_phase == super::gc_orchestration::YoungIncrementalGcPhase::Sweep {
            saw_sweep = true;
        }
        if let Some(freed) = rt.advance_young_cohort_at_safepoint() {
            break freed;
        }
    };
    assert!(
        saw_sweep,
        "the collector must persist a distinct sweep phase"
    );
    assert_eq!(freed, 1);
    assert!(rt.heap.get(live).is_some());
    assert!(rt.heap.get(dead).is_none());
    assert_eq!(
        rt.young_incremental_phase,
        super::gc_orchestration::YoungIncrementalGcPhase::Idle
    );
    assert!(rt.young_cohort_mark_epoch.is_none());
    assert!(rt.young_cohort_collection_ceiling.is_none());
    assert!(rt.young_cohort_sweep.is_none());
}

#[test]
fn major_collection_retires_in_flight_young_cohort_state() {
    let mut rt = Runtime::new();
    assert!(rt.begin_young_cohort_at_safepoint());
    let _young = rt.alloc_object(crate::value::Object::new_ordinary());
    assert!(rt.begin_young_cohort_mark_at_safepoint());
    assert_eq!(
        rt.young_incremental_phase,
        super::gc_orchestration::YoungIncrementalGcPhase::Mark
    );

    rt.collect();

    assert_eq!(rt.young_cohort_ceiling, None);
    assert_eq!(
        rt.young_incremental_phase,
        super::gc_orchestration::YoungIncrementalGcPhase::Idle
    );
    assert!(rt.young_cohort_mark_epoch.is_none());
    assert!(rt.young_cohort_collection_ceiling.is_none());
    assert!(rt.young_cohort_sweep.is_none());
    assert_eq!(rt.heap.active_allocation_cohort_ceiling(), None);
}

#[test]
fn allocation_pressure_uses_bounded_global_cycle_when_owner_collection_is_ineligible() {
    let mut rt = Runtime::new();
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(live);

    rt.request_collect_from_allocation_pressure();
    assert_eq!(rt.collect_at_safepoint_if_requested(), None);
    assert!(
        rt.active_global_mark,
        "pressure must enter the global sliced cycle"
    );
    rt.request_collect_from_allocation_pressure();

    let mut completed = None;
    for _ in 0..128 {
        completed = rt.collect_at_safepoint_if_requested();
        if completed.is_some() {
            break;
        }
    }
    assert!(
        completed.is_some(),
        "global cycle must finish through safe-point slices"
    );
    assert!(!rt.active_global_mark);
    assert!(
        !rt.collect_requested,
        "pressure raised during a global cycle must not force a redundant successor"
    );
    assert!(
        rt.heap.get(live).is_some(),
        "rooted object must survive global cycle"
    );
    assert!(
        rt.heap.get(dead).is_none(),
        "unreachable object must be swept"
    );
}

#[test]
fn allocation_pressure_between_jobs_enters_global_cycle() {
    let mut rt = Runtime::new();
    let live = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.global_object = Some(live);
    rt.request_collect_from_allocation_pressure();

    rt.maybe_collect_between_jobs();

    assert!(
        rt.active_global_mark,
        "the job-boundary pressure mouth must not bypass global slicing with collect()"
    );
    assert!(rt.heap.get(live).is_some());
}

#[test]
fn gc_collect_realm_refuses_raw_cross_realm_global_override() {
    let mut rt = Runtime::new();
    let host_obj = rt.alloc_object(crate::value::Object::new_ordinary());
    let realm_idx = rt.allocate_realm();
    rt.realms[realm_idx].independent_gc_allowed = true;
    rt.realms[realm_idx]
        .globals_overrides
        .insert("host".to_string(), Value::Object(host_obj));

    let err = rt
        .collect_realm(realm_idx, std::iter::empty())
        .expect_err("foreign globals_overrides object must block owner-local collection");
    let RealmCollectionError::CrossOwnerEdge(edge) = err else {
        panic!("expected cross-owner edge error, got {err:?}");
    };

    assert_eq!(edge.from, host_obj);
    assert_eq!(edge.from_owner, realm_idx);
    assert_eq!(edge.to, host_obj);
    assert_eq!(edge.to_owner, 0);
    assert!(
        rt.heap.get(host_obj).is_some(),
        "failed owner-local collection must not sweep the foreign object"
    );
}

#[test]
fn gc_collect_realm_refuses_cross_owner_compartment_modules_side_root() {
    let mut rt = Runtime::new();
    let modules = rt.alloc_object(crate::value::Object::new_ordinary());
    let realm_idx = rt.allocate_realm();
    rt.realms[realm_idx].independent_gc_allowed = true;
    rt.compartment_module_routing
        .insert_modules_for_realm(realm_idx, modules);

    let err = rt
        .collect_realm(realm_idx, std::iter::empty())
        .expect_err("caller-owned compartment modules side root must block owner-local collection");
    let RealmCollectionError::CrossOwnerEdge(edge) = err else {
        panic!("expected cross-owner edge error, got {err:?}");
    };

    assert_eq!(edge.from, modules);
    assert_eq!(edge.from_owner, realm_idx);
    assert_eq!(edge.to, modules);
    assert_eq!(edge.to_owner, 0);
    assert!(
        rt.heap.get(modules).is_some(),
        "failed owner-local collection must not sweep the caller-owned modules object"
    );
}

#[test]
fn gc_collect_realm_refuses_non_collectable_realm_policy() {
    let mut rt = Runtime::new();
    let realm_idx = rt.allocate_realm();
    let owned = {
        let prior = rt.current_realm;
        rt.current_realm = realm_idx;
        let id = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.current_realm = prior;
        id
    };

    let err = rt
        .collect_realm(realm_idx, std::iter::empty())
        .expect_err("generic realm must stay global-collection-only until explicitly closed");

    assert_eq!(
        err,
        RealmCollectionError::RealmNotIndependentlyCollectable { owner: realm_idx }
    );
    assert!(
        rt.heap.get(owned).is_some(),
        "policy refusal must not sweep owner-local objects"
    );
}

#[test]
fn same_thread_compartment_collect_realm_accepts_cloned_intrinsic_graph() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.evaluate_script(
            r#"
            globalThis.c = new Compartment({
              globals: { bag: { nested: 1 } },
              modules: { "./m.js": "export const v = { nested: 2 };" }
            });
            "#,
            "file://gc-compartment-independent",
        )
        .expect("script");
        let gt = rt.global_object.unwrap();
        let c = match rt.object_get(gt, "c") {
            Value::Object(id) => id,
            other => panic!("c not object: {other:?}"),
        };
        let realm_idx = match rt.object_get(c, "__compartment_realm") {
            Value::Number(n) => n as usize,
            other => panic!("missing compartment realm: {other:?}"),
        };
        assert!(
            rt.heap
                .cross_owner_edges()
                .iter()
                .all(|edge| edge.from != c),
            "caller-owned control object must not retain raw target-owned objects"
        );

        let dead = {
            let prior = rt.current_realm;
            rt.current_realm = realm_idx;
            let id = rt.alloc_object(crate::value::Object::new_ordinary());
            rt.current_realm = prior;
            id
        };
        let roots = rt.enumerate_roots();
        assert!(
            rt.heap
                .cross_owner_edges()
                .iter()
                .all(|edge| edge.from_owner != realm_idx && edge.to_owner != realm_idx),
            "same-thread Compartment realm graph must not retain raw cross-owner intrinsic edges"
        );
        let freed = rt
            .collect_realm(realm_idx, roots)
            .expect("cloned intrinsic graph should satisfy owner-local collection preconditions");
        assert!(
            freed >= 1,
            "owner-local collection should sweep target-owned garbage"
        );
        assert!(
            rt.heap.get(dead).is_none(),
            "owner-local collection must sweep target-owned garbage"
        );
        assert!(
            rt.heap.get(c).is_some(),
            "caller-owned control object must remain live after owner-local collection"
        );
    });
}

#[test]
#[ignore = "FBM-160 diagnostic: prints the first same-thread Compartment cross-owner edges"]
fn fbm160_same_thread_compartment_cross_owner_edge_probe() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.evaluate_script(
            r#"
            globalThis.c = new Compartment({
              globals: { bag: { nested: 1 } },
              modules: { "./m.js": "export const v = { nested: 2 };" }
            });
            "#,
            "file://fbm160-cross-owner-edge-probe",
        )
        .expect("script");
        let gt = rt.global_object.unwrap();
        let c = match rt.object_get(gt, "c") {
            Value::Object(id) => id,
            other => panic!("c not object: {other:?}"),
        };
        let realm_idx = match rt.object_get(c, "__compartment_realm") {
            Value::Number(n) => n as usize,
            other => panic!("missing compartment realm: {other:?}"),
        };
        let mut edges: Vec<_> = rt
            .heap
            .cross_owner_edges()
            .into_iter()
            .filter(|edge| edge.from_owner == realm_idx || edge.to_owner == realm_idx)
            .collect();
        edges.sort_by_key(|edge| {
            (
                edge.from_owner,
                edge.to_owner,
                edge.from.slot_index(),
                edge.to.slot_index(),
            )
        });
        eprintln!("realm_idx={realm_idx} cross_owner_edges={}", edges.len());
        for edge in edges.into_iter().take(80) {
            eprintln!(
                "edge from={:?}/owner{} kind={} to={:?}/owner{} kind={}",
                edge.from,
                edge.from_owner,
                rt.obj(edge.from).internal_kind.kind_name(),
                edge.to,
                edge.to_owner,
                rt.obj(edge.to).internal_kind.kind_name()
            );
        }
    });
}

#[test]
fn compartment_close_reclaims_same_thread_realm_roots() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.evaluate_script(
            r#"
            globalThis.c = new Compartment({
              globals: { bag: { nested: 1 } },
              modules: { "./m.js": "export const v = { nested: 2 };" }
            });
            "#,
            "file://fbm160-close-reclaims-realm",
        )
        .expect("script");
        let gt = rt.global_object.unwrap();
        let c = match rt.object_get(gt, "c") {
            Value::Object(id) => id,
            other => panic!("c not object: {other:?}"),
        };
        let realm_idx = match rt.object_get(c, "__compartment_realm") {
            Value::Number(n) => n as usize,
            other => panic!("missing compartment realm: {other:?}"),
        };
        let dead = {
            let prior = rt.current_realm;
            rt.current_realm = realm_idx;
            let id = rt.alloc_object(crate::value::Object::new_ordinary());
            rt.current_realm = prior;
            id
        };

        let close = rt.object_get(c, "close");
        rt.call_function(close, Value::Object(c), vec![])
            .expect("close should reclaim same-thread realm");

        assert!(
            rt.realms[realm_idx].global.is_none(),
            "closed realm slot must be tombstoned"
        );
        assert!(
            !rt.compartment_module_routing
                .contains_modules_for_realm(realm_idx),
            "closed realm modules side table must be cleared"
        );
        assert!(
            !rt.realm_module_registries.contains_key(&realm_idx),
            "closed realm module registry must be cleared"
        );
        assert!(
            rt.heap.get(dead).is_none(),
            "close must collect target-owned garbage"
        );
        assert!(
            rt.heap.get(c).is_some(),
            "caller-owned Compartment control object must survive close"
        );

        let evaluate = rt.object_get(c, "evaluate");
        rt.call_function(
            evaluate,
            Value::Object(c),
            vec![Value::String(Rc::new(crate::value::JsString::from(
                "1 + 1",
            )))],
        )
        .expect_err("closed Compartment evaluate must fail closed");
    });
}

#[test]
#[ignore = "R2 workload-gate probe: intentionally builds a large owner-local graph"]
fn gc_collect_realm_large_live_set_pause_probe() {
    let mut rt = Runtime::new();
    let owner = rt.allocate_realm();
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let live_count = 20_000usize;
    let dead_count = 5_000usize;
    for i in 0..live_count {
        let child = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.obj_mut(root)
            .set_own(format!("live_{i}").into(), Value::Object(child));
    }
    for _ in 0..dead_count {
        let _ = rt.alloc_object(crate::value::Object::new_ordinary());
    }
    rt.current_realm = prior;

    let before = std::time::Instant::now();
    let freed = rt
        .collect_realm(owner, [root])
        .expect("owner-local large-live-set probe should collect");
    let pause = before.elapsed();

    println!(
        "R2 workload gate: collect_realm owner={owner} live={live_count} dead={dead_count} freed={freed} pause_ms={:.3}",
        pause.as_secs_f64() * 1000.0
    );
    assert_eq!(
        freed, dead_count,
        "owner-local collection should free exactly the unreachable owner-local garbage"
    );
    assert!(
        rt.heap.get(root).is_some(),
        "owner-local live root must survive the workload probe"
    );
}

#[test]
#[ignore = "Doc 749 falsifier probe: timing-sensitive no-global-stop-the-world workload"]
fn gc_collect_realm_does_not_stop_sibling_tenant_progress_probe() {
    use std::sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    };
    use std::thread;
    use std::time::{Duration, Instant};

    let mut rt = Runtime::new();
    let owner_a = rt.allocate_realm();
    let owner_b = rt.allocate_realm();
    rt.realms[owner_a].independent_gc_allowed = true;
    rt.realms[owner_b].independent_gc_allowed = true;

    let prior = rt.current_realm;
    rt.current_realm = owner_a;
    let root_a = rt.alloc_object(crate::value::Object::new_ordinary());
    let live_count = 30_000usize;
    let dead_count = 15_000usize;
    for i in 0..live_count {
        let child = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.obj_mut(root_a)
            .set_own(format!("live_{i}").into(), Value::Object(child));
    }
    for _ in 0..dead_count {
        let _ = rt.alloc_object(crate::value::Object::new_ordinary());
    }

    rt.current_realm = owner_b;
    let root_b = rt.alloc_object(crate::value::Object::new_ordinary());
    let sentinel_b = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(root_b, "sentinel".into(), Value::Object(sentinel_b));
    rt.current_realm = prior;

    let running = Arc::new(AtomicBool::new(true));
    let sibling_progress = Arc::new(AtomicU64::new(0));
    let running_for_thread = Arc::clone(&running);
    let progress_for_thread = Arc::clone(&sibling_progress);
    let sibling = thread::spawn(move || {
        while running_for_thread.load(Ordering::Acquire) {
            progress_for_thread.fetch_add(1, Ordering::Relaxed);
            thread::yield_now();
        }
    });

    let before_progress = sibling_progress.load(Ordering::Relaxed);
    let before = Instant::now();
    let freed = rt
        .collect_realm(owner_a, [root_a])
        .expect("owner-local collection for tenant A should collect");
    let pause = before.elapsed();
    let after_progress = sibling_progress.load(Ordering::Relaxed);
    running.store(false, Ordering::Release);
    sibling.join().expect("sibling tenant progress thread");

    println!(
        "Doc 749 no-global-STW probe: owner_a={owner_a} owner_b={owner_b} live={live_count} dead={dead_count} freed={freed} pause_ms={:.3} sibling_delta={}",
        pause.as_secs_f64() * 1000.0,
        after_progress.saturating_sub(before_progress)
    );
    assert_eq!(
        freed, dead_count,
        "owner-local collection should free exactly tenant A garbage"
    );
    assert!(
        rt.heap.get(root_b).is_some() && rt.heap.get(sentinel_b).is_some(),
        "tenant B roots must remain live after tenant A collection"
    );
    assert!(
        after_progress > before_progress || pause < Duration::from_millis(1),
        "tenant B made no observable progress during tenant A collection"
    );
}

#[test]
fn gc_satb_barrier_marks_old_property_value_during_owner_mark() {
    let mut rt = Runtime::new();
    let owner = rt.allocate_realm();
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let old = rt.alloc_object(crate::value::Object::new_ordinary());
    let replacement = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(root, "edge".into(), Value::Object(old));

    rt.begin_owner_mark_for_collection(owner, [root]);
    rt.object_set(root, "edge".into(), Value::Object(replacement));
    rt.drain_owner_mark_for_collection(owner);
    let freed = rt.finish_owner_mark_for_collection(owner);
    rt.current_realm = prior;

    assert_eq!(
        freed, 1,
        "owner sweep should reclaim only the unrelated dead object"
    );
    assert!(
        rt.heap.get(root).is_some(),
        "owner-local root must survive the active mark cycle"
    );
    assert!(
        rt.heap.get(old).is_some(),
        "SATB old-edge barrier must preserve the overwritten snapshot value"
    );
    assert!(
        rt.heap.get(replacement).is_some(),
        "later root scan must mark the replacement value"
    );
    assert!(
        rt.heap.get(dead).is_none(),
        "unreachable owner-local garbage should still be swept"
    );
    assert!(
        rt.active_owner_mark.is_none(),
        "finishing the owner mark must clear the active SATB state"
    );
}

#[test]
fn gc_jit_entry_suspends_while_owner_collection_active() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();
        rt.jit_threshold = 1;
        rt.install_intrinsics();
        let func = match rt
            .eval_source_globalish("(function (x) { return x + 1; })".to_string())
            .expect("function literal should evaluate")
        {
            Value::Object(id) => id,
            other => panic!("expected function object, got {other:?}"),
        };
        let proto_key = match &rt.obj(func).internal_kind {
            crate::value::InternalKind::Closure(c) => std::rc::Rc::as_ptr(&c.proto) as usize,
            other => panic!("expected closure object, got {other:?}"),
        };
        let owner = rt
            .heap
            .owner(func)
            .expect("function object should have an owner");

        rt.begin_owner_mark_for_collection(owner, [func]);
        assert!(
            !rt.jit_entry_allowed_during_gc(),
            "active owner marking must suspend JIT entry"
        );
        let result = rt
            .call_function(
                Value::Object(func),
                Value::Undefined,
                vec![Value::Number(41.0)],
            )
            .expect("interpreter fallback should still run the function");
        assert!(matches!(result, Value::Number(n) if n == 42.0));
        assert!(
            !rt.jit_cache.contains_key(&proto_key),
            "active owner marking should prevent JIT cache population"
        );

        rt.drain_owner_mark_for_collection(owner);
        let _ = rt.finish_owner_mark_for_collection(owner);

        rt.request_collect();
        assert!(
            !rt.jit_entry_allowed_during_gc(),
            "pending collection request must suspend JIT entry until a safepoint"
        );
    });
}

#[test]
fn gc_active_owner_mark_blocks_entry_upvalue_fast_shell() {
    let _guard = GC_OWNER_REALM_TEST_LOCK
        .lock()
        .expect("serialize env-gated JIT test");
    let _env = ScopedEnv::set(&[
        ("CRUFT_LEJIT_ENTRY0", "1"),
        ("CRUFT_LEJIT_ENTRY_UPVALUE_PRELOAD_EXECUTE", "1"),
        ("CRUFT_LEJIT_ENTRY_UPVALUE_FAST_SHELL", "1"),
    ]);
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let mut rt = Runtime::new();
            rt.jit_threshold = 1;
            rt.install_intrinsics();
            let func = match rt
                .eval_source_globalish(
                    r#"
                    (function () {
                      function inc3(x) { return x + 3; }
                      return function run() {
                        var f = inc3;
                        var sum = 0;
                        for (var i = 0; i < 64; i = i + 1) {
                          sum = sum + f(i & 31);
                        }
                        return sum;
                      };
                    })()
                    "#
                    .to_string(),
                )
                .expect("upvalue closure fixture should evaluate")
            {
                Value::Object(id) => id,
                other => panic!("expected function object, got {other:?}"),
            };

            let first = rt
                .call_function(Value::Object(func), Value::Undefined, vec![])
                .expect("warmup call should run");
            assert!(matches!(first, Value::Number(n) if n == 1184.0));
            let second = rt
                .call_function(Value::Object(func), Value::Undefined, vec![])
                .expect("fast-shell eligible call should run");
            assert!(matches!(second, Value::Number(n) if n == 1184.0));
            let cache_entries_before_gc = rt.entry_upvalue_preload_cache.len();
            assert!(
                cache_entries_before_gc > 0,
                "warm fast-shell cell should populate the upvalue preload cache"
            );

            let owner = rt.heap.owner(func).expect("closure should have owner");
            rt.begin_owner_mark_for_collection(owner, [func]);
            assert!(
                !rt.jit_entry_allowed_during_gc(),
                "active owner marking must suspend fast-shell JIT entry"
            );
            let during_gc = rt
                .call_function(Value::Object(func), Value::Undefined, vec![])
                .expect("interpreter fallback should still run during owner mark");
            assert!(matches!(during_gc, Value::Number(n) if n == 1184.0));
            assert_eq!(
                rt.entry_upvalue_preload_cache.len(),
                cache_entries_before_gc,
                "GC-disallowed calls must not compile new fast-shell entries"
            );

            rt.drain_owner_mark_for_collection(owner);
            let _ = rt.finish_owner_mark_for_collection(owner);
        })
        .expect("spawn large-stack fast-shell GC gate test")
        .join()
        .expect("large-stack fast-shell GC gate test must not panic");
}

#[test]
fn entry_upvalue_fast_shell_deopt_falls_back_to_interpreter() {
    let _guard = GC_OWNER_REALM_TEST_LOCK
        .lock()
        .expect("serialize env-gated JIT test");
    let _env = ScopedEnv::set(&[
        ("CRUFT_LEJIT_ENTRY0", "1"),
        ("CRUFT_LEJIT_ENTRY_UPVALUE_PRELOAD_EXECUTE", "1"),
        ("CRUFT_LEJIT_ENTRY_UPVALUE_FAST_SHELL", "1"),
        ("CRUFT_JIT_FORCE_SHAPE_TRIP", "1"),
    ]);
    rusty_js_jit::set_force_shape_trip(false);
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let mut rt = Runtime::new();
            rt.jit_threshold = 1;
            rt.install_intrinsics();
            let func = match rt
                .eval_source_globalish(
                    r#"
                    (function () {
                      function inc3(x) { return x + 3; }
                      return function run() {
                        var f = inc3;
                        var sum = 0;
                        for (var i = 0; i < 64; i = i + 1) {
                          sum = sum + f(i & 31);
                        }
                        return sum;
                      };
                    })()
                    "#
                    .to_string(),
                )
                .expect("upvalue closure fixture should evaluate")
            {
                Value::Object(id) => id,
                other => panic!("expected function object, got {other:?}"),
            };

            let warm = rt
                .call_function(Value::Object(func), Value::Undefined, vec![])
                .expect("warmup call should run");
            assert!(matches!(warm, Value::Number(n) if n == 1184.0));
            assert!(
                !rt.entry_upvalue_preload_cache.is_empty(),
                "warm call should compile the fast-shell entry body"
            );

            let direct_shell = rt
                .try_lejit_entry_upvalue_fast_shell(&Value::Object(func), &[])
                .expect("shape-trip disabled should enter the fast shell")
                .expect("fast shell should return normally");
            assert!(matches!(direct_shell, Value::Number(n) if n == 1184.0));

            rusty_js_jit::set_force_shape_trip(true);
            assert!(
                rt.try_lejit_entry_upvalue_fast_shell(&Value::Object(func), &[])
                    .is_none(),
                "shape-trip deopt should make the shell decline so the runtime can fall back"
            );
            let fallback = rt
                .call_function(Value::Object(func), Value::Undefined, vec![])
                .expect("interpreter fallback should run after shell deopt");
            assert!(matches!(fallback, Value::Number(n) if n == 1184.0));
            rusty_js_jit::set_force_shape_trip(false);
        })
        .expect("spawn large-stack fast-shell deopt test")
        .join()
        .expect("large-stack fast-shell deopt test must not panic");
    rusty_js_jit::set_force_shape_trip(false);
}

#[test]
fn gc_incremental_owner_mark_slice_bounds_graph_walk() {
    let mut rt = Runtime::new();
    let owner = rt.allocate_realm();
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    let head = rt.alloc_object(crate::value::Object::new_ordinary());
    let mid = rt.alloc_object(crate::value::Object::new_ordinary());
    let tail = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(head, "mid".into(), Value::Object(mid));
    rt.object_set(mid, "tail".into(), Value::Object(tail));

    rt.begin_owner_mark_for_collection(owner, [head]);
    assert_eq!(
        rt.step_owner_mark_for_collection(owner, 1),
        1,
        "first owner mark slice should advance only one object"
    );
    assert!(
        rt.incremental_mark_edge_cursor.object.is_some(),
        "a bounded first slice over the head object should leave an edge cursor"
    );
    for _ in 0..16 {
        if rt.step_owner_mark_for_collection(owner, 1) == 0 {
            break;
        }
    }
    assert!(
        rt.incremental_mark_edge_cursor.object.is_none(),
        "bounded slices should eventually finish all object edge cursors"
    );
    assert_eq!(rt.step_owner_mark_for_collection(owner, 1), 0);
    let freed = rt.finish_owner_mark_for_collection(owner);
    rt.current_realm = prior;

    assert_eq!(
        freed, 0,
        "the whole rooted chain must survive after all slices"
    );
    assert!(rt.heap.get(head).is_some());
    assert!(rt.heap.get(mid).is_some());
    assert!(rt.heap.get(tail).is_some());
}

#[test]
fn gc_satb_barrier_enqueues_old_property_value_for_incremental_slice() {
    let mut rt = Runtime::new();
    let owner = rt.allocate_realm();
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let old = rt.alloc_object(crate::value::Object::new_ordinary());
    let child = rt.alloc_object(crate::value::Object::new_ordinary());
    let grandchild = rt.alloc_object(crate::value::Object::new_ordinary());
    let replacement = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(root, "edge".into(), Value::Object(old));
    rt.object_set(old, "child".into(), Value::Object(child));
    rt.object_set(child, "grandchild".into(), Value::Object(grandchild));

    rt.begin_owner_mark_for_collection(owner, [root]);
    rt.object_set(root, "edge".into(), Value::Object(replacement));
    assert_eq!(
        rt.step_owner_mark_for_collection(owner, 1),
        1,
        "SATB old edge should be queued for bounded slice work, not full-drained at the write barrier"
    );
    let freed = rt.heap.sweep_marked_realm(owner);
    rt.active_owner_mark = None;
    rt.current_realm = prior;

    assert!(
        rt.heap.get(old).is_some(),
        "one mark slice must preserve the enqueued old edge"
    );
    assert!(
        rt.heap.get(grandchild).is_none(),
        "one mark slice must not have walked the entire old-edge graph"
    );
    assert!(
        freed >= 1,
        "partial mark followed by sweep should reclaim still-white descendants"
    );
}

#[test]
fn gc_request_collect_advances_incremental_owner_slices_at_safepoints() {
    let mut rt = Runtime::new();
    let owner = 0;
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    for i in 0..1000 {
        let child = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(root, format!("edge_{i}").into(), Value::Object(child));
    }
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.last_value = Value::Object(root);

    rt.request_collect();
    let first = rt.collect_at_safepoint_if_requested();
    assert!(
        !rt.collect_requested,
        "starting the incremental owner mark should consume the request"
    );
    let mut finish = first;
    if finish.is_none() {
        assert!(
            rt.active_owner_mark == Some(owner),
            "unfinished owner-local collection should keep an active mark cycle open"
        );
        assert!(
            rt.heap.get(dead).is_some(),
            "owner sweep must wait until the mark queue reaches closure"
        );
        for _ in 0..80 {
            finish = rt.collect_at_safepoint_if_requested();
            if finish.is_some() {
                break;
            }
        }
    }
    rt.current_realm = prior;

    assert_eq!(
        finish,
        Some(1),
        "final safepoint should sweep the owner-local dead object"
    );
    assert!(
        rt.active_owner_mark.is_none(),
        "finishing the incremental owner collection must clear active mark state"
    );
    assert!(
        rt.heap.get(root).is_some(),
        "rooted owner graph must survive"
    );
    assert!(
        rt.heap.get(dead).is_none(),
        "dead owner object should be swept at closure"
    );
}

#[test]
fn gc_request_collect_slices_owner_sweep_close_phase() {
    let mut rt = Runtime::new();
    let owner = 0;
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let mut dead = Vec::new();
    for _ in 0..300 {
        dead.push(rt.alloc_object(crate::value::Object::new_ordinary()));
    }
    rt.last_value = Value::Object(root);

    rt.request_collect();
    assert_eq!(
        rt.collect_at_safepoint_if_requested(),
        None,
        "first safepoint should start owner-local marking"
    );
    assert!(
        rt.incremental_owner_sweep.is_none(),
        "sweep should not start until marking reaches closure"
    );
    assert_eq!(
        rt.collect_at_safepoint_if_requested(),
        None,
        "first sweep slice should not finish a 300-slot owner heap with a 256-slot budget"
    );
    assert!(
        rt.incremental_owner_sweep.is_some(),
        "unfinished owner sweep state should persist across safepoints"
    );
    let finish = rt.collect_at_safepoint_if_requested();
    rt.current_realm = prior;

    assert_eq!(finish, Some(300));
    assert!(
        rt.active_owner_mark.is_none(),
        "finishing the sliced sweep must clear active owner mark state"
    );
    assert!(
        rt.incremental_owner_sweep.is_none(),
        "finishing the sliced sweep must clear sweep cursor state"
    );
    assert!(
        rt.heap.get(root).is_some(),
        "rooted owner object must survive"
    );
    for id in dead {
        assert!(
            rt.heap.get(id).is_none(),
            "dead owner object should be swept"
        );
    }
}

#[test]
fn gc_owner_full_drain_and_incremental_schedules_preserve_same_owner_graph() {
    type GraphShape = (
        usize,
        rusty_js_gc::ObjectId,
        Vec<rusty_js_gc::ObjectId>,
        Vec<rusty_js_gc::ObjectId>,
        usize,
        rusty_js_gc::ObjectId,
        Vec<rusty_js_gc::ObjectId>,
        Vec<rusty_js_gc::ObjectId>,
    );

    fn build_graph(rt: &mut Runtime) -> GraphShape {
        let owner_a = rt.allocate_realm();
        let owner_b = rt.allocate_realm();
        rt.realms[owner_a].independent_gc_allowed = true;
        rt.realms[owner_b].independent_gc_allowed = true;

        let prior = rt.current_realm;
        rt.current_realm = owner_a;
        let root_a = rt.alloc_object(crate::value::Object::new_ordinary());
        let mut live_a = Vec::new();
        let mut dead_a = Vec::new();
        for i in 0..32 {
            let child = rt.alloc_object(crate::value::Object::new_ordinary());
            rt.object_set(root_a, format!("a_live_{i}").into(), Value::Object(child));
            live_a.push(child);
        }
        for _ in 0..11 {
            dead_a.push(rt.alloc_object(crate::value::Object::new_ordinary()));
        }

        rt.current_realm = owner_b;
        let root_b = rt.alloc_object(crate::value::Object::new_ordinary());
        let mut live_b = Vec::new();
        let mut dead_b = Vec::new();
        for i in 0..16 {
            let child = rt.alloc_object(crate::value::Object::new_ordinary());
            rt.object_set(root_b, format!("b_live_{i}").into(), Value::Object(child));
            live_b.push(child);
        }
        for _ in 0..7 {
            dead_b.push(rt.alloc_object(crate::value::Object::new_ordinary()));
        }
        rt.current_realm = prior;

        (
            owner_a, root_a, live_a, dead_a, owner_b, root_b, live_b, dead_b,
        )
    }

    let mut full = Runtime::new();
    let (owner_a, root_a, live_a, dead_a, _owner_b, root_b, live_b, dead_b) =
        build_graph(&mut full);
    let full_freed = full
        .collect_realm(owner_a, [root_a])
        .expect("owner-local full-drain schedule should collect");

    let mut incremental = Runtime::new();
    let (owner_a_i, root_a_i, live_a_i, dead_a_i, _owner_b_i, root_b_i, live_b_i, dead_b_i) =
        build_graph(&mut incremental);
    incremental.begin_owner_mark_for_collection(owner_a_i, [root_a_i]);
    for _ in 0..256 {
        if incremental.step_owner_mark_for_collection(owner_a_i, 3) == 0 {
            break;
        }
    }
    let incremental_freed = incremental.finish_owner_mark_for_collection(owner_a_i);

    assert_eq!(
        full_freed,
        dead_a.len(),
        "full owner-local schedule should free exactly owner A garbage"
    );
    assert_eq!(
        incremental_freed,
        dead_a_i.len(),
        "incremental owner-local schedule should free exactly owner A garbage"
    );

    for id in std::iter::once(root_a).chain(live_a.iter().copied()) {
        assert!(
            full.heap.get(id).is_some(),
            "full schedule lost A live {id:?}"
        );
    }
    for id in dead_a {
        assert!(
            full.heap.get(id).is_none(),
            "full schedule kept A dead {id:?}"
        );
    }
    for id in std::iter::once(root_b)
        .chain(live_b.iter().copied())
        .chain(dead_b.iter().copied())
    {
        assert!(
            full.heap.get(id).is_some(),
            "full owner-local schedule swept sibling owner object {id:?}"
        );
    }

    for id in std::iter::once(root_a_i).chain(live_a_i.iter().copied()) {
        assert!(
            incremental.heap.get(id).is_some(),
            "incremental schedule lost A live {id:?}"
        );
    }
    for id in dead_a_i {
        assert!(
            incremental.heap.get(id).is_none(),
            "incremental schedule kept A dead {id:?}"
        );
    }
    for id in std::iter::once(root_b_i)
        .chain(live_b_i.iter().copied())
        .chain(dead_b_i.iter().copied())
    {
        assert!(
            incremental.heap.get(id).is_some(),
            "incremental owner-local schedule swept sibling owner object {id:?}"
        );
    }
}

#[test]
fn gc_owner_local_sweep_ignores_sibling_unreachable_heap_mass() {
    let mut rt = Runtime::new();
    let owner_a = rt.allocate_realm();
    let owner_b = rt.allocate_realm();
    rt.realms[owner_a].independent_gc_allowed = true;
    rt.realms[owner_b].independent_gc_allowed = true;

    let prior = rt.current_realm;
    rt.current_realm = owner_a;
    let root_a = rt.alloc_object(crate::value::Object::new_ordinary());
    let live_a = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(root_a, "live".into(), Value::Object(live_a));
    let dead_a_count = 9usize;
    let dead_a: Vec<_> = (0..dead_a_count)
        .map(|_| rt.alloc_object(crate::value::Object::new_ordinary()))
        .collect();

    rt.current_realm = owner_b;
    let sibling_dead_count = 96usize;
    let sibling_dead: Vec<_> = (0..sibling_dead_count)
        .map(|_| rt.alloc_object(crate::value::Object::new_ordinary()))
        .collect();
    rt.current_realm = prior;

    let freed = rt
        .collect_realm(owner_a, [root_a])
        .expect("owner A collection should be independent of sibling garbage");

    assert_eq!(
        freed, dead_a_count,
        "owner A collection must not count or sweep sibling-owner garbage"
    );
    assert!(rt.heap.get(root_a).is_some());
    assert!(rt.heap.get(live_a).is_some());
    for id in dead_a {
        assert!(
            rt.heap.get(id).is_none(),
            "owner A garbage survived: {id:?}"
        );
    }
    for id in sibling_dead {
        assert!(
            rt.heap.get(id).is_some(),
            "owner A collection swept unreachable sibling object {id:?}"
        );
    }
}

#[test]
fn gc_active_owner_collection_preserves_new_allocations_until_next_cycle() {
    let mut rt = Runtime::new();
    let owner = rt.allocate_realm();
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    rt.begin_owner_mark_for_collection(owner, std::iter::empty());
    let fresh = rt.alloc_object(crate::value::Object::new_ordinary());
    assert_eq!(
        rt.step_owner_mark_for_collection(owner, 1),
        0,
        "a fresh allocation should not reopen mark work in the active cycle"
    );
    let freed = rt.finish_owner_mark_for_collection(owner);
    rt.current_realm = prior;

    assert_eq!(freed, 0);
    assert!(
        rt.heap.get(fresh).is_some(),
        "new owner-local allocations during an active collection must survive to the next cycle"
    );
}

#[test]
#[ignore = "R2 post-scheduler workload probe: intentionally builds a large owner-local graph"]
fn gc_request_collect_large_live_set_incremental_pause_probe() {
    let mut rt = Runtime::new();
    let owner = rt.allocate_realm();
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let live_count = 20_000usize;
    let dead_count = 5_000usize;
    for i in 0..live_count {
        let child = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(root, format!("live_{i}").into(), Value::Object(child));
    }
    for _ in 0..dead_count {
        let _ = rt.alloc_object(crate::value::Object::new_ordinary());
    }
    rt.last_value = Value::Object(root);

    rt.request_collect();
    let total_start = std::time::Instant::now();
    let mut safepoints = 0usize;
    let mut open_slices = 0usize;
    let mut close_slices = 0usize;
    let mut max_open_slice = std::time::Duration::ZERO;
    let mut max_close_slice = std::time::Duration::ZERO;
    let close_pause;
    let freed = loop {
        safepoints += 1;
        let before = std::time::Instant::now();
        let result = rt.collect_at_safepoint_if_requested();
        let elapsed = before.elapsed();
        if let Some(freed) = result {
            close_pause = elapsed;
            break freed;
        }
        if rt.incremental_owner_sweep.is_some() {
            close_slices += 1;
            max_close_slice = max_close_slice.max(elapsed);
        } else {
            open_slices += 1;
            max_open_slice = max_open_slice.max(elapsed);
        }
        assert!(
            rt.active_owner_mark == Some(owner),
            "incremental workload probe should stay owner-local while work is open"
        );
        assert!(
            rt.heap.get(root).is_some(),
            "root must stay live during incremental marking"
        );
    };
    let total = total_start.elapsed();
    rt.current_realm = prior;

    println!(
        "R2 post-scheduler workload gate: request_collect owner={owner} live={live_count} dead={dead_count} safepoints={safepoints} open_slices={open_slices} close_slices={close_slices} max_open_slice_ms={:.3} max_close_slice_ms={:.3} final_close_pause_ms={:.3} total_ms={:.3}",
        max_open_slice.as_secs_f64() * 1000.0,
        max_close_slice.as_secs_f64() * 1000.0,
        close_pause.as_secs_f64() * 1000.0,
        total.as_secs_f64() * 1000.0
    );
    assert_eq!(
        freed, dead_count,
        "incremental owner collection should free exactly the unreachable owner-local garbage"
    );
    assert!(
        rt.heap.get(root).is_some(),
        "owner-local live root must survive the workload probe"
    );
}
