use super::{AgentId, RuntimeError};

pub(super) struct RuntimeAgentIdentity {
    agent_id: AgentId,
    owner_thread_id: std::thread::ThreadId,
}

impl RuntimeAgentIdentity {
    pub(super) fn new_default_for_current_thread() -> Self {
        Self {
            agent_id: AgentId::DEFAULT,
            owner_thread_id: std::thread::current().id(),
        }
    }

    pub(super) fn agent_id(&self) -> AgentId {
        self.agent_id
    }

    pub(super) fn agent_id_raw(&self) -> u64 {
        self.agent_id.raw()
    }

    pub(super) fn is_default_agent(&self) -> bool {
        self.agent_id == AgentId::DEFAULT
    }

    pub(super) fn set_agent_id(&mut self, agent_id: AgentId) {
        self.agent_id = agent_id;
    }

    pub(super) fn owner_thread_id(&self) -> std::thread::ThreadId {
        self.owner_thread_id
    }

    pub(super) fn is_owner_thread(&self) -> bool {
        std::thread::current().id() == self.owner_thread_id
    }

    pub(super) fn assert_owner_thread(&self, mouth: &str) -> Result<(), RuntimeError> {
        if self.is_owner_thread() {
            return Ok(());
        }
        Err(RuntimeError::TypeError(format!(
            "{mouth}: runtime capability used from non-owner thread"
        )))
    }
}

#[cfg(test)]
mod runtime_agent_identity_tests {
    use super::super::*;
    use crate::interp::array_method_helpers::runtime_array_push1_status;
    use std::cell::RefCell;

    thread_local! {
        static TEST_AGENT_ROOTS: RefCell<Vec<(AgentId, ObjectRef)>> = const { RefCell::new(Vec::new()) };
    }

    fn collect_test_agent_roots(rt: &Runtime, roots: &mut Vec<ObjectRef>) {
        let agent_id = rt.agent_id();
        TEST_AGENT_ROOTS.with(|registry| {
            for (owner, root) in registry.borrow().iter().copied() {
                if owner == agent_id {
                    roots.push(root);
                }
            }
        });
    }

    #[test]
    fn runtime_new_uses_default_agent_identity() {
        let rt = Runtime::new();

        assert_eq!(rt.agent_id(), AgentId::DEFAULT);
        assert_eq!(rt.agent_id_raw(), 0);
        assert!(rt.is_default_agent());
        assert!(rt.is_owner_thread());
        rt.assert_owner_thread("runtime-new-test")
            .expect("new runtime should be owned by current thread");
    }

    #[test]
    fn explicit_agent_identity_survives_run_to_completion() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(7));

        rt.enqueue_nexttick_rooted("agent-id-nexttick", Vec::new(), |rt| {
            assert_eq!(rt.agent_id(), AgentId::from_raw(7));
            rt.enqueue_microtask("agent-id-microtask", |rt| {
                assert_eq!(rt.agent_id_raw(), 7);
                Ok(())
            });
            Ok(())
        });
        rt.enqueue_macrotask("agent-id-macrotask", |rt| {
            assert_eq!(rt.agent_id(), AgentId::from_raw(7));
            Ok(())
        });

        rt.run_to_completion().expect("agent identity rung gate");
        assert_eq!(rt.agent_id(), AgentId::from_raw(7));
        assert!(!rt.is_default_agent());
        assert!(rt.is_owner_thread());
    }

    #[test]
    fn runtime_owner_thread_identity_is_construction_thread() {
        let main_rt = Runtime::new_with_agent_id(AgentId::from_raw(51));
        let main_owner = main_rt.owner_thread_id();
        assert_eq!(main_owner, std::thread::current().id());
        assert!(main_rt.is_owner_thread());

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let worker_rt = Runtime::new_with_agent_id(AgentId::from_raw(52));
            tx.send((std::thread::current().id(), worker_rt.owner_thread_id()))
                .expect("send worker owner thread id");
        })
        .join()
        .expect("worker runtime thread should join");
        let (worker_current, worker_owner) = rx.recv().expect("worker owner result");
        assert_eq!(worker_owner, worker_current);
        assert_ne!(
            main_owner, worker_owner,
            "runtimes constructed on different threads must expose distinct owner-thread coordinates"
        );
    }

    #[test]
    fn jit_allocation_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(53));
        let before = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            let object_result = runtime_new_object(0);
            let array_result = runtime_new_array();
            rusty_js_jit::clear_current_runtime();
            (object_result, array_result)
        });
        let (object_result, array_result) = worker.join().expect("wrong-thread JIT probe");

        assert_eq!(
            object_result, 0,
            "wrong-thread JIT object allocation helper must fail closed"
        );
        assert_eq!(
            array_result, 0,
            "wrong-thread JIT array allocation helper must fail closed"
        );
        assert_eq!(
            rt.heap.live_count(),
            before,
            "wrong-thread JIT allocation helpers must not mutate the owner heap"
        );
    }

    #[test]
    fn jit_static_init_mutation_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(54));
        let arr = rt.alloc_object(crate::value::Object::new_array());
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let arr_payload = arr.0 as i64;

        std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            runtime_initindex_on_array(arr_payload, 0, 1, 99.0);

            runtime_initprop_object_on_object(arr_payload, 0, arr_payload);
            runtime_initprop_null_on_object(arr_payload, 0);
            rusty_js_jit::clear_current_runtime();
        })
        .join()
        .expect("wrong-thread static init JIT probe");

        assert!(
            matches!(rt.object_get(arr, "0"), Value::Undefined),
            "wrong-thread JIT initindex helper must not mutate the owner heap"
        );
        assert!(
            matches!(rt.object_get(arr, ""), Value::Undefined),
            "wrong-thread JIT initprop helpers must fail before property mutation"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT static-init helpers must not allocate"
        );
    }

    #[test]
    fn jit_property_read_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(55));
        let receiver = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(receiver, "x".into(), Value::Number(7.0));
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let receiver_payload = receiver.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            rusty_js_jit::clear_current_proto();
            let number_result = runtime_getprop_on_object(receiver_payload, 0);
            let object_result = runtime_getprop_object_on_object(receiver_payload, 0);
            let object_or_null_result =
                runtime_getprop_object_or_null_on_object(receiver_payload, 0);
            let truthy_result = runtime_getprop_truthy_on_object(receiver_payload, 0);
            let strict_eq_result =
                runtime_string_prop_strict_eq(receiver_payload, receiver_payload, 0);
            rusty_js_jit::clear_current_runtime();
            (
                number_result,
                object_result,
                object_or_null_result,
                truthy_result,
                strict_eq_result,
            )
        });
        let (number_result, object_result, object_or_null_result, truthy_result, strict_eq_result) =
            worker.join().expect("wrong-thread JIT property-read probe");

        assert_eq!(number_result, 0);
        assert_eq!(object_result, 0);
        assert_eq!(object_or_null_result, 0);
        assert_eq!(truthy_result, 0.0);
        assert_eq!(strict_eq_result, 0.0);
        assert!(
            matches!(rt.object_get(receiver, "x"), Value::Number(n) if n == 7.0),
            "wrong-thread JIT property-read helpers must not mutate object state"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT property-read helpers must not allocate"
        );
    }

    #[test]
    fn jit_cwc_mwor_read_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(56));
        let receiver = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(receiver, "name".into(), Value::Number(11.0));
        rt.object_set(receiver, "length".into(), Value::Number(5.0));
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let receiver_payload = receiver.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            rusty_js_jit::clear_current_proto();
            let string_len = runtime_cwc_string_prop_len(receiver_payload, 0);
            let bool_num = runtime_cwc_boolean_prop_as_number(receiver_payload, 0);
            let mwor = runtime_mwor_getprop_on_object(receiver_payload, 0);
            let object_len = runtime_object_length(receiver_payload);
            rusty_js_jit::clear_current_runtime();
            (string_len, bool_num, mwor, object_len)
        });
        let (string_len, bool_num, mwor, object_len) =
            worker.join().expect("wrong-thread JIT CWC/MWOR probe");

        assert!(string_len.is_nan());
        assert_eq!(bool_num, 0.0);
        assert_eq!(mwor, 0);
        assert!(object_len.is_nan());
        assert!(
            matches!(rt.object_get(receiver, "name"), Value::Number(n) if n == 11.0),
            "wrong-thread JIT CWC/MWOR helpers must not mutate object state"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT CWC/MWOR helpers must not allocate"
        );
    }

    #[test]
    fn jit_property_write_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(57));
        let receiver = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(receiver, "x".into(), Value::Number(1.0));
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.array_packed_all_safe_i64 = true;
        array.dense_doubles.push(2.0);
        let array_id = rt.alloc_object(array);
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let receiver_payload = receiver.0 as i64;
        let array_payload = array_id.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            rusty_js_jit::clear_current_proto();
            runtime_setprop_on_object(receiver_payload, 0, 99.0);
            runtime_setprop_fresh_data_add_on_object(receiver_payload, 0, 99.0);
            runtime_mwor_setprop_on_object(receiver_payload, 0, 99.0);
            runtime_setindex_on_object(array_payload, 0, 99.0);
            runtime_setglobal_var(0, 99.0);
            let ic_get = runtime_ic_fast_get(receiver_payload, 0, 0);
            let ic_set = runtime_ic_fast_set(receiver_payload, 0, 0, 99.0);
            runtime_ic_observe(0, receiver_payload, 0);
            rusty_js_jit::clear_current_runtime();
            (ic_get, ic_set)
        });
        let (ic_get, ic_set) = worker
            .join()
            .expect("wrong-thread JIT property-write probe");

        assert_eq!(ic_get, rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL);
        assert_eq!(ic_set, rusty_js_jit::deopt::IC_FAST_MISS_SENTINEL);
        assert!(
            matches!(rt.object_get(receiver, "x"), Value::Number(n) if n == 1.0),
            "wrong-thread JIT property-write helpers must not mutate object state"
        );
        assert_eq!(
            rt.obj(array_id).dense_doubles.first().copied(),
            Some(2.0),
            "wrong-thread JIT setindex helper must not mutate dense storage"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT property-write helpers must not allocate"
        );
    }

    #[test]
    fn jit_setindex_helper_fills_plain_inbounds_array_hole_only() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(59));
        let mut array = crate::value::Object::new_array();
        array.array_dense = false;
        array.array_packed = false;
        let array_id = rt.alloc_object(array);
        rt.object_set(array_id, "length".into(), Value::Number(20.0));

        let rt_ptr = &mut rt as *mut Runtime as usize;
        rusty_js_jit::set_current_runtime(rt_ptr);
        rusty_js_jit::clear_current_proto();
        runtime_setindex_on_object(array_id.0 as i64, 10, 42.0);
        rusty_js_jit::clear_current_runtime();

        assert!(
            matches!(rt.object_get(array_id, "10"), Value::Number(n) if n == 42.0),
            "JIT setindex helper should fill a plain in-bounds array hole"
        );
        assert!(
            matches!(rt.object_get(array_id, "length"), Value::Number(n) if n == 20.0),
            "in-bounds hole fill must not grow array length"
        );

        let proto = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.obj_mut(proto).dict_mut().insert(
            crate::value::PropertyKey::String("10".to_string()),
            crate::value::PropertyDescriptor {
                value: Value::Number(7.0),
                writable: true,
                enumerable: true,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
        let mut inherited = crate::value::Object::new_array();
        inherited.array_dense = false;
        inherited.array_packed = false;
        inherited.proto = Some(proto);
        let inherited_id = rt.alloc_object(inherited);
        rt.object_set(inherited_id, "length".into(), Value::Number(20.0));

        let rt_ptr = &mut rt as *mut Runtime as usize;
        rusty_js_jit::set_current_runtime(rt_ptr);
        rusty_js_jit::clear_current_proto();
        runtime_setindex_on_object(inherited_id.0 as i64, 10, 99.0);
        rusty_js_jit::clear_current_runtime();

        assert!(
            !rt.obj(inherited_id).has_own_str("10"),
            "JIT setindex helper must deopt when the prototype may resolve the index"
        );
    }

    #[test]
    fn jit_direct_value_store_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(58));
        let callee = rt.alloc_object(crate::value::Object::new_ordinary());
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let callee_payload = callee.0 as i64;
        let cell = crate::value::new_upvalue_cell(Value::Number(3.0));
        let cell_ptr = std::rc::Rc::as_ptr(&cell) as i64;
        let arg0 = Value::Number(1.0);
        let arg1 = Value::Number(2.0);
        let arg2 = Value::Number(3.0);
        let arg3 = Value::Number(4.0);
        let arg0_ptr = &arg0 as *const Value as i64;
        let arg1_ptr = &arg1 as *const Value as i64;
        let arg2_ptr = &arg2 as *const Value as i64;
        let arg3_ptr = &arg3 as *const Value as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            let direct0 = runtime_call_direct0_value_store_dead(callee_payload, cell_ptr);
            let direct4 = runtime_call_direct4_value_store_dead(
                callee_payload,
                cell_ptr,
                arg0_ptr,
                arg1_ptr,
                arg2_ptr,
                arg3_ptr,
            );
            let direct4_lanes = runtime_call_direct4_value_store_dead_lanes(
                callee_payload,
                cell_ptr,
                CALL_DIRECT4_LANE_NUMBER,
                1.0,
                CALL_DIRECT4_LANE_NUMBER,
                2.0,
                CALL_DIRECT4_LANE_NUMBER,
                3.0,
                CALL_DIRECT4_LANE_NUMBER,
                4.0,
            );
            rusty_js_jit::clear_current_runtime();
            (direct0, direct4, direct4_lanes)
        });
        let (direct0, direct4, direct4_lanes) = worker
            .join()
            .expect("wrong-thread JIT direct value-store probe");

        assert_eq!(direct0, -1);
        assert_eq!(direct4, -1);
        assert_eq!(direct4_lanes, -1);
        assert!(
            matches!(*cell.borrow(), Value::Number(n) if n == 3.0),
            "wrong-thread JIT direct value-store helpers must not mutate captured cells"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT direct value-store helpers must not allocate"
        );
    }

    #[test]
    fn jit_direct1_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(59));
        let callee = rt.alloc_object(crate::value::Object::new_ordinary());
        let receiver = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(receiver, "marker".into(), Value::Number(9.0));
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let callee_payload = callee.0 as i64;
        let receiver_payload = receiver.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            let direct1 = runtime_call_direct1(callee_payload, 7.0);
            let indexed = runtime_call_indexed_direct1(receiver_payload, callee_payload, 7.0);
            rusty_js_jit::clear_current_runtime();
            (direct1, indexed)
        });
        let (direct1, indexed) = worker.join().expect("wrong-thread JIT direct1 probe");

        assert_eq!(direct1, 0.0);
        assert_eq!(indexed, 0.0);
        assert!(
            matches!(rt.object_get(receiver, "marker"), Value::Number(n) if n == 9.0),
            "wrong-thread JIT direct1 helpers must not mutate receiver state"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT direct1 helpers must not allocate"
        );
    }

    #[test]
    fn jit_direct_numeric_objret_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(60));
        let callee = rt.alloc_object(crate::value::Object::new_ordinary());
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let callee_payload = callee.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            let direct1_void = runtime_call_direct1_void(callee_payload, 1.0);
            let direct0_objret = runtime_call_direct0_objret(callee_payload);
            let direct0 = runtime_call_direct0(callee_payload);
            let direct1_objret_nonnull =
                runtime_call_direct1_objret_nonnull_guard(callee_payload, 1.0);
            let direct1_objret = runtime_call_direct1_objret(callee_payload, 1.0);
            rusty_js_jit::clear_current_runtime();
            (
                direct1_void,
                direct0_objret,
                direct0,
                direct1_objret_nonnull,
                direct1_objret,
            )
        });
        let (direct1_void, direct0_objret, direct0, direct1_objret_nonnull, direct1_objret) =
            worker
                .join()
                .expect("wrong-thread JIT direct numeric/objret probe");

        assert_eq!(direct1_void, 0.0);
        assert_eq!(direct0_objret, 0);
        assert_eq!(direct0, 0.0);
        assert_eq!(direct1_objret_nonnull, 0);
        assert_eq!(direct1_objret, 0);
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT direct numeric/objret helpers must not allocate"
        );
    }

    #[test]
    fn jit_direct_object_arg_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(61));
        let callee = rt.alloc_object(crate::value::Object::new_ordinary());
        let arg0 = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(arg0, "marker".into(), Value::Number(13.0));
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let callee_payload = callee.0 as i64;
        let arg0_payload = arg0.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            let call1_obj = runtime_call_direct1_obj(callee_payload, arg0_payload);
            let call2_obj_num = runtime_call_direct2_obj_num(callee_payload, arg0_payload, 2.0);
            let call2_obj_num_void =
                runtime_call_direct2_obj_num_void(callee_payload, arg0_payload, 2.0);
            let call1_obj_objret = runtime_call_direct1_obj_objret(callee_payload, arg0_payload);
            let call2_obj_num_objret =
                runtime_call_direct2_obj_num_objret(callee_payload, arg0_payload, 2.0);
            let call2_num_num = runtime_call_direct2_num_num(callee_payload, 1.0, 2.0);
            rusty_js_jit::clear_current_runtime();
            (
                call1_obj,
                call2_obj_num,
                call2_obj_num_void,
                call1_obj_objret,
                call2_obj_num_objret,
                call2_num_num,
            )
        });
        let (
            call1_obj,
            call2_obj_num,
            call2_obj_num_void,
            call1_obj_objret,
            call2_obj_num_objret,
            call2_num_num,
        ) = worker
            .join()
            .expect("wrong-thread JIT direct object-arg probe");

        assert_eq!(call1_obj, 0.0);
        assert_eq!(call2_obj_num, 0.0);
        assert_eq!(call2_obj_num_void, -1);
        assert_eq!(call1_obj_objret, 0);
        assert_eq!(call2_obj_num_objret, 0);
        assert_eq!(call2_num_num, 0.0);
        assert!(
            matches!(rt.object_get(arg0, "marker"), Value::Number(n) if n == 13.0),
            "wrong-thread JIT direct object-arg helpers must not mutate argument objects"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT direct object-arg helpers must not allocate"
        );
    }

    #[test]
    fn jit_direct_predicate_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(62));
        let callee = rt.alloc_object(crate::value::Object::new_ordinary());
        let lhs = rt.alloc_object(crate::value::Object::new_ordinary());
        let rhs = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(lhs, "marker".into(), Value::Number(21.0));
        rt.object_set(rhs, "marker".into(), Value::Number(22.0));
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let callee_payload = callee.0 as i64;
        let lhs_payload = lhs.0 as i64;
        let rhs_payload = rhs.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            rusty_js_jit::clear_current_proto();
            let obj_obj =
                runtime_call_direct2_obj_obj_predicate(callee_payload, lhs_payload, rhs_payload);
            let aria = runtime_aria_parent_predicate_fusion(
                callee_payload,
                callee_payload,
                lhs_payload,
                rhs_payload,
                0,
                1,
                2,
            );
            let prop =
                runtime_call_direct2_prop_predicate(callee_payload, lhs_payload, rhs_payload, 0);
            rusty_js_jit::clear_current_runtime();
            (obj_obj, aria, prop)
        });
        let (obj_obj, aria, prop) = worker
            .join()
            .expect("wrong-thread JIT direct predicate probe");

        assert_eq!(obj_obj, -1);
        assert_eq!(aria, -1);
        assert_eq!(prop, -1);
        assert!(
            matches!(rt.object_get(lhs, "marker"), Value::Number(n) if n == 21.0),
            "wrong-thread JIT predicate helpers must not mutate lhs object"
        );
        assert!(
            matches!(rt.object_get(rhs, "marker"), Value::Number(n) if n == 22.0),
            "wrong-thread JIT predicate helpers must not mutate rhs object"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT predicate helpers must not allocate"
        );
    }

    #[test]
    fn jit_host_method_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(63));
        let receiver = rt.alloc_object(crate::value::Object::new_ordinary());
        let callee = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(receiver, "marker".into(), Value::Number(31.0));
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let receiver_payload = receiver.0 as i64;
        let callee_payload = callee.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            rusty_js_jit::clear_current_proto();
            let method1_obj = runtime_host_method1_objret(receiver_payload, 0, 1.0);
            let method2_obj = runtime_host_method2_objret(receiver_payload, 0, 1.0, 2.0);
            let method0_num = runtime_host_method0_numret(0);
            let method1_num =
                runtime_host_method1_numret(receiver_payload, 0, 1.0f64.to_bits() as i64);
            let method1_str = runtime_host_method1_string(receiver_payload, 0, 1.0);
            let method2_str = runtime_host_method2_string(receiver_payload, 0, 1.0, 2.0);
            let method4_str = runtime_host_method4_string(receiver_payload, 0, 1.0, 2.0, 3.0, 4.0);
            let global_obj = runtime_host_global_object(0, 1);
            let prop_str = runtime_host_object_prop_string(receiver_payload, 0);
            let prop_num = runtime_host_object_prop_numret(receiver_payload, 0);
            let object_method0 = runtime_host_object_method0_string(receiver_payload, 0);
            let object_method1 = runtime_host_object_method1_string(receiver_payload, 0, 1.0);
            let construct = runtime_host_construct1_objret(callee_payload, 1.0);
            rusty_js_jit::clear_current_runtime();
            (
                method1_obj,
                method2_obj,
                method0_num,
                method1_num,
                method1_str,
                method2_str,
                method4_str,
                global_obj,
                prop_str,
                prop_num,
                object_method0,
                object_method1,
                construct,
            )
        });
        let (
            method1_obj,
            method2_obj,
            method0_num,
            method1_num,
            method1_str,
            method2_str,
            method4_str,
            global_obj,
            prop_str,
            prop_num,
            object_method0,
            object_method1,
            construct,
        ) = worker.join().expect("wrong-thread JIT host-method probe");

        assert_eq!(method1_obj, 0);
        assert_eq!(method2_obj, 0);
        assert!(method0_num.is_nan());
        assert!(method1_num.is_nan());
        assert!(method1_str.is_nan());
        assert!(method2_str.is_nan());
        assert!(method4_str.is_nan());
        assert_eq!(global_obj, 0);
        assert!(prop_str.is_nan());
        assert!(prop_num.is_nan());
        assert!(object_method0.is_nan());
        assert!(object_method1.is_nan());
        assert_eq!(construct, 0);
        assert!(
            matches!(rt.object_get(receiver, "marker"), Value::Number(n) if n == 31.0),
            "wrong-thread JIT host-method helpers must not mutate receiver state"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT host-method helpers must not allocate"
        );
    }

    #[test]
    fn jit_buffer_typed_array_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(64));
        let receiver = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(receiver, "marker".into(), Value::Number(41.0));
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let receiver_payload = receiver.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            let write_u32be_f64 =
                runtime_buffer_write_u32be(receiver_payload, 0x01020304 as f64, 0.0);
            let write_u32be =
                runtime_buffer_write_u32be_u32_offset(receiver_payload, 0x01020304, 0);
            let write_u32le =
                runtime_buffer_write_u32le_u32_offset(receiver_payload, 0x01020304, 0);
            let write_u8 = runtime_buffer_write_u8_u32_offset(receiver_payload, 0x7f, 0);
            let write_u16be = runtime_buffer_write_u16be_u32_offset(receiver_payload, 0x7fff, 0);
            let write_u16le = runtime_buffer_write_u16le_u32_offset(receiver_payload, 0x7fff, 0);
            let read_u32be_f64 = runtime_buffer_read_u32be(receiver_payload, 0.0);
            let read_u8 = runtime_buffer_read_u8_integer_offset(receiver_payload, 0);
            let read_u16be = runtime_buffer_read_u16be_integer_offset(receiver_payload, 0);
            let read_u16le = runtime_buffer_read_u16le_integer_offset(receiver_payload, 0);
            let read_u32be = runtime_buffer_read_u32be_integer_offset(receiver_payload, 0);
            let read_u32le = runtime_buffer_read_u32le_integer_offset(receiver_payload, 0);
            let read_i32be = runtime_buffer_read_i32be_integer_offset(receiver_payload, 0);
            let data_ptr = runtime_typed_array_data_ptr(receiver_payload);
            let len = runtime_typed_array_len(receiver_payload);
            let kind = runtime_typed_array_kind(receiver_payload);
            let epoch = runtime_buffer_backing_epoch(receiver_payload);
            rusty_js_jit::clear_current_runtime();
            (
                write_u32be_f64,
                write_u32be,
                write_u32le,
                write_u8,
                write_u16be,
                write_u16le,
                read_u32be_f64,
                read_u8,
                read_u16be,
                read_u16le,
                read_u32be,
                read_u32le,
                read_i32be,
                data_ptr,
                len,
                kind,
                epoch,
            )
        });
        let (
            write_u32be_f64,
            write_u32be,
            write_u32le,
            write_u8,
            write_u16be,
            write_u16le,
            read_u32be_f64,
            read_u8,
            read_u16be,
            read_u16le,
            read_u32be,
            read_u32le,
            read_i32be,
            data_ptr,
            len,
            kind,
            epoch,
        ) = worker
            .join()
            .expect("wrong-thread JIT Buffer/TypedArray probe");

        assert!(write_u32be_f64.is_nan());
        assert!(write_u32be.is_nan());
        assert!(write_u32le.is_nan());
        assert!(write_u8.is_nan());
        assert!(write_u16be.is_nan());
        assert!(write_u16le.is_nan());
        assert!(read_u32be_f64.is_nan());
        assert!(read_u8.is_nan());
        assert!(read_u16be.is_nan());
        assert!(read_u16le.is_nan());
        assert!(read_u32be.is_nan());
        assert!(read_u32le.is_nan());
        assert!(read_i32be.is_nan());
        assert_eq!(data_ptr, 0);
        assert_eq!(len, -1);
        assert_eq!(kind, 0);
        assert_eq!(epoch, -1);
        assert!(
            matches!(rt.object_get(receiver, "marker"), Value::Number(n) if n == 41.0),
            "wrong-thread JIT Buffer/TypedArray helpers must not mutate receiver state"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT Buffer/TypedArray helpers must not allocate"
        );
    }

    #[test]
    fn jit_array_index_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(65));
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.array_packed_all_safe_i64 = true;
        array.dense_doubles.push(51.0);
        let object_value = rt.alloc_object(crate::value::Object::new_ordinary());
        array.dense_elements.push(Value::Object(object_value));
        let array_id = rt.alloc_object(array);
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let array_payload = array_id.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            let numeric = runtime_getindex_on_object(array_payload, 0);
            let object = runtime_getindex_obj_on_object(array_payload, 0);
            let epoch = runtime_indexed_prototype_epoch();
            rusty_js_jit::clear_current_runtime();
            (numeric, object, epoch)
        });
        let (numeric, object, epoch) = worker.join().expect("wrong-thread JIT array-index probe");

        assert!(numeric.is_nan());
        assert_eq!(object, 0);
        assert_eq!(epoch, 1);
        assert_eq!(
            rt.obj(array_id).dense_doubles.first().copied(),
            Some(51.0),
            "wrong-thread JIT getindex helper must not read/mutate dense double state"
        );
        assert!(
            matches!(rt.obj(array_id).dense_elements.first(), Some(Value::Object(id)) if *id == object_value),
            "wrong-thread JIT object-index helper must not read/mutate dense element state"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread JIT array-index helpers must not allocate"
        );
    }

    #[test]
    fn jit_indexed_builtin_helpers_reject_non_owner_runtime_tls() {
        let mut rt = Runtime::new_with_agent_id(AgentId::from_raw(66));
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.array_packed = true;
        array.array_packed_all_safe_i64 = true;
        array.dense_doubles.push(61.0);
        array
            .dense_elements
            .push(Value::String(Rc::new(crate::value::JsString::from("x"))));
        let array_id = rt.alloc_object(array);
        let receiver = rt.alloc_object(crate::value::Object::new_ordinary());
        rt.object_set(receiver, "marker".into(), Value::Number(67.0));
        let before_live = rt.heap.live_count();
        let rt_ptr = &mut rt as *mut Runtime as usize;
        let array_payload = array_id.0 as i64;
        let receiver_payload = receiver.0 as i64;

        let worker = std::thread::spawn(move || {
            rusty_js_jit::set_current_runtime(rt_ptr);
            let string_index = runtime_getindex_string_on_object(array_payload, 0);
            let regexp_exec = runtime_ic_regexp_exec(receiver_payload, f64::NAN);
            let regexp_exec_global =
                runtime_ic_regexp_exec_global_object_or_null(receiver_payload, f64::NAN);
            let to_number = runtime_to_number_index(array_payload, 0);
            let join = runtime_array_join_owned_result(array_payload, f64::NAN);
            let push_num = runtime_array_push1(array_payload, 99.0);
            let push_num_status = runtime_array_push1_status(array_payload, 99.0);
            let push_obj = runtime_array_push1_obj(array_payload, receiver_payload);
            let pop = runtime_array_pop(array_payload);
            let is_array = runtime_array_is_array(array_payload);
            rusty_js_jit::clear_current_runtime();
            (
                string_index,
                regexp_exec,
                regexp_exec_global,
                to_number,
                join,
                push_num,
                push_num_status,
                push_obj,
                pop,
                is_array,
            )
        });
        let (
            string_index,
            regexp_exec,
            regexp_exec_global,
            to_number,
            join,
            push_num,
            push_num_status,
            push_obj,
            pop,
            is_array,
        ) = worker
            .join()
            .expect("wrong-thread JIT indexed builtin probe");

        assert!(string_index.is_nan());
        assert_eq!(regexp_exec, rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL);
        assert_eq!(
            regexp_exec_global,
            rusty_js_jit::deopt::REGEXP_EXEC_DEOPT_SENTINEL
        );
        assert!(to_number.is_nan());
        assert!(join.is_nan());
        assert!(push_num.is_nan());
        assert_eq!(
            push_num_status,
            rusty_js_jit::deopt::encode_counted_call_region_failure(
                rusty_js_jit::deopt::COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
                0,
            )
            .expect("shared pre-commit status must encode")
        );
        assert!(push_obj.is_nan());
        assert!(pop.is_nan());
        assert!(is_array.is_nan());
        assert_eq!(
            rt.obj(array_id).dense_doubles.as_slice(),
            &[61.0],
            "wrong-thread indexed builtin helpers must not mutate packed doubles"
        );
        assert!(
            matches!(rt.object_get(receiver, "marker"), Value::Number(n) if n == 67.0),
            "wrong-thread indexed builtin helpers must not mutate receiver state"
        );
        assert_eq!(
            rt.heap.live_count(),
            before_live,
            "wrong-thread indexed builtin helpers must not allocate"
        );
    }

    #[test]
    fn agent_wake_before_wait_is_not_lost() {
        let rt = Runtime::new_with_agent_id(AgentId::from_raw(17));
        let before = rt.agent_wake_generation();

        rt.wake_agent();

        assert!(
            rt.wait_agent_wake_timeout(before, std::time::Duration::from_millis(50)),
            "wake emitted before wait must advance the generation"
        );
    }

    #[test]
    fn agent_wake_during_wait_unparks_runtime() {
        let rt = Runtime::new_with_agent_id(AgentId::from_raw(18));
        let wake = rt.agent_wake_handle();
        let before = rt.agent_wake_generation();

        let worker = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let (lock, cv) = &*wake;
            let mut generation = lock.lock().expect("agent wake lock");
            *generation = generation.wrapping_add(1);
            cv.notify_all();
        });

        assert!(
            rt.wait_agent_wake_timeout(before, std::time::Duration::from_secs(1)),
            "wake emitted during wait must unpark the owner runtime"
        );
        worker.join().expect("wake worker");
    }

    #[test]
    fn host_root_source_receives_collecting_runtime_identity() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(host_root_source_receives_collecting_runtime_identity_impl)
            .expect("spawn large-stack host root source identity probe")
            .join()
            .expect("host root source identity probe completed");
    }

    fn host_root_source_receives_collecting_runtime_identity_impl() {
        TEST_AGENT_ROOTS.with(|registry| registry.borrow_mut().clear());

        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(31));
        rt_a.install_intrinsics();
        let root_a = rt_a.alloc_object(Object::new_ordinary());
        let root_b = rt_a.alloc_object(Object::new_ordinary());
        rt_a.register_root_source(collect_test_agent_roots);

        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(32));
        rt_b.install_intrinsics();
        rt_b.register_root_source(collect_test_agent_roots);

        TEST_AGENT_ROOTS.with(|registry| {
            registry
                .borrow_mut()
                .extend([(rt_a.agent_id(), root_a), (rt_b.agent_id(), root_b)]);
        });

        let roots_a = rt_a.enumerate_roots();
        assert!(roots_a.contains(&root_a));
        assert!(
            !roots_a.contains(&root_b),
            "agent A's root provider view must not collect agent B roots"
        );

        let roots_b = rt_b.enumerate_roots();
        assert!(roots_b.contains(&root_b));
        assert!(
            !roots_b.contains(&root_a),
            "agent B's root provider view must not collect agent A roots"
        );

        TEST_AGENT_ROOTS.with(|registry| registry.borrow_mut().clear());
    }
}
