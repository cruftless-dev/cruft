use super::{
    map_storage_key, Runtime, RuntimeError, Value, GC_INCREMENTAL_OWNER_MARK_SLICE_BUDGET,
    GC_INCREMENTAL_OWNER_SWEEP_SLICE_BUDGET,
};

fn run_js_runtime(src: &str) -> Result<Runtime, RuntimeError> {
    let module = rusty_js_bytecode::compile_module(src)
        .map_err(|e| RuntimeError::CompileError(e.message))?;
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.run_module(&module)?;
    Ok(rt)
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
fn weakref_target_is_not_a_strong_trace_edge() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.wr = (function () {
              let target = { marker: 1 };
              return new WeakRef(target);
            })();
            0;
            "#,
        )
        .expect("weakref setup");

        rt.last_value = Value::Undefined;
        let freed = rt.collect();
        assert!(freed >= 1, "weak-only target should be swept");

        let gt = rt.global_object.unwrap();
        let wr = match rt.object_get(gt, "wr") {
            Value::Object(id) => id,
            other => panic!("wr not object: {other:?}"),
        };
        assert!(
            matches!(rt.object_get(wr, "__weakref_target"), Value::Undefined),
            "post-sweep clear pass must clear the stale weak target before handle reuse"
        );

        rt.evaluate_script(
            "globalThis.weakResult = globalThis.wr.deref();",
            "file://weakref-deref",
        )
        .expect("weakref deref");
        assert!(
            matches!(rt.object_get(gt, "weakResult"), Value::Undefined),
            "WeakRef.prototype.deref must observe undefined after target collection"
        );
    });
}

#[test]
fn script_global_cell_sync_does_not_follow_reclaimed_weak_storage_entries() {
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.record_script_global_var_capture();
    let global = rt.global_object.expect("intrinsics install a global");
    let storage = rt.alloc_object(crate::value::Object::new_ordinary());
    let target = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.set_engine_sentinel(storage, "__weak_collection_storage", Value::Boolean(true));
    rt.object_set(storage, "entry".into(), Value::Object(target));
    rt.object_set(global, "weakStorage".into(), Value::Object(storage));

    rt.collect();
    assert!(
        rt.heap.get(target).is_none(),
        "the weak backing entry must not retain its target"
    );

    rt.sync_script_global_cells_reachable_from_global(
        global,
        "unrelatedGlobalWrite",
        &Value::Undefined,
    );
}

#[test]
fn collect_realm_clears_owner_local_weakref_target() {
    let mut rt = Runtime::new();
    let realm_idx = rt.allocate_realm();
    rt.realms[realm_idx].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = realm_idx;
    let weak_ref = rt.alloc_object(crate::value::Object::new_ordinary());
    let target = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(weak_ref)
        .set_own_internal("__weakref_target".into(), Value::Object(target));
    rt.register_weak_ref_object(weak_ref);
    rt.current_realm = prior;

    let freed = rt
        .collect_realm(realm_idx, [weak_ref])
        .expect("owner-local weakref clear pass should collect");

    assert!(freed >= 1, "owner-local weak target should be swept");
    assert!(
        rt.heap.get(target).is_none(),
        "owner-local weak target must not be kept alive by the WeakRef slot"
    );
    assert!(
        matches!(
            rt.object_get(weak_ref, "__weakref_target"),
            Value::Undefined
        ),
        "owner-local post-sweep clear pass must clear stale WeakRef targets"
    );
}

#[test]
fn gc_weakref_close_pass_scans_registered_instances_only() {
    let mut rt = Runtime::new();
    let realm_idx = rt.allocate_realm();
    rt.realms[realm_idx].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = realm_idx;
    let weak_ref = rt.alloc_object(crate::value::Object::new_ordinary());
    let weak_target = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(weak_ref)
        .set_own_internal("__weakref_target".into(), Value::Object(weak_target));
    rt.register_weak_ref_object(weak_ref);

    let decoy = rt.alloc_object(crate::value::Object::new_ordinary());
    let decoy_target = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(decoy)
        .set_own_internal("__weakref_target".into(), Value::Object(decoy_target));
    rt.current_realm = prior;

    let freed = rt
        .collect_realm(realm_idx, [weak_ref, decoy])
        .expect("owner-local weakref registry pass should collect");

    assert_eq!(
        freed, 2,
        "both unrooted targets should be swept from the owner-local heap"
    );
    assert_eq!(
        rt.weak_ref_objects,
        vec![weak_ref],
        "post-sweep weakref registry should retain the live registered weakref only"
    );
    assert!(
        matches!(
            rt.object_get(weak_ref, "__weakref_target"),
            Value::Undefined
        ),
        "registered WeakRef target should be cleared"
    );
    let decoy_value = rt
        .obj(decoy)
        .get_own("__weakref_target")
        .map(|desc| desc.value.clone());
    assert!(
        matches!(decoy_value, Some(Value::Object(id)) if id == decoy_target),
        "unregistered ordinary objects must not be found by a heap-wide marker scan"
    );
}

fn storage_object(rt: &Runtime, owner: rusty_js_gc::ObjectId, slot: &str) -> rusty_js_gc::ObjectId {
    match rt.object_get(owner, slot) {
        Value::Object(id) => id,
        other => panic!("{slot} not object: {other:?}"),
    }
}

fn weak_storage_object_entries(rt: &Runtime, storage: rusty_js_gc::ObjectId) -> usize {
    rt.heap
        .get(storage)
        .expect("weak storage should remain live")
        .properties
        .keys()
        .filter(|key| key.to_string_content().starts_with("__objkey@"))
        .count()
}

fn weak_storage_payload_entries(rt: &Runtime, storage: rusty_js_gc::ObjectId) -> usize {
    rt.heap
        .get(storage)
        .expect("weak storage should remain live")
        .properties
        .keys()
        .filter(|key| key.to_string_content() != "__weak_collection_storage")
        .count()
}

fn weak_storage_symbol_entries(rt: &Runtime, storage: rusty_js_gc::ObjectId) -> usize {
    rt.heap
        .get(storage)
        .expect("weak storage should remain live")
        .properties
        .keys()
        .filter(|key| key.to_string_content().starts_with("@@sym:"))
        .count()
}

#[test]
fn gc_weakmap_drops_entry_when_key_collected() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.wm = new WeakMap();
            (function () {
              let key = { marker: 1 };
              let value = { marker: 2 };
              wm.set(key, value);
            })();
            0;
            "#,
        )
        .expect("weakmap setup");

        rt.last_value = Value::Undefined;
        let gt = rt.global_object.unwrap();
        let wm = match rt.object_get(gt, "wm") {
            Value::Object(id) => id,
            other => panic!("wm not object: {other:?}"),
        };
        let storage = storage_object(&rt, wm, "__map_data");

        assert_eq!(weak_storage_object_entries(&rt, storage), 1);
        let freed = rt.collect();
        assert!(freed >= 2, "dead weak key and value should be swept");
        assert_eq!(
            weak_storage_object_entries(&rt, storage),
            0,
            "post-sweep weak collection cleanup must remove dead object-key entries"
        );
    });
}

#[test]
fn gc_weakmap_ephemeron_keeps_value_when_key_is_live() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.key = { marker: 1 };
            globalThis.wm = new WeakMap();
            (function () {
              let value = { payload: { marker: 2 } };
              wm.set(globalThis.key, value);
            })();
            0;
            "#,
        )
        .expect("weakmap live-key setup");

        rt.last_value = Value::Undefined;
        let gt = rt.global_object.unwrap();
        let wm = match rt.object_get(gt, "wm") {
            Value::Object(id) => id,
            other => panic!("wm not object: {other:?}"),
        };
        let key = match rt.object_get(gt, "key") {
            Value::Object(id) => id,
            other => panic!("key not object: {other:?}"),
        };
        let storage = storage_object(&rt, wm, "__map_data");
        let storage_key = map_storage_key(&Value::Object(key));
        let value = match rt.object_get(storage, &storage_key) {
            Value::Object(id) => id,
            other => panic!("weakmap value not object: {other:?}"),
        };
        let payload = match rt.object_get(value, "payload") {
            Value::Object(id) => id,
            other => panic!("weakmap payload not object: {other:?}"),
        };

        let _ = rt.collect();
        assert!(
            rt.heap.get(value).is_some(),
            "live weak key must keep its value live through the ephemeron fixpoint"
        );
        assert!(
            rt.heap.get(payload).is_some(),
            "ephemeron-marked value must trace its ordinary strong children"
        );
        assert_eq!(weak_storage_object_entries(&rt, storage), 1);
    });
}

#[test]
fn global_incremental_gc_records_weakmap_set_after_snapshot() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.key = { marker: 1 };
            globalThis.wm = new WeakMap();
            0;
            "#,
        )
        .expect("weakmap setup");
        rt.last_value = Value::Undefined;
        let gt = rt.global_object.expect("global object");
        let key = match rt.object_get(gt, "key") {
            Value::Object(id) => id,
            other => panic!("key not object: {other:?}"),
        };
        let wm = match rt.object_get(gt, "wm") {
            Value::Object(id) => id,
            other => panic!("wm not object: {other:?}"),
        };

        let value = rt.alloc_object(crate::value::Object::new_ordinary());

        rt.request_collect_from_allocation_pressure();
        let _ = rt.collect_at_safepoint_if_requested();
        assert!(
            rt.active_global_mark,
            "test requires an open global snapshot"
        );
        rt.current_this = Value::Object(wm);
        rt.map_proto_set_via(&[Value::Object(key), Value::Object(value)])
            .expect("WeakMap#set during global cycle");
        assert!(
            rt.incremental_global_ephemerons.contains(&(key, value)),
            "late WeakMap association must join the active ephemeron work set"
        );

        let mut complete = None;
        for _ in 0..512 {
            complete = rt.collect_at_safepoint_if_requested();
            if complete.is_some() {
                break;
            }
        }
        assert!(complete.is_some(), "global cycle must complete");
        assert!(
            rt.heap.get(value).is_some(),
            "live key must retain a value inserted after the snapshot"
        );
    });
}

#[test]
fn gc_weakmap_live_symbol_key_keeps_value() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.sym = Symbol("live");
            globalThis.wm = new WeakMap();
            (function () {
              let value = { payload: { marker: 2 } };
              wm.set(globalThis.sym, value);
            })();
            0;
            "#,
        )
        .expect("weakmap live-symbol setup");

        rt.last_value = Value::Undefined;
        let gt = rt.global_object.unwrap();
        let wm = match rt.object_get(gt, "wm") {
            Value::Object(id) => id,
            other => panic!("wm not object: {other:?}"),
        };
        let sym = rt.object_get(gt, "sym");
        let storage = storage_object(&rt, wm, "__map_data");
        let storage_key = map_storage_key(&sym);
        let value = match rt.object_get(storage, &storage_key) {
            Value::Object(id) => id,
            other => panic!("weakmap symbol-key value not object: {other:?}"),
        };
        let payload = match rt.object_get(value, "payload") {
            Value::Object(id) => id,
            other => panic!("weakmap symbol-key payload not object: {other:?}"),
        };

        let _ = rt.collect();
        assert!(
            rt.heap.get(value).is_some(),
            "live non-registered Symbol weak key must keep its value live"
        );
        assert!(
            rt.heap.get(payload).is_some(),
            "symbol-key value must trace ordinary strong children"
        );
        assert_eq!(
            weak_storage_payload_entries(&rt, storage),
            1,
            "live symbol-key entry should remain installed"
        );
    });
}

#[test]
fn gc_weakmap_dead_symbol_key_drops_entry() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.wm = new WeakMap();
            (function () {
              let sym = Symbol("dead");
              let value = { marker: 2 };
              wm.set(sym, value);
            })();
            0;
            "#,
        )
        .expect("weakmap dead-symbol setup");

        rt.last_value = Value::Undefined;
        let gt = rt.global_object.unwrap();
        let wm = match rt.object_get(gt, "wm") {
            Value::Object(id) => id,
            other => panic!("wm not object: {other:?}"),
        };
        let storage = storage_object(&rt, wm, "__map_data");

        assert_eq!(weak_storage_payload_entries(&rt, storage), 1);
        let freed = rt.collect();
        assert!(freed >= 1, "dead symbol-key value should be swept");
        assert_eq!(
            weak_storage_payload_entries(&rt, storage),
            0,
            "post-sweep weak collection cleanup must remove dead symbol-key entries"
        );
    });
}

#[test]
fn gc_weakmap_value_to_key_cycle_does_not_self_retain_dead_key() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.wm = new WeakMap();
            (function () {
              let key = { marker: 1 };
              let value = { marker: 2 };
              value.back = key;
              wm.set(key, value);
            })();
            0;
            "#,
        )
        .expect("weakmap dead-cycle setup");

        rt.last_value = Value::Undefined;
        let gt = rt.global_object.unwrap();
        let wm = match rt.object_get(gt, "wm") {
            Value::Object(id) => id,
            other => panic!("wm not object: {other:?}"),
        };
        let storage = storage_object(&rt, wm, "__map_data");

        let freed = rt.collect();
        assert!(freed >= 2, "dead weak cycle should not self-retain");
        assert_eq!(weak_storage_object_entries(&rt, storage), 0);
    });
}

#[test]
fn gc_weakset_drops_entry_when_value_collected() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.ws = new WeakSet();
            (function () {
              let value = { marker: 1 };
              ws.add(value);
            })();
            0;
            "#,
        )
        .expect("weakset setup");

        rt.last_value = Value::Undefined;
        let gt = rt.global_object.unwrap();
        let ws = match rt.object_get(gt, "ws") {
            Value::Object(id) => id,
            other => panic!("ws not object: {other:?}"),
        };
        let storage = storage_object(&rt, ws, "__set_data");

        assert_eq!(weak_storage_object_entries(&rt, storage), 1);
        let freed = rt.collect();
        assert!(freed >= 1, "dead weakset member should be swept");
        assert_eq!(weak_storage_object_entries(&rt, storage), 0);
    });
}

#[test]
fn gc_weakset_drops_entry_when_symbol_value_collected() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.ws = new WeakSet();
            (function () {
              let value = Symbol("weak-set-symbol");
              ws.add(value);
            })();
            0;
            "#,
        )
        .expect("weakset symbol setup");

        rt.last_value = Value::Undefined;
        let gt = rt.global_object.unwrap();
        let ws = match rt.object_get(gt, "ws") {
            Value::Object(id) => id,
            other => panic!("ws not object: {other:?}"),
        };
        let storage = storage_object(&rt, ws, "__set_data");

        assert_eq!(weak_storage_symbol_entries(&rt, storage), 1);
        let _ = rt.collect();
        assert_eq!(weak_storage_symbol_entries(&rt, storage), 0);
    });
}

#[test]
fn gc_finalization_registry_cleanup_runs_once_after_target_collection() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let mut rt = run_js_runtime(
                r#"
                globalThis.finalized = 0;
                globalThis.fr = new FinalizationRegistry(function (held) {
                  globalThis.finalized = globalThis.finalized + held.marker;
                });
                (function () {
                  let target = { marker: 1 };
                  let held = { marker: 7 };
                  fr.register(target, held);
                })();
                0;
                "#,
            )
            .expect("finalization registry setup");

            rt.last_value = Value::Undefined;
            let freed = rt.collect();
            assert!(freed >= 1, "dead finalization target should be swept");
            assert_eq!(
                rt.job_queue.microtask_count(),
                1,
                "dead target should enqueue exactly one cleanup job"
            );

            rt.run_to_completion().expect("cleanup job should run");
            let gt = rt.global_object.unwrap();
            assert!(
                matches!(rt.object_get(gt, "finalized"), Value::Number(n) if (n - 7.0).abs() < f64::EPSILON),
                "cleanup callback must receive the held value"
            );

            let _ = rt.collect();
            rt.run_to_completion().expect("second cleanup drain");
            assert!(
                matches!(rt.object_get(gt, "finalized"), Value::Number(n) if (n - 7.0).abs() < f64::EPSILON),
                "cleanup callback must fire once for a collected cell"
            );
        })
        .expect("spawn large-stack finalization cleanup runner")
        .join()
        .expect("large-stack finalization cleanup runner must not panic");
}

#[test]
fn gc_finalization_registry_unregister_suppresses_cleanup() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.finalized = 0;
            globalThis.fr = new FinalizationRegistry(function (_held) {
              globalThis.finalized = globalThis.finalized + 1;
            });
            (function () {
              let target = { marker: 1 };
              let token = { marker: 2 };
              fr.register(target, "held", token);
              globalThis.unregistered = fr.unregister(token);
            })();
            0;
            "#,
        )
        .expect("finalization registry unregister setup");

        rt.last_value = Value::Undefined;
        let _ = rt.collect();
        rt.run_to_completion().expect("cleanup drain");
        let gt = rt.global_object.unwrap();
        assert!(
            matches!(rt.object_get(gt, "unregistered"), Value::Boolean(true)),
            "unregister must report removed cells"
        );
        assert!(
            matches!(rt.object_get(gt, "finalized"), Value::Number(n) if n.abs() < f64::EPSILON),
            "unregistered cells must not enqueue cleanup callbacks"
        );
    });
}

#[test]
fn gc_finalization_registry_symbol_target_fires_once() {
    run_test_on_large_stack(|| {
        let mut rt = run_js_runtime(
            r#"
            globalThis.finalized = 0;
            globalThis.fr = new FinalizationRegistry(function (held) {
              globalThis.finalized = globalThis.finalized + held;
            });
            (function () {
              let target = Symbol("target");
              fr.register(target, 11);
            })();
            0;
            "#,
        )
        .expect("finalization registry symbol setup");

        rt.last_value = Value::Undefined;
        let _ = rt.collect();
        assert_eq!(
            rt.job_queue.microtask_count(),
            1,
            "dead symbol target should enqueue exactly one cleanup job"
        );

        rt.run_to_completion()
            .expect("symbol target cleanup job should run");
        let gt = rt.global_object.unwrap();
        assert!(
            matches!(rt.object_get(gt, "finalized"), Value::Number(n) if (n - 11.0).abs() < f64::EPSILON),
            "cleanup callback must receive the symbol target held value"
        );

        let _ = rt.collect();
        rt.run_to_completion()
            .expect("second symbol target cleanup drain");
        assert!(
            matches!(rt.object_get(gt, "finalized"), Value::Number(n) if (n - 11.0).abs() < f64::EPSILON),
            "symbol target cleanup callback must fire once"
        );
    });
}

#[test]
#[ignore = "R3/R2 chapter-close probe: intentionally builds large weak/finalization populations"]
fn gc_weak_finalization_close_phase_pause_probe() {
    let mut rt = Runtime::new();
    let owner = rt.allocate_realm();
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;

    let root = rt.alloc_object(crate::value::Object::new_ordinary());
    let weak_ref_count = 20_000usize;
    let weak_map_entry_count = 20_000usize;
    let weak_set_entry_count = 20_000usize;
    let finalization_count = 20_000usize;

    for i in 0..weak_ref_count {
        let weak_ref = rt.alloc_object(crate::value::Object::new_ordinary());
        let target = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.obj_mut(weak_ref)
            .set_own_internal("__weakref_target".into(), Value::Object(target));
        rt.object_set(root, format!("wr_{i}").into(), Value::Object(weak_ref));
        rt.register_weak_ref_object(weak_ref);
    }

    let weak_map = rt.alloc_object(crate::value::Object::new_ordinary());
    let weak_map_storage = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.set_engine_sentinel(weak_map, "__is_weakmap", Value::Boolean(true));
    rt.set_engine_sentinel(weak_map, "__map_data", Value::Object(weak_map_storage));
    rt.set_engine_sentinel(
        weak_map_storage,
        "__weak_collection_storage",
        Value::Boolean(true),
    );
    rt.object_set(root, "weak_map".into(), Value::Object(weak_map));
    rt.register_weak_collection_object(weak_map);
    for i in 0..weak_map_entry_count {
        let key = rt.alloc_object(crate::value::Object::new_ordinary());
        let value = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(
            weak_map_storage,
            map_storage_key(&Value::Object(key)),
            Value::Object(value),
        );
        rt.obj_mut(value)
            .set_own_internal("payload".into(), Value::Number(i as f64));
    }

    let weak_set = rt.alloc_object(crate::value::Object::new_ordinary());
    let weak_set_storage = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.set_engine_sentinel(weak_set, "__is_weakset", Value::Boolean(true));
    rt.set_engine_sentinel(weak_set, "__set_data", Value::Object(weak_set_storage));
    rt.set_engine_sentinel(
        weak_set_storage,
        "__weak_collection_storage",
        Value::Boolean(true),
    );
    rt.object_set(root, "weak_set".into(), Value::Object(weak_set));
    rt.register_weak_collection_object(weak_set);
    for _ in 0..weak_set_entry_count {
        let value = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(
            weak_set_storage,
            map_storage_key(&Value::Object(value)),
            Value::Boolean(true),
        );
    }

    let registry = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(root, "registry".into(), Value::Object(registry));
    for i in 0..finalization_count {
        let target = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.register_finalization_cell(
            registry,
            Value::Object(target),
            Value::Number(i as f64),
            None,
        );
    }

    rt.last_value = Value::Object(root);
    let roots = rt.enumerate_roots();
    let mark_start = std::time::Instant::now();
    rt.begin_owner_mark_for_collection(owner, roots);
    let mut mark_slices = 0usize;
    let mut max_mark_slice = std::time::Duration::ZERO;
    loop {
        let before = std::time::Instant::now();
        let processed =
            rt.step_owner_mark_for_collection(owner, GC_INCREMENTAL_OWNER_MARK_SLICE_BUDGET);
        let elapsed = before.elapsed();
        if processed == 0 {
            break;
        }
        mark_slices += 1;
        max_mark_slice = max_mark_slice.max(elapsed);
    }
    let mark_total = mark_start.elapsed();

    let mut sweep_state = rusty_js_gc::RealmSweepState::default();
    let mut sweep_slices = 0usize;
    let mut max_sweep_slice = std::time::Duration::ZERO;
    let sweep_start = std::time::Instant::now();
    loop {
        let before = std::time::Instant::now();
        let complete = rt.heap.sweep_marked_realm_slice(
            owner,
            GC_INCREMENTAL_OWNER_SWEEP_SLICE_BUDGET,
            &mut sweep_state,
        );
        let elapsed = before.elapsed();
        sweep_slices += 1;
        max_sweep_slice = max_sweep_slice.max(elapsed);
        if complete {
            break;
        }
    }
    let sweep_total = sweep_start.elapsed();

    let weak_ref_start = std::time::Instant::now();
    rt.clear_dead_weak_refs();
    let weak_ref_pause = weak_ref_start.elapsed();

    let weak_collection_start = std::time::Instant::now();
    rt.clear_dead_weak_collections();
    let weak_collection_pause = weak_collection_start.elapsed();

    let finalization_start = std::time::Instant::now();
    rt.enqueue_dead_finalization_cells();
    let finalization_pause = finalization_start.elapsed();
    rt.current_realm = prior;

    println!(
        "R3/R2 weak-finalization close gate: owner={owner} weak_refs={weak_ref_count} weakmap_entries={weak_map_entry_count} weakset_entries={weak_set_entry_count} finalization_cells={finalization_count} freed={} mark_slices={mark_slices} sweep_slices={sweep_slices} max_mark_slice_ms={:.3} max_sweep_slice_ms={:.3} mark_total_ms={:.3} sweep_total_ms={:.3} weakref_close_ms={:.3} weak_collection_close_ms={:.3} finalization_enqueue_ms={:.3} microtasks={}",
        sweep_state.freed,
        max_mark_slice.as_secs_f64() * 1000.0,
        max_sweep_slice.as_secs_f64() * 1000.0,
        mark_total.as_secs_f64() * 1000.0,
        sweep_total.as_secs_f64() * 1000.0,
        weak_ref_pause.as_secs_f64() * 1000.0,
        weak_collection_pause.as_secs_f64() * 1000.0,
        finalization_pause.as_secs_f64() * 1000.0,
        rt.job_queue.microtask_count(),
    );
    assert_eq!(
        sweep_state.freed,
        weak_ref_count + (weak_map_entry_count * 2) + weak_set_entry_count + finalization_count,
        "probe should sweep exactly the dead weak/finalization targets and weakmap values"
    );
    assert_eq!(rt.job_queue.microtask_count(), finalization_count);
}
