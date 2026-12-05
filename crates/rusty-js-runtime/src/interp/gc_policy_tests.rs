use super::{Frame, Runtime, Value, GC_STRESS_AUTO_COLLECTION_ALLOC_INTERVAL};

#[test]
fn gc_request_collects_at_frame_safe_point() {
    let mut rt = Runtime::new();
    let rooted = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    let module = rusty_js_bytecode::compile_module("0;").expect("compile safepoint probe");
    let mut frame = Frame::new_module(&module);
    frame.locals.push(Value::Object(rooted));

    rt.request_collect();
    let result = rt.run_frame(&mut frame);

    assert!(result.is_ok(), "safepoint probe frame must complete");
    assert!(
        !rt.collect_requested,
        "safe-point collection must consume the request"
    );
    assert!(
        rt.heap.get(rooted).is_some(),
        "frame-local object must survive requested safe-point collection"
    );
    assert!(
        rt.heap.get(dead).is_none(),
        "unrooted object should be swept by the requested collection"
    );
}

#[test]
fn queued_rooted_microtask_does_not_suppress_safe_point_collection() {
    let mut rt = Runtime::new();
    let rooted = rt.alloc_object(crate::value::Object::new_ordinary());
    let dead = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.enqueue_microtask_rooted("gc-policy-queued-root", vec![rooted], |_| Ok(()));

    let module = rusty_js_bytecode::compile_module("0;").expect("compile queued-job probe");
    let mut frame = Frame::new_module(&module);
    rt.request_collect();
    let result = rt.run_frame(&mut frame);

    assert!(result.is_ok(), "queued-job safepoint frame must complete");
    assert!(
        !rt.collect_requested,
        "a queued rooted job must not suppress the requested safepoint collection"
    );
    assert!(
        rt.heap.get(rooted).is_some(),
        "a queued job's declared root must survive the collection"
    );
    assert!(
        rt.heap.get(dead).is_none(),
        "unreachable allocation must be swept even while the rooted job is pending"
    );
    assert_eq!(
        rt.job_queue.microtask_count(),
        1,
        "the probe job stays pending"
    );
}

#[test]
fn allocation_pressure_requests_safe_point_collection_without_collecting() {
    let mut rt = Runtime::new();
    let before = rt.heap.live_count();
    for _ in 0..1024 {
        rt.alloc_object(crate::value::Object::new_ordinary());
    }

    assert!(
        rt.collect_requested,
        "allocation pressure must request the safe-point collector"
    );
    assert_eq!(
        rt.heap.live_count(),
        before + 1024,
        "allocation must not synchronously collect inside alloc_object"
    );
}

#[test]
fn gc_stress_auto_collection_waits_for_bounded_heap_allocation_progress() {
    let mut rt = Runtime::new();
    let owner = rt.allocate_realm();
    rt.realms[owner].independent_gc_allowed = true;
    let prior = rt.current_realm;
    rt.current_realm = owner;
    rt.gc_stress = true;
    rt.gc_stress_last_alloc_count = rt.heap.alloc_count();

    assert_eq!(
        rt.collect_at_safepoint_if_requested(),
        None,
        "automatic stress collection should not repeat without heap allocation progress"
    );

    let mut dead = Vec::new();
    for _ in 0..GC_STRESS_AUTO_COLLECTION_ALLOC_INTERVAL - 1 {
        dead.push(rt.alloc_object(crate::value::Object::new_ordinary()));
    }
    assert_eq!(
        rt.collect_at_safepoint_if_requested(),
        None,
        "automatic stress collection should wait for the bounded allocation cadence"
    );

    dead.push(rt.alloc_object(crate::value::Object::new_ordinary()));
    let result = rt.collect_at_safepoint_if_requested();
    rt.current_realm = prior;

    assert_eq!(
        result,
        Some(GC_STRESS_AUTO_COLLECTION_ALLOC_INTERVAL),
        "the bounded allocation cadence should arm the next automatic stress collection"
    );
    for id in dead {
        assert!(
            rt.heap.get(id).is_none(),
            "the allocation-armed stress collection should still sweep unreachable objects"
        );
    }
}
