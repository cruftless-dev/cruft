use super::*;
use rusty_js_bytecode::op::{encode_op, Op};

#[test]
fn pending_side_effect_error_is_returned_once_before_execution() {
    let module = rusty_js_bytecode::compile_module("globalThis.pendingErrorProbe = 42;")
        .expect("compile probe");
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.lejit_side_effect_call_error = Some(RuntimeError::Unimplemented(
        "pending side-effect test".into(),
    ));

    let result = rt.run_module(&module);
    assert!(
        matches!(result, Err(RuntimeError::Unimplemented(ref message)) if message == "pending side-effect test")
    );
    assert!(rt.lejit_side_effect_call_error.is_none());
    rt.run_module(&module)
        .expect("consumed error must not recur");
}

#[test]
fn osr_disabled_backedge_still_polls_interrupt_fuel() {
    let module = rusty_js_bytecode::compile_module("while (true) {}").expect("compile loop");
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.osr_disabled = true;
    rt.enable_fuel(1);
    rt.request_interrupt();
    assert!(matches!(
        rt.run_module(&module),
        Err(RuntimeError::Interrupted)
    ));
}

#[test]
fn indexed_local_reads_respect_deterministic_step_budget() {
    let module = rusty_js_bytecode::compile_module(
        "let values = [11, 22]; let i = 0; let total = 0; globalThis.indexBudgetCount = 0; while (i < 1000) { total += values[i % 2]; i++; globalThis.indexBudgetCount = i; } globalThis.indexBudgetResult = total;",
    )
    .expect("compile indexed read probe");
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    let limited = rt.run_with_step_budget(100, |rt| rt.run_module(&module));
    assert!(matches!(
        limited,
        Err(RuntimeError::StepBudgetExceeded {
            limit: 100,
            attempted: 101
        })
    ));
    assert!(matches!(rt.global_get("indexBudgetCount"), Value::Number(n) if n > 0.0 && n < 1000.0));

    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.run_with_step_budget(100000, |rt| rt.run_module(&module))
        .expect("sufficient budget must allow indexed reads");
    assert!(matches!(rt.global_get("indexBudgetResult"), Value::Number(n) if n == 16500.0));
}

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
fn yield_opcode_captures_active_generator_frame_snapshot() {
    let mut rt = Runtime::new();
    let generator = rt.new_generator_scaffold();

    let mut bytecode = Vec::new();
    encode_op(&mut bytecode, Op::PushI32);
    bytecode.extend_from_slice(&42_i32.to_le_bytes());
    encode_op(&mut bytecode, Op::Yield);
    encode_op(&mut bytecode, Op::ReturnUndef);

    let mut arrow_bytecode = Vec::new();
    encode_op(&mut arrow_bytecode, Op::LoadLocal);
    arrow_bytecode.extend_from_slice(&0_u16.to_le_bytes());
    encode_op(&mut arrow_bytecode, Op::PushI32);
    arrow_bytecode.extend_from_slice(&10_i32.to_le_bytes());
    encode_op(&mut arrow_bytecode, Op::Lt);
    encode_op(&mut arrow_bytecode, Op::JumpIfFalse);
    arrow_bytecode.extend_from_slice(&0_i32.to_le_bytes());
    encode_op(&mut arrow_bytecode, Op::ReturnUndef);

    let constants = rusty_js_bytecode::ConstantsPool::new();
    let source_map = Vec::new();
    let call_method_sites = Vec::new();
    let line_starts = Vec::new();
    let source_url = String::new();
    let construct_tags = Vec::new();
    let locals_names = Vec::new();
    let upvalue_names = Vec::new();
    let mut frame = Frame {
        bytecode: &bytecode,
        constants: &constants,
        source_map: &source_map,
        call_method_sites: &call_method_sites,
        line_starts: &line_starts,
        source_url: &source_url,
        source_text: None,
        construct_tags: &construct_tags,
        locals_names: &locals_names,
        params: 0,
        catch_param_names: &[],
        upvalue_names: &upvalue_names,
        locals: Vec::new(),
        local_cells: Vec::new(),
        local_captured_bindings: Vec::new(),
        captured_bindings: Vec::new(),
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
        eval_var_shadows: std::collections::HashMap::new(),
        eval_var_shadow_cells: std::collections::HashMap::new(),
        eval_var_shadow_plain_var_names: std::collections::HashSet::new(),
        lazy_promise_arrow_proto_cache: HashMap::new(),
        back_edge_dense: None,
        ic_dispatch_cache: HashMap::new(),
        callmethod_monomorphic_cache: HashMap::new(),
        dynamic_method_getprop_cache: HashMap::new(),
        ordinary_getprop_shape_cache: HashMap::new(),
        ordinary_getprop_shape_cache_dense: None,
        setprop_shape_cache: HashMap::new(),
        osr_direct_call_leaf_specs_cache: HashMap::new(),
        bytecode_hash_cache: std::cell::Cell::new(None),
        osr_cache: HashMap::new(),
    };

    rt.osr_disabled = true;
    assert!(!try_consume_scanner_terminal_source_entry(
        &mut rt,
        &mut frame,
        Op::LoadLocal,
        true,
        true,
        false,
        3104,
    ));
    assert_eq!(frame.pc, 0);
    assert!(frame.osr_cache.is_empty());
    assert!(rt.osr_memo.is_empty());
    rt.osr_disabled = false;

    let bridge_module = rusty_js_bytecode::compile_module("function bridge() { return 1; }")
        .expect("compile bridge fixture");
    let bridge_proto = bridge_module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            rusty_js_bytecode::constants::Constant::Function(proto)
                if proto.display_name == "bridge" =>
            {
                Some(proto.as_ref().clone())
            }
            _ => None,
        })
        .expect("bridge function prototype");
    let mut bridge_func =
        rusty_js_jit::compile_function(&bridge_proto).expect("compile generated bridge body");
    bridge_func.osr_storeback_slots.clear();
    let mut bridge = std::rc::Rc::new(OsrCompiled {
        rewrite_pc_map: None,
        func: bridge_func,
        proto: bridge_proto,
        invoke_kind: OsrInvokeKind::GenericMixedScalarReturn {
            payload_slots: Vec::new(),
            i64_payload_slots: Vec::new(),
            object_payload_slots: Vec::new(),
        },
        stable_callee_preloads: Vec::new(),
        script_global_callee_preloads: Vec::new(),
        stable_host_global_preloads: Vec::new(),
        stable_host_object_preloads: Vec::new(),
        stable_object_upvalue_preloads: Vec::new(),
        stable_numeric_upvalue_preloads: Vec::new(),
        stable_string_upvalue_preloads: Vec::new(),
        local_object_identity_specs: Vec::new(),
        source_site_pc: 0,
        source_entry_pc: 0,
        source_end_pc: bytecode.len(),
        compact_frame_writeback_slots: None,
        compact_frame_continuation_pc: None,
        compact_frame_receiver_metadata: None,
        structural_packed_source_descriptors: None,
    });
    frame.osr_cache.insert(0, Some(bridge.clone()));
    assert_eq!(
        try_site182_terminal_body_direct_stub(&mut frame, &bridge, 0, None),
        Err("missing-runtime")
    );
    rt.osr_disabled = true;
    let rt_ptr = &mut rt as *mut Runtime as usize;
    assert!(!try_osr_invoke(&mut frame, 0, rt_ptr));
    assert_eq!(frame.pc, 0);
    assert!(frame.osr_cache.contains_key(&0));
    assert_eq!(
        try_site182_terminal_body_direct_stub(&mut frame, &bridge, rt_ptr, None),
        Err("osr-disabled")
    );
    rt.osr_disabled = false;
    assert_eq!(
        try_site182_terminal_body_direct_stub(&mut frame, &bridge, rt_ptr, None),
        Err("bridge-has-no-storeback")
    );
    frame.osr_cache.clear();

    if std::env::var_os("CRUFT_TEST_ARROW_DISABLED_WITNESS").is_some() {
        let bridge_mut = std::rc::Rc::get_mut(&mut bridge).expect("unique fixture bridge");
        bridge_mut.compact_frame_continuation_pc = Some(8);
        bridge_mut.source_end_pc = arrow_bytecode.len();
        frame.bytecode = &arrow_bytecode;
        frame.locals = vec![Value::Number(0.0)];
        frame.osr_cache.insert(0, Some(bridge.clone()));
        rt.osr_disabled = true;
        assert!(!try_consume_arrow_prefix_source_entry_hook(
            &mut rt, &mut frame, 0
        ));
        assert_eq!(frame.pc, 0);
        assert!(matches!(frame.locals[0], Value::Number(n) if n == 0.0));
        frame.bytecode = &bytecode;
        frame.locals.clear();
        frame.osr_cache.clear();
        rt.osr_disabled = false;
    }

    let mut arrays = Vec::new();
    for values in [
        vec![0.0, 1.0, 2.0, 3.0, 4.0],
        vec![0.0, 1.0, 2.0, 3.0, 4.0],
        vec![0.0, 2.0, 3.0, 4.0, 5.0],
    ] {
        let id = rt.alloc_object(crate::value::Object::new_array());
        let object = rt.obj_mut(id);
        object.array_dense = true;
        object.array_packed = true;
        object.array_packed_all_safe_i64 = true;
        object.dense_doubles = values;
        arrays.push(id);
    }
    frame.locals = vec![Value::Number(0.0); 29];
    frame.locals[0] = Value::Number(5.0);
    frame.locals[1] = Value::Object(arrays[0]);
    frame.locals[2] = Value::Object(arrays[1]);
    frame.locals[3] = Value::Object(arrays[2]);
    frame.locals[4] = Value::Number(1.0);
    if std::env::var_os("CRUFT_TEST_FANNKUCH_DISABLED_WITNESS").is_some() {
        use super::lejit_env::*;
        assert!(lejit_fannkuch_generated_whole_body_probe());
        assert!(lejit_fannkuch_whole_body_execute_probe());
        assert!(lejit_fannkuch_post319_generated_whole_region_probe());
        assert!(lejit_fannkuch_post319_whole_region_execute_probe());
        assert!(lejit_fannkuch_generated_permutation_advance_probe());
        assert!(lejit_fannkuch_permutation_advance_execute_probe());
        assert!(lejit_fannkuch_generated_score_advance_probe());
        assert!(lejit_fannkuch_score_advance_execute_probe());
        assert!(lejit_fannkuch_site485_generated_swap_trip_probe());
        assert!(lejit_fannkuch_site485_swap_trip_execute_probe());
    }
    rt.osr_disabled = true;
    assert!(!try_execute_fannkuch_coalesced_tail_entry(
        &mut rt, &mut frame, 319
    ));
    assert!(!try_execute_fannkuch_whole_body_entry(
        &mut rt, &mut frame, 167
    ));
    assert!(!try_execute_fannkuch_post319_whole_region_entry(
        &mut rt, &mut frame, 319
    ));
    assert!(!try_execute_fannkuch_permutation_score_advance_entry(
        &mut rt, &mut frame, 600
    ));
    assert!(!try_execute_fannkuch_permutation_score_advance_entry(
        &mut rt, &mut frame, 517
    ));
    assert!(!try_execute_fannkuch_site485_swap_trip_entry(
        &mut rt, &mut frame, 394
    ));
    assert_eq!(frame.pc, 0);
    assert!(matches!(frame.locals[4], Value::Number(n) if n == 1.0));
    assert_eq!(
        rt.obj(arrays[0]).dense_doubles,
        vec![0.0, 1.0, 2.0, 3.0, 4.0]
    );
    assert_eq!(
        rt.obj(arrays[1]).dense_doubles,
        vec![0.0, 1.0, 2.0, 3.0, 4.0]
    );
    assert_eq!(
        rt.obj(arrays[2]).dense_doubles,
        vec![0.0, 2.0, 3.0, 4.0, 5.0]
    );
    rt.osr_disabled = false;
    assert!(try_execute_fannkuch_coalesced_tail_entry(
        &mut rt, &mut frame, 319
    ));
    assert_eq!(frame.pc, 600);
    assert!(matches!(frame.locals[6], Value::Number(n) if n == 11.0));
    assert!(matches!(frame.locals[5], Value::Number(n) if n == 7.0));
    frame.locals.clear();
    frame.pc = 0;

    let yielded = rt
        .with_active_generator_for_yield(generator, |rt| rt.run_frame(&mut frame))
        .expect("yield opcode should return through suspension channel");
    assert!(matches!(yielded, Value::Number(n) if n == 42.0));

    match &rt.obj(generator).internal_kind {
        crate::value::InternalKind::Generator(g) => {
            assert_eq!(g.state, crate::value::GeneratorState::SuspendedYield);
            assert!(matches!(&g.yielded_value, Some(Value::Number(n)) if *n == 42.0));
            let snapshot = g
                .continuation
                .as_ref()
                .expect("yield should store a continuation snapshot");
            assert_eq!(snapshot.pc, bytecode.len() - 1);
            assert_eq!(snapshot.operand_stack.len(), 1);
            assert!(matches!(&snapshot.operand_stack[0], Value::Undefined));
        }
        _ => panic!("expected generator internal kind"),
    }
}

#[test]
fn arrow_source_entry_disabled_refuses_eligible_bridge() {
    let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
        .args(["--exact", "interp::generator_control_tests::yield_opcode_captures_active_generator_frame_snapshot", "--nocapture"])
        .env("CRUFT_TEST_ARROW_DISABLED_WITNESS", "1")
        .env("CRUFT_LEJIT_ARROW_PREFIX_SOURCE_ENTRY_EXECUTE", "1")
        .output()
        .expect("run isolated witness");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("refusal=osr-disabled"));
}

#[test]
fn generator_lifecycle_yields_lazily_across_next_calls() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            let trace = 0;
            function* g() {
              trace = trace + 1;
              yield 1;
              trace = trace + 10;
              yield 2;
            }
            const it = g();
            const before = trace;
            const a = it.next();
            const afterA = trace;
            const b = it.next();
            const afterB = trace;
            const c = it.next();
            globalThis.result = before * 100000
              + a.value * 10000
              + (a.done ? 1000 : 0)
              + afterA * 100
              + b.value * 10
              + (b.done ? 5 : 0)
              + (c.done ? 1 : 0)
              + afterB;
            "#,
        )
        .expect("generator lifecycle exemplar should run");
        let result = rt.global_get("result");
        assert!(matches!(result, Value::Number(n) if n == 10132.0));
    });
}

#[test]
fn function_declaration_self_reassignment_is_mutable() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function _setPrototypeOf(o, p) {
              _setPrototypeOf = Object.setPrototypeOf
                ? Object.setPrototypeOf.bind()
                : function (o, p) { return o; };
              return typeof _setPrototypeOf;
            }
            globalThis.result = _setPrototypeOf({}, null);
            "#,
        )
        .expect("function declaration self-reassignment should run");
        let result = rt.global_get("result");
        assert!(matches!(&result, Value::String(s) if s.as_ref() == "function"));
    });
}

#[test]
fn function_body_lexical_name_shadows_declaration_self_name_for_closure() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function outer() {
              const outer = { ok: 1 };
              function inner() {
                return outer.ok;
              }
              return inner();
            }
            globalThis.result = outer();
            "#,
        )
        .expect("lexical same-name binding should shadow function self-name");
        let result = rt.global_get("result");
        assert!(matches!(result, Value::Number(n) if n == 1.0));
    });
}

#[test]
fn named_function_expression_self_reassignment_is_sloppy_silent() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            let caught = "none";
            const fn = function selfName() {
              try {
                selfName = function () {};
              } catch (e) {
                caught = e.name + ":" + e.message;
              }
            };
            fn();
            globalThis.result = caught;
            "#,
        )
        .expect("sloppy named function expression self-reassignment should run");
        let result = rt.global_get("result");
        assert!(matches!(&result, Value::String(s) if s.as_ref() == "none"));
    });
}

#[test]
fn named_function_expression_self_reassignment_strict_throws() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            "use strict";
            let caught = "none";
            const fn = function selfName() {
              try {
                selfName = function () {};
              } catch (e) {
                caught = e.name + ":" + e.message;
              }
            };
            fn();
            globalThis.result = caught;
            "#,
        )
        .expect("strict named function expression self-reassignment should be catchable");
        let result = rt.global_get("result");
        assert!(matches!(
            &result,
            Value::String(s)
                if s.as_ref().contains("TypeError")
                    && s.as_ref().contains("Assignment to constant variable 'selfName'")
        ));
    });
}

#[test]
fn infinite_generator_does_not_hang_at_construction() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* inf() {
              let i = 0;
              while (true) yield i++;
            }
            const it = inf();
            const a = it.next();
            const b = it.next();
            globalThis.result = a.value * 10 + b.value;
            "#,
        )
        .expect("infinite generator should be lazy");
        let result = rt.global_get("result");
        assert!(matches!(result, Value::Number(n) if n == 1.0));
    });
}

#[test]
fn generator_next_value_resumes_yield_expression() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* g() {
              const x = yield 1;
              return x + 1;
            }
            const it = g();
            const a = it.next(7);
            const b = it.next(42);
            globalThis.result =
              a.value * 1000
              + (a.done ? 100 : 0)
              + b.value
              + (b.done ? 1 : 0);
            "#,
        )
        .expect("next(value) should resume yield expression");
        let result = rt.global_get("result");
        assert!(matches!(result, Value::Number(n) if n == 1044.0));
    });
}

#[test]
fn generator_throw_resumes_into_catch_handler() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* g() {
              try {
                yield 1;
              } catch (e) {
                yield e + "!";
              }
              return 5;
            }
            const it = g();
            const a = it.next();
            const b = it.throw("oops");
            const c = it.next();
            globalThis.result =
              a.value + (a.done ? 10000 : 0)
              + b.value
              + (b.done ? " bad" : "")
              + " "
              + c.value
              + " "
              + c.done;
            "#,
        )
        .expect("throw should resume suspended yield through catch");
        let result = rt.global_get("result");
        assert!(matches!(&result, Value::String(s) if s.as_ref() == "1oops! 5 true"));
    });
}

#[test]
fn generator_throw_outside_catch_completes_and_propagates() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* g() {
              yield 1;
              yield 2;
            }
            const it = g();
            it.next();
            let caught = "";
            try {
              it.throw("boom");
            } catch (e) {
              caught = e;
            }
            const after = it.next();
            globalThis.result = caught + " " + after.value + " " + after.done;
            "#,
        )
        .expect("uncaught generator throw should be catchable by caller");
        let result = rt.global_get("result");
        assert!(matches!(&result, Value::String(s) if s.as_ref() == "boom undefined true"));
    });
}

#[test]
fn generator_return_runs_finally_yield_then_completes() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* g() {
              try {
                yield 1;
              } finally {
                yield "cleanup";
              }
            }
            const it = g();
            const a = it.next();
            const b = it.return("done");
            const c = it.next();
            globalThis.result =
              a.value + " " + a.done + " "
              + b.value + " " + b.done + " "
              + c.value + " " + c.done;
            "#,
        )
        .expect("return should run finally before completing");
        let result = rt.global_get("result");
        assert!(
            matches!(&result, Value::String(s) if s.as_ref() == "1 false cleanup false done true")
        );
    });
}

#[test]
fn generator_return_without_finally_completes_immediately() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* g() {
              yield 1;
              yield 2;
            }
            const it = g();
            const a = it.next();
            const b = it.return("done");
            const c = it.next();
            globalThis.result =
              a.value + " " + a.done + " "
              + b.value + " " + b.done + " "
              + c.value + " " + c.done;
            "#,
        )
        .expect("return without finally should complete directly");
        let result = rt.global_get("result");
        assert!(
            matches!(&result, Value::String(s) if s.as_ref() == "1 false done true undefined true")
        );
    });
}

#[test]
fn generator_yield_star_delegates_array_values() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* g() {
              yield* [1, 2, 3];
            }
            const it = g();
            const a = it.next();
            const b = it.next();
            const c = it.next();
            const d = it.next();
            globalThis.result =
              a.value + " " + a.done + " "
              + b.value + " " + b.done + " "
              + c.value + " " + c.done + " "
              + d.value + " " + d.done;
            "#,
        )
        .expect("yield* should delegate array values lazily");
        let result = rt.global_get("result");
        assert!(
            matches!(&result, Value::String(s) if s.as_ref() == "1 false 2 false 3 false undefined true")
        );
    });
}

#[test]
fn generator_yield_star_propagates_inner_return_value() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* inner() {
              yield "a";
              return "b";
            }
            function* outer() {
              return yield* inner();
            }
            const it = outer();
            const a = it.next();
            const b = it.next();
            globalThis.result =
              a.value + " " + a.done + " "
              + b.value + " " + b.done;
            "#,
        )
        .expect("yield* should complete with inner return value");
        let result = rt.global_get("result");
        assert!(matches!(&result, Value::String(s) if s.as_ref() == "a false b true"));
    });
}

#[test]
fn generator_yield_star_forwards_throw_to_delegate() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* inner() {
              try {
                yield "a";
              } catch (e) {
                yield "caught:" + e;
              }
            }
            function* outer() {
              yield* inner();
            }
            const it = outer();
            const a = it.next();
            const b = it.throw("boom");
            const c = it.next();
            globalThis.result =
              a.value + " " + a.done + " "
              + b.value + " " + b.done + " "
              + c.value + " " + c.done;
            "#,
        )
        .expect("yield* should forward throw to delegate");
        let result = rt.global_get("result");
        assert!(
            matches!(&result, Value::String(s) if s.as_ref() == "a false caught:boom false undefined true")
        );
    });
}

#[test]
fn generator_yield_star_closes_delegate_without_throw() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            let closed = false;
            const inner = {
              next() { return { value: "a", done: false }; },
              return() { closed = true; return { done: true }; },
              [Symbol.iterator]() { return this; }
            };
            function* outer() {
              yield* inner;
            }
            const it = outer();
            const a = it.next();
            let thrown;
            try {
              it.throw("boom");
            } catch (e) {
              thrown = e;
            }
            globalThis.result = a.value + " " + closed + " " + thrown;
            "#,
        )
        .expect("yield* throw should IteratorClose delegates without throw");
        let result = rt.global_get("result");
        assert!(
            matches!(&result, Value::String(s) if s.as_ref() == "a true TypeError: yield* delegate iterator has no throw method")
        );
    });
}

#[test]
fn generator_yield_star_forwards_return_to_delegate() {
    run_test_on_large_stack(|| {
        let rt = run_js_runtime(
            r#"
            function* inner() {
              try {
                yield "a";
              } finally {
                yield "cleanup";
              }
            }
            function* outer() {
              yield* inner();
            }
            const it = outer();
            const a = it.next();
            const b = it.return("done");
            const c = it.next();
            globalThis.result =
              a.value + " " + a.done + " "
              + b.value + " " + b.done + " "
              + c.value + " " + c.done;
            "#,
        )
        .expect("yield* should forward return to delegate");
        let result = rt.global_get("result");
        assert!(
            matches!(&result, Value::String(s) if s.as_ref() == "a false cleanup false done true")
        );
    });
}

#[test]
fn async_generator_thrown_completion_survives_between_jobs_collection() {
    const PROGRAM: &str = r#"
const log = [];
async function* gen() {
  yield 1;
  __requestGc();
  throw new Error("gen-err");
}
let outcome = "no-error";
try {
  for await (const v of gen()) log.push(v);
} catch (e) {
  outcome = e.message;
}
export const result = log.join(",") + "|" + outcome;
"#;
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let mut rt = Runtime::new();
            rt.install_intrinsics();
            let request_gc = crate::intrinsics::make_native("__requestGc", |rt, _args| {
                rt.request_collect();
                Ok(Value::Undefined)
            });
            let request_gc = rt.alloc_object(request_gc);
            rt.define_global_property("__requestGc", Value::Object(request_gc));
            let ns = rt
                .evaluate_module(PROGRAM, "file:///gc-async-generator-completion-roots.mjs")
                .expect("module evaluates");
            match rt.object_get(ns, "result") {
                Value::String(s) => assert_eq!(s.to_string(), "1|gen-err"),
                other => panic!("expected the string \"1|gen-err\", got {other:?}"),
            }
        })
        .expect("spawn witness thread")
        .join()
        .expect("witness thread must not panic (a panic here is the freed-Error resume)");
}
