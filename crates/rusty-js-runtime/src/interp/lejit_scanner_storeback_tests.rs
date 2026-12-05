use super::lejit_direct_call_helpers::{
    captured_numeric_direct_leaf_fact_for_closure, direct_call_leaf_specs_for_frame,
};
use super::lejit_object_field_rmw::stable_object_runtime_helper_deopt_requires_resume_consumer;
use super::object_property_ops::jit_plain_data_fresh_add_ok;
use super::*;
use rusty_js_bytecode::compiler::FunctionProto;
use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{encode_op, encode_u16, encode_u8, Op};
use rusty_js_jit::translator::MultiWriteOsrCandidate;
use std::sync::Mutex;

static MWOR_TEST_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn nonleading_callee_preload_observes_live_upvalue_mutation() {
    let module = rusty_js_bytecode::compile_module("function token() { return 9; }")
        .expect("compile callee fixture");
    let proto = compiled_function_proto_by_name(&module, "token").clone();
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto.clone()).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: Vec::new(),
        captured_bindings: Vec::new(),
        is_arrow: false,
        bound_this: None,
        bound_this_cell: None,
        bound_arguments_forbidden: false,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    let mut rt = Runtime::new();
    let mut object = crate::value::Object::new_ordinary();
    object.internal_kind = crate::value::InternalKind::Closure(Box::new(closure));
    let id = rt.alloc_object(object);
    let cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Object(id)));
    let mut frame = Frame::new_module(&module);
    frame.upvalues.push(cell.clone());
    if std::env::var("CRUFT_LEJIT_LEADING_UPVALUE_CALLEE_PRELOAD_PROBE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        let leading = vec![
            Op::LoadUpvalue as u8,
            0,
            0,
            Op::Call as u8,
            0,
            Op::Return as u8,
        ];
        let original = leading.clone();
        let rewrite = |frame: &Frame<'_>| {
            super::lejit_osr_preload::osr_rewrite_leading_upvalue_call0_preload(
                &rt, frame, 0, 0, &leading,
            )
        };
        let (rewritten, locals, preloads, specs) =
            rewrite(&frame).expect("leading closure preload is published");
        assert_eq!(leading, original, "borrowed input remains unchanged");
        assert_eq!(preloads.len(), 1);
        assert_eq!(specs.len(), 1);
        assert_eq!(locals.len(), frame.locals_names.len() + 1);
        assert_ne!(rewritten, leading);
        let leaf =
            stable_preload_direct_call_leaf_for_proto(&proto).expect("callee has a direct leaf");
        let mut osr_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
        osr_proto.bytecode = rewritten;
        osr_proto.locals = locals;
        let jit = rusty_js_jit::compile_function_osr_with_direct_call_leafs(
            &osr_proto,
            &[rusty_js_jit::DirectCallLeafSpec {
                callee_slot: preloads[0].local_slot,
                leaf,
            }],
        )
        .expect("leading preload is consumed by generated OSR");
        let mut values = vec![0.0; osr_proto.locals.len()];
        assert_eq!(jit.func.call_osr(values.as_mut_ptr()), 9.0);
        *cell.borrow_mut() = Value::Number(9.0);
        assert!(
            rewrite(&frame).is_none(),
            "mutated non-closure must be refused"
        );
        assert_eq!(leading, original, "refusal preserves borrowed input");
        *cell.borrow_mut() = Value::Object(id);
    }
    let code = vec![
        Op::PushI32 as u8,
        0,
        0,
        0,
        0,
        Op::Pop as u8,
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::Call as u8,
        0,
        Op::Return as u8,
    ];
    let rewrite = |frame: &Frame<'_>| {
        super::lejit_osr_preload::osr_rewrite_nonleading_upvalue_call0_preloads(
            &rt,
            frame,
            10,
            0,
            code.clone(),
            frame.locals_names.to_vec(),
        )
    };
    let (rewritten, locals, preloads, specs) =
        rewrite(&frame).expect("closure preload is published");
    assert_eq!(preloads.len(), 1);
    assert_eq!(specs.len(), 1);
    let leaf = stable_preload_direct_call_leaf_for_proto(&proto).expect("callee has a direct leaf");
    let mut osr_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    osr_proto.bytecode = rewritten;
    osr_proto.locals = locals;
    let jit = rusty_js_jit::compile_function_osr_with_direct_call_leafs(
        &osr_proto,
        &[rusty_js_jit::DirectCallLeafSpec {
            callee_slot: preloads[0].local_slot,
            leaf,
        }],
    )
    .expect("published preload is consumed by generated OSR");
    let mut values = vec![0.0; osr_proto.locals.len()];
    assert_eq!(jit.func.call_osr(values.as_mut_ptr()), 9.0);
    *cell.borrow_mut() = Value::Number(9.0);
    assert!(
        rewrite(&frame).is_none(),
        "non-closure upvalue must be refused"
    );

    *cell.borrow_mut() = Value::Object(id);
    let mut loop_code = vec![
        Op::PushI32 as u8,
        0,
        0,
        0,
        0,
        Op::Pop as u8,
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::Call as u8,
        0,
        Op::Pop as u8,
        Op::Jump as u8,
    ];
    loop_code.extend_from_slice(&(-17_i32).to_le_bytes());
    frame.bytecode = &loop_code;
    let first = super::lejit_direct_call_helpers::direct_call_leaf_specs_for_frame_site(
        &rt, &mut frame, 12,
    );
    assert!(!first.is_empty(), "closure publishes a direct leaf");
    *cell.borrow_mut() = Value::Number(9.0);
    let cached = super::lejit_direct_call_helpers::direct_call_leaf_specs_for_frame_site(
        &rt, &mut frame, 12,
    );
    let mut fresh = Frame::new_module(&module);
    fresh.bytecode = &loop_code;
    fresh.upvalues.push(cell.clone());
    let current = super::lejit_direct_call_helpers::direct_call_leaf_specs_for_frame_site(
        &rt, &mut fresh, 12,
    );
    assert_eq!(cached, first, "existing frame retains cached facts");
    assert!(current.is_empty(), "fresh frame observes the mutated value");
}

#[test]
fn captured_increment_shell_eager_cell_hit_and_string_fallback() {
    let module =
        rusty_js_bytecode::compile_module("let u = 0; const inc = () => { u = u + 1; }; inc();")
            .expect("fixture compiles");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "inc" => {
                Some(proto.as_ref().clone())
            }
            Constant::LazyFunction(lazy) if lazy.metadata().display_name == "inc" => {
                Some(lazy.proto_rc().as_ref().clone())
            }
            _ => None,
        })
        .expect("increment prototype");
    let cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(0.0)));
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![cell.clone()],
        captured_bindings: vec![CapturedBinding::cell(cell.clone())],
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_arguments_forbidden: false,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    let mut rt = Runtime::new();
    let mut object = crate::value::Object::new_ordinary();
    object.internal_kind = crate::value::InternalKind::Closure(Box::new(closure));
    let callee = Value::Object(rt.alloc_object(object));
    assert!(matches!(
        rt.try_lejit_entry_captured_add_store_void_shell(&callee, &[]),
        Some(Ok(Value::Undefined))
    ));
    assert!(matches!(*cell.borrow(), Value::Number(1.0)));
    *cell.borrow_mut() = Value::String(std::rc::Rc::new("x".into()));
    assert!(rt
        .try_lejit_entry_captured_add_store_void_shell(&callee, &[])
        .is_none());
    assert!(matches!(&*cell.borrow(), Value::String(_)));
}

#[test]
fn entry_deopt_site_summary_counts_object_field_rmw_frame_base_sites() {
    let sites = vec![
        rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
                helper_id:
                    rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 49,
            live_locals: vec![
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
                },
                rusty_js_jit::deopt::DeoptLiveLocal {
                    interp_slot: 8,
                    jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(0),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        },
        rusty_js_jit::deopt::DeoptSite {
            reason: rusty_js_jit::deopt::DeoptReason::IntegerOverflow { op_pc: 10 },
            resume_pc: 12,
            live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(1),
            }],
            stack_depth: 1,
            stack_slots: Vec::new(),
        },
    ];

    let summary = lejit_entry_deopt_site_consumption_summary(&sites);
    assert!(
        summary.contains("object_field_rmw_deopt_sites=1"),
        "{summary}"
    );
    assert!(summary.contains("frame_base_deopt_sites=2"), "{summary}");
    assert!(
        summary.contains("object_field_rmw_frame_base_sites=1"),
        "{summary}"
    );
    assert!(
        summary.contains("object_field_rmw_zero_stack_frame_base_sites=1"),
        "{summary}"
    );
    assert!(
        summary.contains("object_field_rmw_resume_pcs=[49]"),
        "{summary}"
    );
}

#[test]
fn entry_rmw_default_resume_class_accepts_frame_base_domain_map() {
    let mut live_locals = (0..9)
        .map(|index| rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: index,
            jit_location: if index < 8 {
                rusty_js_jit::deopt::JitLocation::Register(index as u8)
            } else {
                rusty_js_jit::deopt::JitLocation::StackSlot(0)
            },
        })
        .collect::<Vec<_>>();
    live_locals[8].interp_slot = 9;

    let stackful_site = rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 151,
        live_locals: live_locals.clone(),
        stack_depth: 2,
        stack_slots: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(8),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: rusty_js_jit::deopt::JitLocation::StackSlot(16),
            },
        ],
    };
    let stackless_site = rusty_js_jit::deopt::DeoptSite {
        resume_pc: 154,
        stack_depth: 0,
        stack_slots: Vec::new(),
        ..stackful_site.clone()
    };
    let maps = vec![
        rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 151,
            object_local_slots: vec![0],
            numeric_local_slots: vec![2, 3, 4, 5],
            f64_bits_local_slots: vec![2, 3, 4, 5],
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0, 2, 3, 4, 5],
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        },
        rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
            resume_pc: 154,
            object_local_slots: vec![0],
            numeric_local_slots: vec![9],
            f64_bits_local_slots: vec![9],
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: vec![0, 9],
            object_stack_indices: Vec::new(),
            f64_bits_stack_indices: Vec::new(),
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        },
    ];

    assert!(
        entry_deopt_sites_are_direct_object_field_rmw_default_entry_resume_class(
            &[stackful_site, stackless_site],
            &maps
        )
    );
}

#[test]
fn scalar_rmw_deopt_bearing_entry_requires_recovery_consumer_before_invoke() {
    let sites = vec![rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        },
        resume_pc: 37,
        live_locals: vec![rusty_js_jit::deopt::DeoptLiveLocal {
            interp_slot: 0,
            jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
        }],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }];
    let maps = vec![rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap {
        resume_pc: 37,
        object_local_slots: Vec::new(),
        numeric_local_slots: vec![0],
        f64_bits_local_slots: Vec::new(),
        owned_string_local_slots: Vec::new(),
        materialized_local_slots: vec![0],
        object_stack_indices: Vec::new(),
        f64_bits_stack_indices: Vec::new(),
        owned_string_stack_indices: Vec::new(),
        ready_for_mixed_domain_frame_snapshot: true,
    }];

    assert!(stable_object_runtime_helper_deopt_requires_resume_consumer(
        &sites, &maps, false
    ));
    assert!(!stable_object_runtime_helper_deopt_requires_resume_consumer(&sites, &[], false));
    assert!(stable_object_runtime_helper_deopt_requires_resume_consumer(
        &sites,
        &[],
        true
    ));
}

#[test]
fn scalar_in_owned_string_key_deopt_bearing_stable_object_entry_requires_recovery_consumer() {
    let sites = vec![rusty_js_jit::deopt::DeoptSite {
        reason: rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout {
            helper_id: rusty_js_jit::deopt::RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY,
        },
        resume_pc: 23,
        live_locals: Vec::new(),
        stack_depth: 2,
        stack_slots: vec![
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 0,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(0),
            },
            rusty_js_jit::deopt::DeoptLiveLocal {
                interp_slot: 1,
                jit_location: rusty_js_jit::deopt::JitLocation::Register(1),
            },
        ],
    }];

    assert!(!stable_object_runtime_helper_deopt_requires_resume_consumer(&sites, &[], false));
    assert!(stable_object_runtime_helper_deopt_requires_resume_consumer(
        &sites,
        &[],
        true
    ));
}

#[test]
fn install_jit_getprop_helper_initializes_inline_ic_layout_without_ub() {
    Runtime::install_jit_getprop_helper();
}

#[test]
fn math_residual_domain_nan_uses_v8_payload_bits() {
    let mut rt = Runtime::new();
    for (method, input) in [
        ("acos", 2.0),
        ("acosh", 0.0),
        ("asin", 2.0),
        ("atanh", 2.0),
        ("log", -1.0),
        ("log1p", -2.0),
        ("log2", -1.0),
        ("acos", f64::NAN),
        ("asin", f64::NAN),
        ("atanh", f64::NAN),
    ] {
        let op = Value::String(Rc::new(crate::value::JsString::from(method)));
        let result = rt
            .math_unary_op_via(&op, &Value::Number(input))
            .expect("math residual unary op should return");
        match result {
            Value::Number(n) => assert_eq!(
                n.to_bits(),
                0x7ff4_0000_0000_0000,
                "{method}({input:?}) should expose the V8 domain/input NaN payload"
            ),
            other => panic!("expected number result for {method}, got {other:?}"),
        }
    }
}

fn run_js_runtime(src: &str) -> Result<Runtime, RuntimeError> {
    let module = rusty_js_bytecode::compile_module(src)
        .map_err(|e| RuntimeError::CompileError(e.message))?;
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.run_module(&module)?;
    Ok(rt)
}

fn run_js_runtime_on_large_stack(src: &'static str) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            run_js_runtime(src).expect("script must complete without runtime error");
        })
        .expect("spawn large-stack runtime runner")
        .join()
        .expect("large-stack runtime runner must not panic");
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
fn mwor_frame_array_forwarding_seam_source_witness() {
    if std::env::var_os("CRUFT_TEST_MWOR_FRAMEARRAY_FORWARDING_MODE").is_none() {
        for (mode, execute) in [("control", false), ("execute", true)] {
            let mut command =
                std::process::Command::new(std::env::current_exe().expect("test executable"));
            command
                .args([
                    "--exact",
                    "interp::lejit_scanner_storeback_tests::mwor_frame_array_forwarding_seam_source_witness",
                    "--nocapture",
                ])
                .env("CRUFT_TEST_MWOR_FRAMEARRAY_FORWARDING_MODE", mode)
                .env("CRUFT_OSR_THRESHOLD", "1")
                .env("CRUFT_OSR_TRACE", "1")
                .env_remove("CRUFT_LEJIT_MWOR_FRAMEARRAY_EXECUTE");
            if execute {
                command.env("CRUFT_LEJIT_MWOR_FRAMEARRAY_EXECUTE", "1");
            }
            let output = command
                .output()
                .expect("run isolated MWOR forwarding witness");
            assert!(
                output.status.success(),
                "isolated MWOR {mode} witness failed:\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            let forwarding_rows = stderr
                .lines()
                .filter(|line| line.contains("[lejit-mwor-framearray-execute]"))
                .collect::<Vec<_>>();
            if execute {
                assert!(
                    forwarding_rows
                        .iter()
                        .any(|line| line.contains("outcome=NormalReturn execute=true")),
                    "MWOR opt-in must expose its source-current normal completion:\n{stderr}"
                );
                assert!(
                    !forwarding_rows
                        .iter()
                        .any(|line| line.contains("status=refused execute=false")),
                    "MWOR opt-in must not fall through after a complete transaction:\n{stderr}"
                );
            } else {
                assert!(
                    forwarding_rows.is_empty(),
                    "default-off MWOR control must not enter the forwarding seam:\n{stderr}"
                );
            }
        }
        return;
    }

    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.evaluate_script(
            r#"
            function writeTwice(target, rounds) {
              let checksum = 0;
              for (let i = 0; i < rounds; i++) {
                target.x = i;
                target.x = i + 1;
                checksum += target.x;
              }
              return checksum;
            }
            function update(o, n) {
              for (var i = 0; i < n; i++) {
                o.x = o.x + 1;
                o.y = o.y + o.x;
              }
              return o.x + o.y;
            }
            var target = { x: 0 };
            var obj = { x: 9007199254740990, y: 1 };
            globalThis.mworForwardingChecksum = writeTwice(target, 2000);
            globalThis.mworForwardingX = target.x;
            globalThis.mworForwardingResult = update(obj, 4);
            globalThis.mworForwardingObjectX = obj.x;
            globalThis.mworForwardingObjectY = obj.y;
            "#,
            "file://lejit-mwor-framearray-forwarding-witness.js",
        )
        .expect("MWOR forwarding fixture should run");
        assert!(
            matches!(rt.global_get("mworForwardingChecksum"), Value::Number(value) if value == 2_001_000.0),
            "MWOR writeTwice checksum must preserve the Node-matched representative result"
        );
        assert!(
            matches!(rt.global_get("mworForwardingX"), Value::Number(value) if value == 2_000.0),
            "MWOR writeTwice final property value must preserve the representative result"
        );
        assert_eq!(
            rt.global_get("mworForwardingResult"),
            Value::Number(45_035_996_273_704_960.0),
            "MWOR forwarding sibling must preserve the two-field result; x={:?} y={:?}",
            rt.global_get("mworForwardingObjectX"),
            rt.global_get("mworForwardingObjectY"),
        );
        assert_eq!(
            rt.global_get("mworForwardingObjectX"),
            Value::Number(9_007_199_254_740_992.0),
        );
        assert_eq!(
            rt.global_get("mworForwardingObjectY"),
            Value::Number(36_028_797_018_963_970.0),
        );
    });
}

#[test]
fn mwor_frame_array_nan_read_source_witness() {
    if std::env::var_os("CRUFT_TEST_MWOR_FRAMEARRAY_NAN_MODE").is_none() {
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "--exact",
                "interp::lejit_scanner_storeback_tests::mwor_frame_array_nan_read_source_witness",
                "--nocapture",
            ])
            .env("CRUFT_TEST_MWOR_FRAMEARRAY_NAN_MODE", "execute")
            .env("CRUFT_LEJIT_MWOR_FRAMEARRAY_EXECUTE", "1")
            .env("CRUFT_OSR_THRESHOLD", "1")
            .env("CRUFT_OSR_TRACE", "1")
            .output()
            .expect("run isolated MWOR NaN witness");
        assert!(
            output.status.success(),
            "isolated MWOR NaN witness failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.lines().any(|line| {
                line.contains("[lejit-mwor-framearray-execute]")
                    && line.contains("outcome=")
                    && line.contains("execute=true")
            }),
            "MWOR NaN source must reach the extracted executor:\n{stderr}"
        );
        return;
    }

    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.evaluate_script(
            r#"
            function update(o, n) {
              for (var i = 0; i < n; i++) {
                o.x = o.x + 1;
                o.y = o.y + o.x;
              }
              return o.x + o.y;
            }
            var obj = { x: NaN, y: 1 };
            globalThis.mworNanResult = update(obj, 4);
            globalThis.mworNanObjectX = obj.x;
            globalThis.mworNanObjectY = obj.y;
            "#,
            "file://lejit-mwor-framearray-nan-witness.js",
        )
        .expect("MWOR NaN fixture should run");
        for name in ["mworNanResult", "mworNanObjectX", "mworNanObjectY"] {
            assert!(
                matches!(rt.global_get(name), Value::Number(value) if value.is_nan()),
                "MWOR NaN fixture must preserve Node NaN semantics for {name}: {:?}",
                rt.global_get(name),
            );
        }
    });
}

fn empty_proto_with_constants(constants: rusty_js_bytecode::ConstantsPool) -> FunctionProto {
    FunctionProto {
        bytecode: Vec::new(),
        constants,
        params: 0,
        display_name: "mwor-test".to_string(),
        function_length: 0,
        has_simple_parameters: true,
        locals: Vec::new(),
        catch_param_names: Vec::new(),
        upvalues: Vec::new(),
        upvalue_binding_origins: None,
        declaration_binding_origin: None,
        rest_param_slot: None,
        arguments_slot: None,
        self_name_slot: None,
        self_name_is_immutable: false,
        param_prologue_end: 0,
        is_generator: false,
        is_async: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        strict: false,
    }
}

fn scanner_side_effect_deopt_sites(count: usize) -> rusty_js_jit::DeoptSiteTable {
    (0..count)
        .map(|idx| rusty_js_jit::DeoptSite {
            reason: rusty_js_jit::DeoptReason::SideEffectCallError {
                call_pc: (1000 + idx) as u32,
            },
            resume_pc: (1001 + idx) as u32,
            live_locals: vec![
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 203,
                    jit_location: rusty_js_jit::JitLocation::Register(0),
                },
                rusty_js_jit::DeoptLiveLocal {
                    interp_slot: 241,
                    jit_location: rusty_js_jit::JitLocation::StackSlot(0),
                },
            ],
            stack_depth: 0,
            stack_slots: Vec::new(),
        })
        .collect()
}

#[test]
fn function_proto_carrier_preserves_eager_rc_identity() {
    let proto = std::rc::Rc::new(empty_proto_with_constants(
        rusty_js_bytecode::ConstantsPool::new(),
    ));
    let carrier = crate::value::FunctionProtoCarrier::from(proto.clone());

    assert_eq!(carrier.display_name, "mwor-test");
    assert!(std::rc::Rc::ptr_eq(&proto, &carrier.proto_rc()));
    assert!(std::rc::Rc::ptr_eq(
        &carrier.proto_rc(),
        &carrier.proto_rc()
    ));
}

#[test]
fn function_proto_carrier_lazy_materializes_once_with_stable_rc_identity() {
    let materializer_calls = std::rc::Rc::new(std::cell::Cell::new(0_u32));
    let calls = materializer_calls.clone();
    let carrier = crate::value::FunctionProtoCarrier::from_lazy_materializer(move || {
        calls.set(calls.get() + 1);
        std::rc::Rc::new(empty_proto_with_constants(
            rusty_js_bytecode::ConstantsPool::new(),
        ))
    });

    assert_eq!(carrier.materialization_count_for_tests(), 0);
    assert_eq!(materializer_calls.get(), 0);

    let first = carrier.proto_rc();
    let second = carrier.proto_rc();
    let cloned_carrier = carrier.clone();
    let third = cloned_carrier.proto_rc();

    assert_eq!(carrier.materialization_count_for_tests(), 1);
    assert_eq!(materializer_calls.get(), 1);
    assert!(std::rc::Rc::ptr_eq(&first, &second));
    assert!(std::rc::Rc::ptr_eq(&first, &third));
    assert_eq!(first.display_name, "mwor-test");
}

#[test]
fn function_proto_carrier_wraps_lazy_bytecode_constant_cache() {
    let materializer_calls = std::rc::Rc::new(std::cell::Cell::new(0_u32));
    let calls = materializer_calls.clone();
    let metadata = rusty_js_bytecode::constants::FunctionConstantMetadata {
        display_name: "lazy-carrier-meta".to_string(),
        function_length: 3,
        parameter_count: 3,
        source_fingerprint: 0,
        source_byte_len: 0,
        recipe_fingerprint: 0,
        is_async: false,
        is_generator: false,
        is_method: false,
        strict: false,
    };
    let lazy_constant = rusty_js_bytecode::constants::LazyFunctionConstant::new_with_metadata(
        metadata.clone(),
        move || {
            calls.set(calls.get() + 1);
            std::rc::Rc::new(empty_proto_with_constants(
                rusty_js_bytecode::ConstantsPool::new(),
            ))
        },
    );
    let carrier =
        crate::value::FunctionProtoCarrier::from_lazy_bytecode_constant(lazy_constant.clone());

    assert_eq!(carrier.metadata(), metadata);
    assert_eq!(carrier.materialization_count_for_tests(), 0);
    assert_eq!(lazy_constant.materialization_count_for_tests(), 0);
    assert_eq!(materializer_calls.get(), 0);

    let first = carrier.proto_rc();
    let second = carrier.proto_rc();
    let third = lazy_constant.proto_rc();

    assert_eq!(carrier.materialization_count_for_tests(), 1);
    assert_eq!(lazy_constant.materialization_count_for_tests(), 1);
    assert_eq!(materializer_calls.get(), 1);
    assert!(std::rc::Rc::ptr_eq(&first, &second));
    assert!(std::rc::Rc::ptr_eq(&first, &third));
}

#[test]
fn function_proto_carrier_caches_lazy_materialization_failure_once() {
    let materializer_calls = std::rc::Rc::new(std::cell::Cell::new(0_u32));
    let calls = materializer_calls.clone();
    let carrier = crate::value::FunctionProtoCarrier::from_fallible_lazy_materializer_with_metadata(
        rusty_js_bytecode::constants::FunctionConstantMetadata::default(),
        move || {
            calls.set(calls.get() + 1);
            Err(rusty_js_bytecode::compiler::CompileError {
                span: rusty_js_ast::Span::new(3, 4),
                message: "lazy carrier failure".to_string(),
            })
        },
    );
    let cloned_carrier = carrier.clone();

    let first = carrier.proto_result().unwrap_err();
    let second = cloned_carrier.proto_result().unwrap_err();

    assert_eq!(carrier.materialization_count_for_tests(), 1);
    assert_eq!(materializer_calls.get(), 1);
    assert_eq!(first.message, "lazy carrier failure");
    assert_eq!(second.message, "lazy carrier failure");
    assert_eq!(first.span, second.span);
}

#[test]
fn mwor_ext2_guard_accepts_shaped_numeric_slots_only() {
    let _guard = MWOR_TEST_LOCK.lock().unwrap();
    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let y_idx = constants.intern(Constant::String("y".to_string()));
    let proto = empty_proto_with_constants(constants);
    let candidate = MultiWriteOsrCandidate {
        receiver_slots: vec![0],
        prop_indices: vec![x_idx, y_idx],
        getprop_site_indices: vec![1, 8],
        setprop_site_indices: vec![4, 11],
    };

    let mut rt = Runtime::new();
    let id = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(id, "x".to_string(), Value::Number(1.0));
    rt.object_set(id, "y".to_string(), Value::Number(2.0));
    assert!(mwor_publish_value_ptr_guard(
        &rt,
        &[Value::Object(id)],
        &proto,
        &candidate
    ));
    assert_ne!(rusty_js_jit::deopt::mwor_value_ptr_for_test(x_idx), 0);
    assert_ne!(rusty_js_jit::deopt::mwor_value_ptr_for_test(y_idx), 0);

    rt.obj_mut(id).shape_values[1] =
        Value::String(std::rc::Rc::new(crate::value::JsString::from("not-number")));
    assert!(
        !mwor_publish_value_ptr_guard(&rt, &[Value::Object(id)], &proto, &candidate),
        "non-Number shape slot must reject the no-deopt write proof"
    );

    rt.obj_mut(id).migrate_to_dictionary();
    assert!(
        !mwor_publish_value_ptr_guard(&rt, &[Value::Object(id)], &proto, &candidate),
        "dictionary migration must reject the shaped-object proof"
    );
}

#[test]
fn stable_object_upvalue_indexed_property_shape_proof_publishes_bounded_shapes() {
    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let value_idx = constants.intern(Constant::String("value".to_string()));
    let proto = empty_proto_with_constants(constants);
    let proof = rusty_js_jit::translator::StableObjectUpvalueIndexedPropertyShapeProof {
        upvalue_slot: 0,
        object_local_slot: 4,
        getindex_op_index: 12,
        getprop_op_index: 13,
        prop_idx: value_idx,
        getprop_site_index: 97,
    };

    let mut rt = Runtime::new();
    let a = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(a, "value".to_string(), Value::Number(1.0));
    let b = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(b, "tag".to_string(), Value::Number(2.0));
    rt.object_set(b, "value".to_string(), Value::Number(3.0));
    let c = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(c, "value".to_string(), Value::Number(4.0));
    rt.object_set(c, "tail".to_string(), Value::Number(5.0));

    let mut array = crate::value::Object::new_array();
    array.array_dense = true;
    array.dense_elements.push(Value::Object(a));
    array.dense_elements.push(Value::Object(b));
    array.dense_elements.push(Value::Object(c));
    let array_id = rt.alloc_object(array);

    rusty_js_jit::deopt::poly_inline_ic_clear(97);
    assert!(stable_object_upvalue_indexed_property_publish_shape_proof(
        &rt,
        &[
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Undefined,
            Value::Object(array_id)
        ],
        &proto,
        &proof,
        97
    ));
    let facts = rusty_js_jit::deopt::poly_inline_ic_fact_for_test(97);
    assert_eq!(facts.len(), 3, "three receiver shapes should publish");
    assert!(
        facts.iter().all(|(shape, _slot)| *shape != 0),
        "published shape facts must be raw nonzero shape bits"
    );
}

#[test]
fn stable_object_upvalue_indexed_property_shape_proof_rejects_unproved_receivers() {
    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let value_idx = constants.intern(Constant::String("value".to_string()));
    let proto = empty_proto_with_constants(constants);
    let proof = rusty_js_jit::translator::StableObjectUpvalueIndexedPropertyShapeProof {
        upvalue_slot: 0,
        object_local_slot: 0,
        getindex_op_index: 12,
        getprop_op_index: 13,
        prop_idx: value_idx,
        getprop_site_index: 98,
    };

    let mut rt = Runtime::new();
    let missing = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(missing, "other".to_string(), Value::Number(1.0));
    let non_number = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(
        non_number,
        "value".to_string(),
        Value::String(std::rc::Rc::new(crate::value::JsString::from("wide"))),
    );
    let dictionary = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(dictionary, "value".to_string(), Value::Number(3.0));
    rt.obj_mut(dictionary).migrate_to_dictionary();

    for receiver in [missing, non_number, dictionary] {
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.dense_elements.push(Value::Object(receiver));
        let array_id = rt.alloc_object(array);
        rusty_js_jit::deopt::poly_inline_ic_publish(98, &[(0xfeed, 7)]);
        assert!(
            !stable_object_upvalue_indexed_property_publish_shape_proof(
                &rt,
                &[Value::Object(array_id)],
                &proto,
                &proof,
                98
            ),
            "missing/non-number/dictionary receivers must not publish a polymorphic IC fact"
        );
        assert!(
            rusty_js_jit::deopt::poly_inline_ic_fact_for_test(98).is_empty(),
            "rejection must clear stale polymorphic IC facts"
        );
    }
}

#[test]
fn direct_callee_captured_upvalue_rewrite_proves_buffer_and_numeric_cells() {
    let mut rt = Runtime::new();
    let mut buffer = crate::value::Object::new_ordinary();
    buffer.is_buffer = true;
    let buffer_id = rt.alloc_object(buffer);

    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "direct-callee-captured-test".to_string();
    proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "b".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(1),
            name: "sink".to_string(),
            is_fn_self_name: false,
        },
    ];
    proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::LoadUpvalue as u8,
        1,
        0,
        Op::StoreUpvalueRaw as u8,
        1,
        0,
        Op::ReturnUndef as u8,
    ];
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Object(buffer_id))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(7.0))),
        ],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let rewrite = direct_callee_captured_upvalue_rewrite(&rt, &closure)
        .expect("captured Buffer + numeric sink should rewrite");
    assert_eq!(
        rewrite.host_object_specs.len(),
        1,
        "captured Buffer receiver should become a stable host-object fact"
    );
    assert_eq!(
        rewrite.host_object_guards.len(),
        1,
        "captured Buffer receiver must carry a runtime identity guard"
    );
    assert_eq!(
        rewrite.numeric_specs.len(),
        0,
        "captured sink is carried by the direct-callee arg0/writeback ABI"
    );
    assert_eq!(
        rewrite.numeric_writebacks.len(),
        1,
        "captured sink mutation must remain an explicit writeback contract"
    );
    assert_eq!(
        rewrite.proto.params, 1,
        "single captured numeric writeback should be supplied as arg0"
    );
    assert_eq!(
        rewrite.proto.bytecode.last().copied(),
        Some(Op::Return as u8),
        "single captured numeric writeback should return the updated local"
    );
    assert!(
        rewrite.proto.bytecode.len() > closure.proto.bytecode.len(),
        "rewrite must materialize stable upvalue preloads in the callee bytecode"
    );
}

#[test]
fn entry_numeric_captured_state_probe_rewrites_finite_int_loads_and_stores() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "entry-numeric-captured-state-test".to_string();
    proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "a".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(1),
            name: "b".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(2),
            name: "source".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(3),
            name: "truthy".to_string(),
            is_fn_self_name: false,
        },
    ];
    proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::StoreUpvalueRaw as u8,
        1,
        0,
        Op::LoadUpvalue as u8,
        1,
        0,
        Op::Pop as u8,
        Op::LoadUpvalue as u8,
        2,
        0,
        Op::Pop as u8,
        Op::LoadUpvalue as u8,
        3,
        0,
        Op::JumpIfFalse as u8,
        1,
        0,
        0,
        0,
        Op::Return as u8,
    ];
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto.clone()).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(1.0))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(2.0))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::String(
                std::rc::Rc::new(crate::value::JsString::from("abc")),
            ))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Boolean(true))),
        ],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let probe = entry_numeric_captured_state_probe_for_closure(&closure, &proto)
        .expect("finite numeric captured cells should rewrite to locals");
    assert_eq!(
        probe.numeric_specs.len(),
        2,
        "both loaded finite numeric cells should publish preload specs"
    );
    assert_eq!(
        probe.numeric_writebacks.len(),
        1,
        "stored finite numeric cell should publish one writeback contract"
    );
    assert_eq!(
        probe.string_specs.len(),
        1,
        "read-only string captured cell should publish a string preload spec"
    );
    assert_eq!(
        probe.boolean_truthy_rewrites, 1,
        "boolean captured cell should rewrite only in immediate truthiness branch context"
    );

    let mut pc = 0usize;
    let mut saw_store_local = false;
    let mut saw_raw_upvalue_store = false;
    let mut saw_boolean_upvalue_load = false;
    while pc < probe.proto.bytecode.len() {
        let op_pc = pc;
        let Some(op) = consume_op(&probe.proto.bytecode, &mut pc) else {
            panic!("rewritten bytecode should remain decodable");
        };
        saw_store_local |= matches!(op, Op::StoreLocal);
        saw_raw_upvalue_store |= matches!(op, Op::StoreUpvalueRaw);
        saw_boolean_upvalue_load |=
            matches!(op, Op::LoadUpvalue) && decode_u16(&probe.proto.bytecode, pc) == 3;
        pc += op.operand_size();
        if op_pc == pc {
            panic!("bytecode decode must advance");
        }
    }
    assert!(
        saw_store_local,
        "captured store must lower to a local store"
    );
    assert!(
        !saw_raw_upvalue_store,
        "rewritten bytecode must not retain the captured raw store"
    );
    assert!(
        !saw_boolean_upvalue_load,
        "truthiness-only boolean captured load should lower to a literal branch operand"
    );
}

#[test]
fn entry_numeric_captured_state_probe_preserves_generated_numeric_local_preload() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "entry-numeric-generated-local-preload-test".to_string();
    proto.locals = vec![
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: "unused".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: "lastLineStart".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    proto.upvalues = vec![rusty_js_bytecode::compiler::UpvalueDescriptor {
        source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
        name: "tokenStart".to_string(),
        is_fn_self_name: false,
    }];
    proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::InitLocal as u8,
        1,
        0,
        Op::LoadLocal as u8,
        1,
        0,
        Op::Return as u8,
    ];
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto.clone()).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![std::rc::Rc::new(crate::value::CapturedCell::new(
            Value::Number(17.0),
        ))],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let probe = entry_numeric_captured_state_probe_for_closure(&closure, &proto)
        .expect("finite numeric captured local preload should rewrite");
    assert_eq!(
        probe.numeric_specs,
        vec![rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot: 1 }],
        "generated destination local should become the stable numeric preload fact"
    );
    assert_eq!(
        probe.proto.locals.len(),
        proto.locals.len(),
        "direct generated local preload must not allocate a redundant synthetic local"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_contract_materializes_numeric_writebacks() {
    let proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: vec![
            rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot: 8 },
            rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot: 2 },
            rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot: 8 },
        ],
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: vec![
            DirectCalleeNumericWriteback {
                upvalue_slot: 1,
                local_slot: 7,
                value_bits: 0,
            },
            DirectCalleeNumericWriteback {
                upvalue_slot: 2,
                local_slot: 3,
                value_bits: 0,
            },
            DirectCalleeNumericWriteback {
                upvalue_slot: 3,
                local_slot: 7,
                value_bits: 0,
            },
        ],
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: Vec::new(),
    };

    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("numeric writebacks require a scalar storeback contract");
    assert_eq!(contract.payload_slots, vec![2, 8]);
    assert_eq!(contract.storeback_slots, Some(vec![3, 7]));
    assert!(contract.i64_payload_slots.is_empty());
    assert!(contract.object_payload_slots.is_empty());
    assert!(contract.storeback_suffix_literals.is_empty());
}

#[test]
fn entry_numeric_captured_state_storeback_refuses_boolean_value_bytecode() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    encode_op(&mut proto.bytecode, Op::StrictEq);
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: Vec::new(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: vec![DirectCalleeNumericWriteback {
            upvalue_slot: 0,
            local_slot: 0,
            value_bits: 0,
        }],
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: Vec::new(),
    };

    assert!(
        entry_numeric_captured_state_storeback_contract(&probe).is_none(),
        "the scalar return ABI must not admit a boolean-producing closure"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_publication_names_scanner_blockers() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: Vec::new(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: vec![
            DirectCalleeNumericWriteback {
                upvalue_slot: 1,
                local_slot: 203,
                value_bits: 0,
            },
            DirectCalleeNumericWriteback {
                upvalue_slot: 2,
                local_slot: 204,
                value_bits: 0,
            },
        ],
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: vec![DirectCalleeValueWriteback { upvalue_slot: 14 }],
    };
    let contract = rusty_js_jit::OsrScalarStorebackContract {
        payload_slots: vec![0, 37, 39, 203, 204, 205, 206, 207, 208, 217, 232, 235],
        i64_payload_slots: Vec::new(),
        object_payload_slots: Vec::new(),
        string_payload_slots: Vec::new(),
        storeback_slots: Some(vec![203, 204, 205, 206, 208]),
        storeback_suffix_literals: Vec::new(),
    };

    let deopt_sites = scanner_side_effect_deopt_sites(29);
    let (status, next) =
        entry_numeric_captured_state_storeback_publication_status(&probe, &contract, &deopt_sites);
    assert!(status.contains("boolean-payload-slot37"), "{status}");
    assert!(status.contains("multi-numeric-writeback"), "{status}");
    assert!(status.contains("value-writeback-cell"), "{status}");
    assert!(status.contains("deopt-publication"), "{status}");
    assert_eq!(
        next,
        "derive-storeback-runtime-invocation-and-deopt-publication"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_publication_accepts_pure_numeric_nested_local_capture_with_inherited_state(
) {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "nested-captured-callback".to_string();
    proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Upvalue(1),
            name: "calls".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Upvalue(2),
            name: "total".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "x".to_string(),
            is_fn_self_name: false,
        },
    ];
    proto.locals = (0..6)
        .map(|slot| rusty_js_bytecode::compiler::LocalDescriptor {
            name: format!("<local@{slot}>"),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [2, 3, 4]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [4, 5]
            .into_iter()
            .enumerate()
            .map(|(upvalue_slot, local_slot)| DirectCalleeNumericWriteback {
                upvalue_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: Vec::new(),
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("nested numeric writebacks require a storeback contract");

    let (status, next) =
        entry_numeric_captured_state_storeback_publication_status(&probe, &contract, &[]);
    assert_eq!(status, "runtime-publication-covered");
    assert_eq!(
        next,
        "derive-default-policy-after-runtime-publication-witness"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_publication_refuses_mixed_capture_with_unpublished_value_writeback(
) {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "nested-captured-callback-with-value-writeback".to_string();
    proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Upvalue(1),
            name: "calls".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "x".to_string(),
            is_fn_self_name: false,
        },
    ];
    proto.locals = (0..4)
        .map(|slot| rusty_js_bytecode::compiler::LocalDescriptor {
            name: format!("<local@{slot}>"),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [2]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: vec![DirectCalleeNumericWriteback {
            upvalue_slot: 0,
            local_slot: 3,
            value_bits: 0,
        }],
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: vec![DirectCalleeValueWriteback { upvalue_slot: 1 }],
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("numeric writeback requires a storeback contract");

    let (status, next) =
        entry_numeric_captured_state_storeback_publication_status(&probe, &contract, &[]);
    assert!(
        status.contains("nested-local-capture-with-inherited-state"),
        "{status}"
    );
    assert!(status.contains("value-writeback-cell"), "{status}");
    assert_eq!(
        next,
        "derive-storeback-runtime-invocation-and-deopt-publication"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_contract_marks_scanner_boolean_payload_i64() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            0 => local("<scoped@0>ch"),
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [203, 204, 205, 206, 208]
            .into_iter()
            .map(|local_slot| DirectCalleeNumericWriteback {
                upvalue_slot: local_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: Vec::new(),
    };

    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("scanner numeric writebacks require a storeback contract");
    assert_eq!(
        contract.payload_slots,
        vec![0, 37, 39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
    );
    assert_eq!(contract.i64_payload_slots, vec![37]);
    assert_eq!(
        contract.storeback_slots,
        Some(vec![203, 204, 205, 206, 208])
    );

    let (status, _) =
        entry_numeric_captured_state_storeback_publication_status(&probe, &contract, &[]);
    assert!(
        !status.contains("boolean-payload-slot37"),
        "slot 37 should be carried by the i64/Boolean payload lane: {status}"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_publication_accepts_scanner_multi_numeric_slots() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            0 => local("<scoped@0>ch"),
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [203, 204, 205, 206, 208]
            .into_iter()
            .map(|local_slot| DirectCalleeNumericWriteback {
                upvalue_slot: local_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: Vec::new(),
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("scanner numeric writebacks require a storeback contract");

    let deopt_sites = scanner_side_effect_deopt_sites(29);
    let (status, next) =
        entry_numeric_captured_state_storeback_publication_status(&probe, &contract, &deopt_sites);
    assert!(
        !status.contains("boolean-payload-slot37"),
        "slot 37 should already be carried by the i64/Boolean payload lane: {status}"
    );
    assert!(
        !status.contains("multi-numeric-writeback"),
        "exact storeback slot coverage should publish the scanner numeric writeback map: {status}"
    );
    assert!(!status.contains("value-writeback-cell"), "{status}");
    assert!(status.contains("deopt-publication"), "{status}");
    assert_eq!(
        next,
        "derive-storeback-runtime-invocation-and-deopt-publication"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_publication_accepts_scanner_value_writeback_cell() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            0 => local("<scoped@0>ch"),
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [203, 204, 205, 206, 208]
            .into_iter()
            .map(|local_slot| DirectCalleeNumericWriteback {
                upvalue_slot: local_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: vec![DirectCalleeValueWriteback { upvalue_slot: 14 }],
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("scanner numeric writebacks require a storeback contract");

    let deopt_sites = scanner_side_effect_deopt_sites(28);
    let (status, next) =
        entry_numeric_captured_state_storeback_publication_status(&probe, &contract, &deopt_sites);
    assert!(
        !status.contains("boolean-payload-slot37"),
        "slot 37 should already be carried by the i64/Boolean payload lane: {status}"
    );
    assert!(
        !status.contains("multi-numeric-writeback"),
        "numeric writebacks should be covered by exact storeback slots: {status}"
    );
    assert!(
        !status.contains("value-writeback-cell"),
        "scanner-exact single value writeback should be covered by the value-cell channel: {status}"
    );
    assert!(status.contains("deopt-publication"), "{status}");
    assert_eq!(
        next,
        "derive-storeback-runtime-invocation-and-deopt-publication"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_publication_accepts_scanner_deopt_sites() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            0 => local("<scoped@0>ch"),
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [203, 204, 205, 206, 208]
            .into_iter()
            .map(|local_slot| DirectCalleeNumericWriteback {
                upvalue_slot: local_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: vec![DirectCalleeValueWriteback { upvalue_slot: 14 }],
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("scanner numeric writebacks require a storeback contract");
    let deopt_sites = scanner_side_effect_deopt_sites(29);

    let (status, next) =
        entry_numeric_captured_state_storeback_publication_status(&probe, &contract, &deopt_sites);
    assert!(
        !status.contains("boolean-payload-slot37"),
        "slot 37 should already be carried by the i64/Boolean payload lane: {status}"
    );
    assert!(
        !status.contains("multi-numeric-writeback"),
        "numeric writebacks should be covered by exact storeback slots: {status}"
    );
    assert!(
        !status.contains("value-writeback-cell"),
        "scanner-exact single value writeback should be covered by the value-cell channel: {status}"
    );
    assert!(
        !status.contains("deopt-publication"),
        "scanner side-effect deopt sites should be covered by the frame-base deopt publication contract: {status}"
    );
    assert_eq!(status, "runtime-publication-covered");
    assert_eq!(
        next,
        "derive-default-policy-after-runtime-publication-witness"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_runtime_invocation_names_scanner_adapter_gap() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            0 => local("<scoped@0>ch"),
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [203, 204, 205, 206, 208]
            .into_iter()
            .map(|local_slot| DirectCalleeNumericWriteback {
                upvalue_slot: local_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: vec![DirectCalleeValueWriteback { upvalue_slot: 14 }],
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("scanner numeric writebacks require a storeback contract");
    let deopt_sites = scanner_side_effect_deopt_sites(29);

    let (status, next) = entry_numeric_captured_state_storeback_runtime_invocation_status(
        &probe,
        &contract,
        &deopt_sites,
        "runtime-publication-covered",
    );

    assert!(status.contains("mixed-i64-payload-slot37"), "{status}");
    assert!(
        status.contains("multi-numeric-storeback-out-buffer"),
        "{status}"
    );
    assert!(status.contains("value-writeback-cell-channel"), "{status}");
    assert!(
        status.contains("deopt-bearing-entry-resume-transport"),
        "{status}"
    );
    assert_eq!(next, "derive-mixed-storeback-runtime-marshalling-adapter");
}

#[test]
fn entry_numeric_captured_state_storeback_runtime_invocation_admits_single_numeric_writeback() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "add".to_string();
    proto.locals = (0..8)
        .map(|slot| match slot {
            7 => local("<scoped@7>calls"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: vec![rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot: 7 }],
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: vec![DirectCalleeNumericWriteback {
            upvalue_slot: 0,
            local_slot: 7,
            value_bits: 0,
        }],
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: Vec::new(),
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("single numeric writeback requires a storeback contract");

    let (status, next) = entry_numeric_captured_state_storeback_runtime_invocation_status(
        &probe,
        &contract,
        &[],
        "runtime-publication-covered",
    );

    assert_eq!(status, "runtime-invocation-covered");
    assert_eq!(
        next,
        "derive-default-policy-after-runtime-invocation-witness"
    );
}

#[test]
fn site338_post343_suffix_fact_owns_i64_and_f64_generated_temp_storebacks() {
    let i64_slots = [24_u16, 25];
    let f64_slots = [13_u16, 14, 15, 16];
    let live_in_numeric_slots = [5_u16, 6, 7, 9, 10, 11, 15, 16];
    let storeback_slots = [6_usize, 7, 9, 10, 11, 13, 14, 15, 16, 17, 24, 25];

    assert!(
        site338_post343_generated_temp_storeback_slots_owned_by_suffix(
            &i64_slots,
            &f64_slots,
            &live_in_numeric_slots,
            &storeback_slots,
        ),
        "generated i64 temp slots like 24/25 are suffix-owned storebacks, not live-in entry guards",
    );
}

#[test]
fn site338_stale_coordinate_refuses_short_local_tables_only() {
    assert!(site338_stale_coordinate_local_table_refused(
        338, 226, 343, 21
    ));
    assert!(!site338_stale_coordinate_local_table_refused(
        338, 226, 343, 26
    ));
    assert!(!site338_stale_coordinate_local_table_refused(
        502, 226, 343, 21
    ));
    assert!(!site338_stale_coordinate_local_table_refused(
        338, 343, 605, 21
    ));
}

#[test]
fn site338_mandelbrot_slot_map_uses_semantic_local_names() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Let,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let locals = vec![
        local("N"),
        local("sum"),
        local("<scoped@2>y"),
        local("<scoped@3>ci"),
        local("<scoped@4>byteAcc"),
        local("<scoped@5>bitNum"),
        local("<scoped@6>x"),
        local("<scoped@7>cr"),
        local("<scoped@8>zr"),
        local("<scoped@9>zi"),
        local("<scoped@10>tr"),
        local("<scoped@11>ti"),
        local("<scoped@12>i"),
    ];

    assert_eq!(
        site338_mandelbrot_slot_map_from_locals(&locals),
        Some(Site338MandelbrotSlotMap {
            n: 0,
            sum: 1,
            y: 2,
            ci: 3,
            byte_acc: 4,
            bit_num: 5,
            x: 6,
            cr: 7,
            zr: 8,
            zi: 9,
            tr: 10,
            ti: 11,
            i: 12,
        })
    );
    assert!(site338_mandelbrot_slot_map_from_locals(&locals[..12]).is_none());

    let renamed_top_level_locals = vec![
        local("SCALE"),
        local("DIM"),
        local("acc"),
        local("<scoped@3>row"),
        local("<scoped@4>imag"),
        local("<scoped@5>pack"),
        local("<scoped@6>bits"),
        local("<scoped@7>col"),
        local("<scoped@8>real"),
        local("<scoped@9>zr2"),
        local("<scoped@10>zi2"),
        local("<scoped@11>tr2"),
        local("<scoped@12>ti2"),
        local("<scoped@13>iter"),
    ];
    assert!(
        site338_mandelbrot_neutral_top_level_slot_map_from_locals(&renamed_top_level_locals)
            .is_none()
    );

    let function_frame_locals = vec![
        local("sum"),
        local("<scoped@1>y"),
        local("<scoped@2>ci"),
        local("<scoped@3>byteAcc"),
        local("<scoped@4>bitNum"),
        local("<scoped@5>x"),
        local("<scoped@6>cr"),
        local("<scoped@7>zr"),
        local("<scoped@8>zi"),
        local("<scoped@9>tr"),
        local("<scoped@10>ti"),
        local("<scoped@11>i"),
    ];
    assert_eq!(
        site338_mandelbrot_function_frame_slot_map_from_locals(&function_frame_locals),
        Some(Site338MandelbrotSlotMap {
            n: usize::MAX,
            sum: 0,
            y: 1,
            ci: 2,
            byte_acc: 3,
            bit_num: 4,
            x: 5,
            cr: 6,
            zr: 7,
            zi: 8,
            tr: 9,
            ti: 10,
            i: 11,
        })
    );
    assert!(site338_mandelbrot_slot_map_from_locals(&function_frame_locals).is_none());
}

#[test]
fn entry_numeric_captured_state_storeback_marshalling_names_payload_source_gap() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            0 => local("<scoped@0>ch"),
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [203, 204, 205, 206, 208]
            .into_iter()
            .map(|local_slot| DirectCalleeNumericWriteback {
                upvalue_slot: local_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: vec![DirectCalleeValueWriteback { upvalue_slot: 14 }],
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("scanner numeric writebacks require a storeback contract");

    let (status, next) =
        entry_numeric_captured_state_storeback_marshalling_source_status(&probe, &contract);

    assert!(
        status.contains("f64_payload_slots=[0]"),
        "slot 0 must be surfaced as a missing f64 source before runtime marshalling: {status}"
    );
    assert!(
        status.contains("i64_payload_slots=[37]"),
        "slot 37 must be surfaced as a missing i64 source before runtime marshalling: {status}"
    );
    assert_eq!(next, "derive-mixed-storeback-payload-source-publication");
}

#[test]
fn entry_numeric_captured_state_storeback_payload_source_kinds_route_scoped_locals() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            0 => local("<scoped@0>ch"),
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [203, 204, 205, 206, 208]
            .into_iter()
            .map(|local_slot| DirectCalleeNumericWriteback {
                upvalue_slot: local_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: vec![DirectCalleeValueWriteback { upvalue_slot: 14 }],
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("scanner numeric writebacks require a storeback contract");

    let (status, next) =
        entry_numeric_captured_state_storeback_payload_source_kind_status(&probe, &contract);

    assert!(
        status.contains("0:<scoped@0>ch:scoped-local"),
        "slot 0 should be classified as a scoped local source, not a captured cell: {status}"
    );
    assert!(
        status.contains("37:<scoped@37>isJSDoc2:scoped-local"),
        "slot 37 should be classified as a scoped Boolean local source, not a captured cell: {status}"
    );
    assert_eq!(
        next,
        "derive-region-local-materialization-before-runtime-adapter"
    );
}

#[test]
fn entry_numeric_captured_state_storeback_region_local_materialization_names_prefix_owner() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "scan".to_string();
    proto.locals = (0..242)
        .map(|slot| match slot {
            0 => local("<scoped@0>ch"),
            37 => local("<scoped@37>isJSDoc2"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    proto.bytecode = vec![
        Op::PushI32 as u8,
        47,
        0,
        0,
        0,
        Op::InitLocal as u8,
        0,
        0,
        Op::PushFalse as u8,
        Op::InitLocal as u8,
        37,
        0,
        Op::LoadLocal as u8,
        0,
        0,
        Op::LoadLocal as u8,
        37,
        0,
        Op::ReturnUndef as u8,
    ];
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: [39, 203, 204, 205, 206, 207, 208, 217, 232, 235]
            .into_iter()
            .map(|local_slot| rusty_js_jit::StableNumericUpvaluePreloadSpec {
                local_slot: local_slot as u16,
            })
            .collect(),
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: [203, 204, 205, 206, 208]
            .into_iter()
            .map(|local_slot| DirectCalleeNumericWriteback {
                upvalue_slot: local_slot,
                local_slot: local_slot as u16,
                value_bits: 0,
            })
            .collect(),
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: vec![DirectCalleeValueWriteback { upvalue_slot: 14 }],
    };
    let contract = entry_numeric_captured_state_storeback_contract(&probe)
        .expect("scanner numeric writebacks require a storeback contract");

    let (status, next) = entry_numeric_captured_state_storeback_region_local_materialization_status(
        &probe, &contract,
    );

    assert!(
        status.contains("0:<scoped@0>ch:first_write=Some(5):first_read=Some(12):generated-prefix-materializes-before-read"),
        "slot 0 should be attributed to generated prefix materialization: {status}"
    );
    assert!(
        status.contains("37:<scoped@37>isJSDoc2:first_write=Some(9):first_read=Some(15):generated-prefix-materializes-before-read"),
        "slot 37 should be attributed to generated prefix materialization: {status}"
    );
    assert_eq!(
        next,
        "derive-generated-region-boundary-payload-elision-or-prefix-entry"
    );
}

#[test]
fn entry_numeric_captured_state_prefix_region_split_does_not_require_scanner_slot37() {
    let local = |name: &str| rusty_js_bytecode::compiler::LocalDescriptor {
        name: name.to_string(),
        kind: rusty_js_ast::VariableKind::Var,
        depth: 0,
        top_level_lexical: false,
        script_global_var: false,
        pure_local_no_mirror: false,
    };
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "mul".to_string();
    proto.locals = (0..8)
        .map(|slot| match slot {
            0 => local("<entry.numeric-upvalue.0.calls>"),
            _ => local(&format!("<local@{slot}>")),
        })
        .collect();
    proto.bytecode = vec![
        Op::PushI32 as u8,
        0,
        0,
        0,
        0,
        Op::InitLocal as u8,
        0,
        0,
        Op::LoadLocal as u8,
        0,
        0,
        Op::JumpIfTrue as u8,
        0,
        0,
        0,
        0,
    ];
    let jump_pc = 11usize;
    let operand_end = jump_pc + 5;
    let target = 8usize;
    let disp = (target as i32) - (operand_end as i32);
    proto.bytecode[jump_pc + 1..jump_pc + 5].copy_from_slice(&disp.to_le_bytes());
    let probe = EntryNumericCapturedStateProbe {
        proto,
        numeric_specs: vec![rusty_js_jit::StableNumericUpvaluePreloadSpec { local_slot: 7 }],
        object_specs: Vec::new(),
        string_specs: Vec::new(),
        boolean_truthy_rewrites: 0,
        numeric_writebacks: vec![DirectCalleeNumericWriteback {
            upvalue_slot: 0,
            local_slot: 7,
            value_bits: 0,
        }],
        numeric_writeback_non_cell_upvalues: Vec::new(),
        value_writebacks: Vec::new(),
    };

    let (status, next) =
        entry_numeric_captured_state_storeback_prefix_entry_region_split_status(&probe);

    assert!(
        status.contains("tracked_slots=[0]"),
        "non-scanner numeric entries should not inherit scanner slot 37: {status}"
    );
    assert!(
        status.contains("all_required_slots_materialized=true"),
        "slot 0 materialization should be sufficient for this generic entry: {status}"
    );
    assert_eq!(next, "derive-prefix-entry-dispatch-region-clone");
}

#[test]
fn entry_numeric_captured_state_probe_admits_call4_undefined_value_writeback_lane() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "entry-comment-directive-value-writeback-test".to_string();
    proto.locals = vec![
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: "slice".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: "regex".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: "tokenStart".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "appendIfCommentDirective".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(1),
            name: "commentDirectives".to_string(),
            is_fn_self_name: false,
        },
    ];
    proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::LoadUpvalue as u8,
        1,
        0,
        Op::LoadLocal as u8,
        0,
        0,
        Op::LoadLocal as u8,
        1,
        0,
        Op::LoadLocal as u8,
        2,
        0,
        Op::Call as u8,
        4,
        Op::Dup as u8,
        Op::StoreUpvalue as u8,
        1,
        0,
        Op::Pop as u8,
        Op::ReturnUndef as u8,
    ];
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto.clone()).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Object(
                rusty_js_gc::ObjectId(1),
            ))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined)),
        ],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let probe = entry_numeric_captured_state_probe_for_closure(&closure, &proto)
        .expect("undefined Call4 value writeback lane should rewrite");
    assert_eq!(probe.value_writebacks.len(), 1);
    assert_eq!(probe.value_writebacks[0].upvalue_slot, 1);
    assert!(
        probe
            .proto
            .bytecode
            .iter()
            .any(|byte| *byte == Op::PushUndef as u8),
        "undefined captured argument should materialize as a PushUndefined lane"
    );
}

#[test]
fn lejit_entry_captured_value_next_names_omitted_arg_helper_writeback_abi() {
    let mut rt = Runtime::new();

    let mut helper_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    helper_proto.display_name = "scanString".to_string();
    helper_proto.params = 1;
    helper_proto.bytecode = vec![Op::ReturnUndef as u8];
    let helper_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(helper_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: Vec::new(),
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    let mut helper_object = crate::value::Object::new_ordinary();
    helper_object.internal_kind = crate::value::InternalKind::Closure(Box::new(helper_closure));
    let helper_id = rt.alloc_object(helper_object);

    let mut owner_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    owner_proto.display_name = "scan".to_string();
    owner_proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "scanString".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(1),
            name: "tokenValue".to_string(),
            is_fn_self_name: false,
        },
    ];
    let owner_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(owner_proto.clone()).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Object(helper_id))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined)),
        ],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let mut rewritten = owner_proto;
    rewritten.bytecode = vec![
        Op::LoadLocal as u8,
        95,
        0,
        Op::Call as u8,
        0,
        Op::Dup as u8,
        Op::StoreUpvalue as u8,
        1,
        0,
        Op::ReturnUndef as u8,
    ];

    assert_eq!(
        lejit_entry_captured_value_writeback_next(&rt, &owner_closure, &rewritten, "scanString"),
        "derive-omitted-arg-helper-value-return-captured-writeback-abi"
    );
    let token_context = lejit_entry_token_value_store_context(&owner_closure, &rewritten);
    assert!(
        token_context.contains("window=[0:LoadLocal 95;3:Call 0;5:Dup;6:StoreUpvalue 1]"),
        "tokenValue publication window should name the direct call/writeback source: {token_context}"
    );
    assert!(
        token_context.contains("post_store=[9:ReturnUndef]"),
        "tokenValue diagnostics must expose post-store liveness/continuation: {token_context}"
    );
}

#[test]
fn lejit_entry_captured_publication_next_names_scanner_storeback_abi_gap() {
    assert_eq!(
        lejit_entry_captured_publication_next(5, 1, 29),
        "derive-multi-numeric-value-writeback-deopt-bearing-entry-storeback-abi",
        "scanner captured entry compile-ok shape must route to the exact storeback ABI gap"
    );
    assert_eq!(
        lejit_entry_captured_publication_next(1, 0, 0),
        "derive-single-numeric-writeback-entry-publication",
        "existing one-writeback no-deopt policy remains a separate covered case"
    );
    assert_eq!(
        lejit_entry_captured_publication_next(0, 1, 0),
        "derive-value-writeback-entry-cell-publication",
        "value-only publication must not be collapsed into numeric storeback"
    );
    assert_eq!(
        lejit_entry_captured_publication_next(2, 0, 3),
        "derive-multi-numeric-deopt-bearing-entry-storeback-abi",
        "multi numeric + deopt without value writeback has its own ABI coordinate"
    );
    assert_eq!(
        lejit_entry_captured_publication_next(0, 0, 2),
        "derive-entry-this-captured-state-runtime-compile-path",
        "deopt-only transformed entries must first route to runtime compile-path publication"
    );
}

#[test]
fn lejit_entry_captured_publication_next_routes_scanner_after_storeback_publication() {
    let raw_next = lejit_entry_captured_publication_next(5, 1, 29);

    assert_eq!(
        lejit_entry_captured_publication_next_with_storeback_publication(
            raw_next,
            "runtime-publication-covered",
            "derive-default-policy-after-runtime-publication-witness"
        ),
        "derive-default-policy-after-runtime-publication-witness",
        "once scanner storeback publication is covered, the next receiver is Tier F policy"
    );
    assert_eq!(
        lejit_entry_captured_publication_next_with_storeback_publication(
            raw_next,
            "runtime-publication-missing blockers=[deopt-publication]",
            "derive-default-policy-after-runtime-publication-witness"
        ),
        raw_next,
        "open publication blockers must keep the ABI receiver active"
    );
}

#[test]
fn lejit_direct0_value_store_dead_bridge_publishes_string_value() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();

        let mut constants = rusty_js_bytecode::ConstantsPool::new();
        let value_idx = constants.intern(Constant::String("tok".to_string()));
        let mut helper_proto = empty_proto_with_constants(constants);
        helper_proto.display_name = "scanString".to_string();
        helper_proto.params = 1;
        helper_proto.bytecode = vec![
            Op::PushConst as u8,
            value_idx as u8,
            (value_idx >> 8) as u8,
            Op::Return as u8,
        ];
        let helper_closure = crate::value::ClosureInternals {
            proto: std::rc::Rc::new(helper_proto).into(),
            creation_realm: 0,
            creation_global: None,
            import_meta: None,
            upvalues: Vec::new(),
            captured_bindings: Vec::new(),
            is_arrow: true,
            bound_this: None,
            bound_this_cell: None,
            bound_derived_initial_this: None,
            bound_executing_function: None,
            bound_new_target: None,
            bound_new_target_allowed: false,
            bound_arguments_forbidden: false,
            captured_with_env_stack: Vec::new(),
            call_count: std::cell::Cell::new(0),
            jit_disabled: std::cell::Cell::new(false),
            tb_metadata_ptr: std::cell::Cell::new(None),
            arity2_numeric_leaf_memo: std::cell::Cell::new(None),
        };
        let mut helper_object = crate::value::Object::new_ordinary();
        helper_object.internal_kind = crate::value::InternalKind::Closure(Box::new(helper_closure));
        let helper_id = rt.alloc_object(helper_object);
        let token_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined));

        let rt_ptr = &mut rt as *mut Runtime as usize;
        rusty_js_jit::set_current_runtime(rt_ptr);
        rusty_js_jit::set_current_proto(0);
        Runtime::install_jit_getprop_helper();
        let status = rusty_js_jit::deopt::jit_call_direct0_value_store_dead(
            helper_id.0 as i64,
            std::rc::Rc::as_ptr(&token_cell) as i64,
        );
        rusty_js_jit::clear_current_runtime();
        rusty_js_jit::clear_current_proto();

        assert_eq!(status, 1, "dead-result value writeback bridge should hit");
        let stored = token_cell.borrow();
        assert!(
            matches!(&*stored, Value::String(s) if s.as_str() == "tok"),
            "bridge must publish the helper's JS Value into the captured cell, got {stored:?}"
        );
    });
}

#[test]
fn lejit_direct0_value_store_dead_upvalue_channel_publishes_string_value() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();

        let mut constants = rusty_js_bytecode::ConstantsPool::new();
        let value_idx = constants.intern(Constant::String("tok".to_string()));
        let mut helper_proto = empty_proto_with_constants(constants);
        helper_proto.display_name = "scanString".to_string();
        helper_proto.params = 1;
        helper_proto.bytecode = vec![
            Op::PushConst as u8,
            value_idx as u8,
            (value_idx >> 8) as u8,
            Op::Return as u8,
        ];
        let helper_closure = crate::value::ClosureInternals {
            proto: std::rc::Rc::new(helper_proto).into(),
            creation_realm: 0,
            creation_global: None,
            import_meta: None,
            upvalues: Vec::new(),
            captured_bindings: Vec::new(),
            is_arrow: true,
            bound_this: None,
            bound_this_cell: None,
            bound_derived_initial_this: None,
            bound_executing_function: None,
            bound_new_target: None,
            bound_new_target_allowed: false,
            bound_arguments_forbidden: false,
            captured_with_env_stack: Vec::new(),
            call_count: std::cell::Cell::new(0),
            jit_disabled: std::cell::Cell::new(false),
            tb_metadata_ptr: std::cell::Cell::new(None),
            arity2_numeric_leaf_memo: std::cell::Cell::new(None),
        };
        let mut helper_object = crate::value::Object::new_ordinary();
        helper_object.internal_kind = crate::value::InternalKind::Closure(Box::new(helper_closure));
        let helper_id = rt.alloc_object(helper_object);
        let token_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined));
        let token_slot = 14_i64;

        let rt_ptr = &mut rt as *mut Runtime as usize;
        rusty_js_jit::set_current_runtime(rt_ptr);
        rusty_js_jit::set_current_proto(0);
        Runtime::install_jit_getprop_helper();
        rusty_js_jit::deopt::set_current_value_writeback_cells(&[(
            token_slot,
            std::rc::Rc::as_ptr(&token_cell) as i64,
        )]);
        let status = rusty_js_jit::deopt::jit_call_direct0_value_store_dead_upvalue(
            helper_id.0 as i64,
            token_slot,
        );
        rusty_js_jit::deopt::clear_current_value_writeback_cells();
        let missing_status = rusty_js_jit::deopt::jit_call_direct0_value_store_dead_upvalue(
            helper_id.0 as i64,
            token_slot,
        );
        rusty_js_jit::clear_current_runtime();
        rusty_js_jit::clear_current_proto();

        assert_eq!(
            status, 1,
            "slot-channel bridge should resolve the captured tokenValue cell"
        );
        assert_eq!(
            missing_status, -1,
            "slot-channel bridge must fail closed after channel clear"
        );
        let stored = token_cell.borrow();
        assert!(
            matches!(&*stored, Value::String(s) if s.as_str() == "tok"),
            "slot-channel bridge must publish the helper's JS Value into the captured cell, got {stored:?}"
        );
    });
}

#[test]
fn lejit_direct4_mixed_value_store_dead_bridge_publishes_returned_value() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();

        let helper_object =
            crate::intrinsics::make_native_non_ctor("appendIfCommentDirective", 4, |_rt, args| {
                assert_eq!(args.len(), 4, "Call4 bridge must pass four JS Values");
                assert!(matches!(args[0], Value::Undefined));
                assert!(matches!(args[2], Value::Object(_)));
                assert!(matches!(args[3], Value::Number(17.0)));
                match &args[1] {
                    Value::String(s) if s.as_str() == "tok" => Ok(args[1].clone()),
                    other => panic!("arg1 must be the owned sliced text Value, got {other:?}"),
                }
            });
        let helper_id = rt.alloc_object(helper_object);
        let regex_id = rt.alloc_object(crate::value::Object::new_ordinary());
        let comment_directives_cell =
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined));
        let arg0 = Value::Undefined;
        let arg1 = Value::String(std::rc::Rc::new(crate::value::JsString::from("tok")));
        let arg2 = Value::Object(regex_id);
        let arg3 = Value::Number(17.0);

        let rt_ptr = &mut rt as *mut Runtime as usize;
        rusty_js_jit::set_current_runtime(rt_ptr);
        rusty_js_jit::set_current_proto(0);
        Runtime::install_jit_getprop_helper();
        let status = rusty_js_jit::deopt::jit_call_direct4_value_store_dead(
            helper_id.0 as i64,
            std::rc::Rc::as_ptr(&comment_directives_cell) as i64,
            &arg0 as *const Value as i64,
            &arg1 as *const Value as i64,
            &arg2 as *const Value as i64,
            &arg3 as *const Value as i64,
        );
        let fail_closed_status = rusty_js_jit::deopt::jit_call_direct4_value_store_dead(
            helper_id.0 as i64,
            0,
            &arg0 as *const Value as i64,
            &arg1 as *const Value as i64,
            &arg2 as *const Value as i64,
            &arg3 as *const Value as i64,
        );
        rusty_js_jit::clear_current_runtime();
        rusty_js_jit::clear_current_proto();

        assert_eq!(status, 1, "Call4 mixed-Value bridge should hit");
        assert_eq!(
            fail_closed_status, -1,
            "Call4 mixed-Value bridge must fail closed without a writeback cell"
        );
        let stored = comment_directives_cell.borrow();
        assert!(
            matches!(&*stored, Value::String(s) if s.as_str() == "tok"),
            "Call4 bridge must publish the helper's returned JS Value, got {stored:?}"
        );
    });
}

#[test]
fn lejit_direct4_mixed_value_store_dead_upvalue_channel_publishes_returned_value() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();

        let helper_object =
            crate::intrinsics::make_native_non_ctor("appendIfCommentDirective", 4, |_rt, args| {
                assert_eq!(args.len(), 4);
                Ok(args[1].clone())
            });
        let helper_id = rt.alloc_object(helper_object);
        let regex_id = rt.alloc_object(crate::value::Object::new_ordinary());
        let comment_directives_cell =
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined));
        let comment_slot = 21_i64;
        let arg0 = Value::Undefined;
        let arg1 = Value::String(std::rc::Rc::new(crate::value::JsString::from("tok")));
        let arg2 = Value::Object(regex_id);
        let arg3 = Value::Number(17.0);

        let rt_ptr = &mut rt as *mut Runtime as usize;
        rusty_js_jit::set_current_runtime(rt_ptr);
        rusty_js_jit::set_current_proto(0);
        Runtime::install_jit_getprop_helper();
        rusty_js_jit::deopt::set_current_value_writeback_cells(&[(
            comment_slot,
            std::rc::Rc::as_ptr(&comment_directives_cell) as i64,
        )]);
        let status = rusty_js_jit::deopt::jit_call_direct4_value_store_dead_upvalue(
            helper_id.0 as i64,
            comment_slot,
            &arg0 as *const Value as i64,
            &arg1 as *const Value as i64,
            &arg2 as *const Value as i64,
            &arg3 as *const Value as i64,
        );
        rusty_js_jit::deopt::clear_current_value_writeback_cells();
        let missing_status = rusty_js_jit::deopt::jit_call_direct4_value_store_dead_upvalue(
            helper_id.0 as i64,
            comment_slot,
            &arg0 as *const Value as i64,
            &arg1 as *const Value as i64,
            &arg2 as *const Value as i64,
            &arg3 as *const Value as i64,
        );
        rusty_js_jit::clear_current_runtime();
        rusty_js_jit::clear_current_proto();

        assert_eq!(status, 1, "Call4 upvalue channel should resolve slot 21");
        assert_eq!(
            missing_status, -1,
            "Call4 upvalue channel must fail closed after channel clear"
        );
        let stored = comment_directives_cell.borrow();
        assert!(
            matches!(&*stored, Value::String(s) if s.as_str() == "tok"),
            "Call4 upvalue bridge must publish the helper's returned JS Value, got {stored:?}"
        );
    });
}

#[test]
fn direct_callee_value_writeback_cell_pairs_publish_upvalue_slots() {
    let token_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined));
    let comment_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Null));
    let writebacks = vec![
        DirectCalleeValueWriteback { upvalue_slot: 14 },
        DirectCalleeValueWriteback { upvalue_slot: 19 },
    ];
    let cells = vec![token_cell.clone(), comment_cell.clone()];
    let pairs = direct_callee_value_writeback_cell_pairs(&writebacks, &cells);
    assert_eq!(pairs.len(), 2);
    assert_eq!(pairs[0].0, 14);
    assert_eq!(pairs[0].1, std::rc::Rc::as_ptr(&token_cell) as i64);
    assert_eq!(pairs[1].0, 19);
    assert_eq!(pairs[1].1, std::rc::Rc::as_ptr(&comment_cell) as i64);
}

#[test]
fn direct_callee_captured_rewrite_records_dead_value_writeback_slot() {
    let mut rt = Runtime::new();

    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let value_idx = constants.intern(Constant::String("tok".to_string()));
    let mut helper_proto = empty_proto_with_constants(constants);
    helper_proto.display_name = "scanString".to_string();
    helper_proto.params = 1;
    helper_proto.bytecode = vec![
        Op::PushConst as u8,
        value_idx as u8,
        (value_idx >> 8) as u8,
        Op::Return as u8,
    ];
    let helper_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(helper_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: Vec::new(),
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    let mut helper_object = crate::value::Object::new_ordinary();
    helper_object.internal_kind = crate::value::InternalKind::Closure(Box::new(helper_closure));
    let helper_id = rt.alloc_object(helper_object);

    let mut scanner_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    scanner_proto.display_name = "scan".to_string();
    scanner_proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "scanString".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(1),
            name: "tokenValue".to_string(),
            is_fn_self_name: false,
        },
    ];
    scanner_proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::Call as u8,
        0,
        Op::Dup as u8,
        Op::StoreUpvalue as u8,
        1,
        0,
        Op::Pop as u8,
        Op::ReturnUndef as u8,
    ];
    let scanner_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(scanner_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Object(helper_id))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined)),
        ],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let rewrite = direct_callee_captured_upvalue_rewrite(&rt, &scanner_closure)
        .expect("scanner dead value writeback should rewrite");
    assert_eq!(rewrite.value_writebacks.len(), 1);
    assert_eq!(rewrite.value_writebacks[0].upvalue_slot, 1);

    rusty_js_jit::compile_function_with_stable_object_upvalue_preloads(
        &rewrite.proto,
        &rewrite.callee_specs,
        &[],
        &rewrite.host_object_specs,
        &rewrite.stable_object_specs,
        &rewrite.numeric_specs,
    )
    .expect("scanner dead value writeback pattern should lower into JIT");
}

#[test]
fn direct_callee_captured_rewrite_refuses_multi_arg_value_writeback_abi_by_name() {
    let mut rt = Runtime::new();

    let mut helper_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    helper_proto.display_name = "appendIfCommentDirective".to_string();
    helper_proto.params = 4;
    helper_proto.bytecode = vec![Op::ReturnUndef as u8];
    let helper_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(helper_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: Vec::new(),
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    let mut helper_object = crate::value::Object::new_ordinary();
    helper_object.internal_kind = crate::value::InternalKind::Closure(Box::new(helper_closure));
    let helper_id = rt.alloc_object(helper_object);

    let mut scanner_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    scanner_proto.display_name = "scan".to_string();
    scanner_proto.locals = vec![
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: "slice".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: "regex".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
        rusty_js_bytecode::compiler::LocalDescriptor {
            name: "tokenStart".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        },
    ];
    scanner_proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "appendIfCommentDirective".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(1),
            name: "commentDirectives".to_string(),
            is_fn_self_name: false,
        },
    ];
    scanner_proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::LoadUpvalue as u8,
        1,
        0,
        Op::LoadLocal as u8,
        0,
        0,
        Op::LoadLocal as u8,
        1,
        0,
        Op::LoadLocal as u8,
        2,
        0,
        Op::Call as u8,
        4,
        Op::Dup as u8,
        Op::StoreUpvalue as u8,
        1,
        0,
        Op::Pop as u8,
        Op::ReturnUndef as u8,
    ];
    let scanner_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(scanner_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Object(helper_id))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Undefined)),
        ],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    assert_eq!(
        direct_callee_captured_upvalue_rewrite(&rt, &scanner_closure).unwrap_err(),
        "captured mutable Value Call4 mixed-Value arg/result writeback lowering unsupported"
    );
}

#[test]
fn direct_callee_captured_upvalue_rewrite_publishes_captured_closure_callee() {
    let mut rt = Runtime::new();

    let mut inner_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    inner_proto.display_name = "direct-listener".to_string();
    inner_proto.params = 1;
    inner_proto.bytecode = vec![Op::ReturnUndef as u8];
    let inner_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(inner_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: Vec::new(),
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    let mut inner_object = crate::value::Object::new_ordinary();
    inner_object.internal_kind = crate::value::InternalKind::Closure(Box::new(inner_closure));
    let inner_id = rt.alloc_object(inner_object);

    let mut wrapper_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    wrapper_proto.display_name = "direct-listener-wrapper".to_string();
    wrapper_proto.params = 1;
    wrapper_proto.upvalues = vec![rusty_js_bytecode::compiler::UpvalueDescriptor {
        source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
        name: "directListener".to_string(),
        is_fn_self_name: false,
    }];
    wrapper_proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::LoadArg as u8,
        0,
        0,
        Op::Call as u8,
        1,
        Op::ReturnUndef as u8,
    ];
    let wrapper_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(wrapper_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![std::rc::Rc::new(crate::value::CapturedCell::new(
            Value::Object(inner_id),
        ))],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let rewrite = direct_callee_captured_upvalue_rewrite(&rt, &wrapper_closure)
        .expect("captured closure callee should publish as a stable callee fact");
    assert_eq!(rewrite.callee_specs.len(), 1);
    assert_eq!(rewrite.callee_guards.len(), 1);
    assert_eq!(
        rewrite.callee_specs[0].callee_payload,
        i64::from(inner_id.0)
    );
    assert_eq!(
        rewrite.numeric_writebacks.len(),
        0,
        "closure callee publication must not imply the numeric writeback ABI"
    );
    assert_eq!(
        rewrite.proto.params, 1,
        "param1 wrapper must still preserve its event argument"
    );
}

#[test]
fn direct_callee_captured_upvalue_rewrite_publishes_binary_trees_callee_pair() {
    let mut rt = Runtime::new();

    let mut make_tree_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    make_tree_proto.display_name = "makeTree".to_string();
    make_tree_proto.params = 1;
    make_tree_proto.bytecode = vec![Op::ReturnUndef as u8];
    let make_tree_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(make_tree_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: Vec::new(),
        captured_bindings: Vec::new(),
        is_arrow: false,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    let mut make_tree_object = crate::value::Object::new_ordinary();
    make_tree_object.internal_kind =
        crate::value::InternalKind::Closure(Box::new(make_tree_closure));
    let make_tree_id = rt.alloc_object(make_tree_object);

    let mut check_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    check_proto.display_name = "check".to_string();
    check_proto.params = 1;
    check_proto.bytecode = vec![Op::ReturnUndef as u8];
    let check_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(check_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: Vec::new(),
        captured_bindings: Vec::new(),
        is_arrow: false,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    let mut check_object = crate::value::Object::new_ordinary();
    check_object.internal_kind = crate::value::InternalKind::Closure(Box::new(check_closure));
    let check_id = rt.alloc_object(check_object);

    let mut wrapper_proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    wrapper_proto.display_name = "binary-trees-callee-pair-wrapper".to_string();
    wrapper_proto.params = 1;
    wrapper_proto.upvalues = vec![
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "makeTree".to_string(),
            is_fn_self_name: false,
        },
        rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(1),
            name: "check".to_string(),
            is_fn_self_name: false,
        },
    ];
    wrapper_proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::LoadArg as u8,
        0,
        0,
        Op::Call as u8,
        1,
        Op::StoreLocal as u8,
        0,
        0,
        Op::LoadUpvalue as u8,
        1,
        0,
        Op::LoadLocal as u8,
        0,
        0,
        Op::Call as u8,
        1,
        Op::Return as u8,
    ];
    let wrapper_closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(wrapper_proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Object(make_tree_id))),
            std::rc::Rc::new(crate::value::CapturedCell::new(Value::Object(check_id))),
        ],
        captured_bindings: Vec::new(),
        is_arrow: false,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let rewrite = direct_callee_captured_upvalue_rewrite(&rt, &wrapper_closure)
        .expect("binary-trees callee pair should publish as stable callee facts");
    assert_eq!(rewrite.callee_specs.len(), 2);
    assert_eq!(rewrite.callee_guards.len(), 2);
    assert_eq!(
        rewrite
            .callee_specs
            .iter()
            .map(|spec| spec.callee_payload)
            .collect::<Vec<_>>(),
        vec![i64::from(make_tree_id.0), i64::from(check_id.0)]
    );
    assert!(rewrite
        .proto
        .locals
        .iter()
        .any(|local| local.name.contains("makeTree.callee")));
    assert!(rewrite
        .proto
        .locals
        .iter()
        .any(|local| local.name.contains("check.callee")));
}

#[test]
fn direct_callee_captured_upvalue_rewrite_publishes_stable_ordinary_object() {
    let mut rt = Runtime::new();
    let object_id = rt.alloc_object(crate::value::Object::new_ordinary());

    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "direct-callee-stable-object-upvalue".to_string();
    proto.params = 1;
    proto.upvalues = vec![rusty_js_bytecode::compiler::UpvalueDescriptor {
        source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
        name: "emitter".to_string(),
        is_fn_self_name: false,
    }];
    proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::Pop as u8,
        Op::ReturnUndef as u8,
    ];
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![std::rc::Rc::new(crate::value::CapturedCell::new(
            Value::Object(object_id),
        ))],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let rewrite = direct_callee_captured_upvalue_rewrite(&rt, &closure)
        .expect("captured ordinary object should publish as a stable object fact");
    assert_eq!(rewrite.stable_object_specs.len(), 1);
    assert_eq!(rewrite.stable_object_guards.len(), 1);
    assert_eq!(rewrite.host_object_specs.len(), 0);
    assert_eq!(rewrite.callee_specs.len(), 0);
    assert_eq!(
        rewrite.stable_object_guards[0].object_id, object_id,
        "ordinary object publication must keep an identity guard"
    );
    assert_eq!(
        rewrite.proto.params, 1,
        "ordinary object publication must preserve the listener argument"
    );
    assert!(
        rewrite
            .proto
            .bytecode
            .windows(6)
            .any(|w| w == [Op::LoadUpvalue as u8, 0, 0, Op::InitLocal as u8, 0, 0]),
        "captured ordinary object should be materialized into a local preload"
    );
}

#[test]
fn direct_callee_captured_upvalue_rewrite_remaps_keep_jump_targets() {
    let mut rt = Runtime::new();
    let object_id = rt.alloc_object(crate::value::Object::new_ordinary());

    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "direct-callee-stable-object-keep-jump".to_string();
    proto.params = 0;
    proto.upvalues = vec![rusty_js_bytecode::compiler::UpvalueDescriptor {
        source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
        name: "state".to_string(),
        is_fn_self_name: false,
    }];
    proto.bytecode = vec![
        Op::PushFalse as u8,
        Op::JumpIfFalseKeep as u8,
        4,
        0,
        0,
        0,
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::Pop as u8,
        Op::ReturnUndef as u8,
    ];
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![std::rc::Rc::new(crate::value::CapturedCell::new(
            Value::Object(object_id),
        ))],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let rewrite = direct_callee_captured_upvalue_rewrite(&rt, &closure)
        .expect("stable object preload rewrite should preserve keep-jump targets");
    let new_disp = decode_i32(&rewrite.proto.bytecode, 2);
    assert_eq!(
        1_i32 + 5 + new_disp,
        16,
        "JumpIfFalseKeep should target the rewritten ReturnUndef pc after inserted preload bytes"
    );
    assert_eq!(
        rewrite.proto.bytecode[16],
        Op::ReturnUndef as u8,
        "remapped keep-jump must land on an opcode boundary"
    );
}

#[test]
fn direct_callee_captured_upvalue_rewrite_shifts_param1_writeback_state_to_arg1() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "direct-callee-param1-writeback".to_string();
    proto.params = 1;
    proto
        .locals
        .push(rusty_js_bytecode::compiler::LocalDescriptor {
            name: "n".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        });
    proto.upvalues = vec![rusty_js_bytecode::compiler::UpvalueDescriptor {
        source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
        name: "sink".to_string(),
        is_fn_self_name: false,
    }];
    proto.bytecode = vec![
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::LoadLocal as u8,
        0,
        0,
        Op::Add as u8,
        Op::Dup as u8,
        Op::StoreUpvalueRaw as u8,
        0,
        0,
        Op::Pop as u8,
        Op::ReturnUndef as u8,
    ];
    let captured_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(7.0)));
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![captured_cell],
        captured_bindings: Vec::new(),
        is_arrow: true,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let rewrite = direct_callee_captured_upvalue_rewrite(&Runtime::new(), &closure)
        .expect("one-parameter listener should shift numeric state to arg1");
    assert_eq!(rewrite.numeric_writebacks.len(), 1);
    assert_eq!(
        rewrite.proto.params, 2,
        "event argument plus synthetic numeric state argument"
    );
    assert!(
        rewrite
            .proto
            .bytecode
            .windows(6)
            .any(|w| w == [Op::LoadArg as u8, 1, 0, Op::InitLocal as u8, 1, 0]),
        "captured numeric state should be loaded from synthetic arg1"
    );
}

#[test]
fn direct_callee_captured_numeric_return_rewrite_constants_read_only_upvalue() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "captured-add".to_string();
    proto.params = 1;
    proto
        .locals
        .push(rusty_js_bytecode::compiler::LocalDescriptor {
            name: "x".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        });
    proto
        .upvalues
        .push(rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "k".to_string(),
            is_fn_self_name: false,
        });
    proto.bytecode = vec![
        Op::LoadLocal as u8,
        0,
        0,
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::Add as u8,
        Op::Return as u8,
    ];
    let captured_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(7.0)));
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![captured_cell.clone()],
        captured_bindings: vec![CapturedBinding::cell(captured_cell)],
        is_arrow: false,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };

    let rewrite = direct_callee_captured_numeric_return_rewrite(&closure)
        .expect("read-only numeric upvalue should rewrite to a constant");
    assert_eq!(rewrite.numeric_guards.len(), 1);
    assert_eq!(rewrite.numeric_guards[0].upvalue_slot, 0);
    assert_eq!(rewrite.numeric_guards[0].value_bits, 7.0f64.to_bits());
    assert!(
        rewrite
            .proto
            .bytecode
            .iter()
            .any(|byte| *byte == Op::PushConst as u8),
        "captured numeric read should become PushConst"
    );
    assert!(
        !rewrite
            .proto
            .bytecode
            .iter()
            .any(|byte| *byte == Op::LoadUpvalue as u8),
        "rewritten numeric-return body must not keep LoadUpvalue"
    );

    let mut mutating_proto = (**closure.proto).clone();
    mutating_proto.bytecode = vec![
        Op::LoadLocal as u8,
        0,
        0,
        Op::StoreUpvalue as u8,
        0,
        0,
        Op::ReturnUndef as u8,
    ];
    let mutating = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(mutating_proto).into(),
        ..closure
    };
    assert!(
        direct_callee_captured_numeric_return_rewrite(&mutating).is_none(),
        "captured numeric specialization must reject upvalue mutation"
    );
}

#[test]
fn direct_call_private_captured_numeric_return_leaf_requires_private_cell() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "captured-add".to_string();
    proto.params = 1;
    proto
        .locals
        .push(rusty_js_bytecode::compiler::LocalDescriptor {
            name: "x".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        });
    proto
        .upvalues
        .push(rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "k".to_string(),
            is_fn_self_name: false,
        });
    proto.bytecode = vec![
        Op::LoadArg as u8,
        0,
        0,
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::Add as u8,
        Op::Return as u8,
    ];
    let captured_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(7.0)));
    let private = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![captured_cell.clone()],
        captured_bindings: vec![CapturedBinding::cell(captured_cell.clone())],
        is_arrow: false,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    drop(captured_cell);
    assert_eq!(
        direct_call_private_captured_numeric_return_leaf_for_closure(&private),
        Some(rusty_js_jit::DirectCallLeaf::Arg0AddConst(7.0))
    );

    let shared_handle = private.upvalues[0].clone();
    let sibling_handle = private.upvalues[0].clone();
    assert!(
        direct_call_private_captured_numeric_return_leaf_for_closure(&private).is_none(),
        "additional cell handles beyond the runtime closure bookkeeping mean a sibling closure or live frame could mutate the capture"
    );
    let guarded_fact = captured_numeric_direct_leaf_fact_for_closure(&private).expect(
        "shared captured numeric cells should publish a guarded fact for a later boundary guard",
    );
    assert_eq!(
        guarded_fact.leaf,
        rusty_js_jit::DirectCallLeaf::Arg0AddConst(7.0)
    );
    assert_eq!(guarded_fact.guards.len(), 1);
    assert_eq!(guarded_fact.guards[0].upvalue_slot, 0);
    assert_eq!(guarded_fact.guards[0].value_bits, 7.0f64.to_bits());
    assert_ne!(guarded_fact.guards[0].cell_ptr, 0);
    drop(shared_handle);
    drop(sibling_handle);
}

#[test]
fn captured_numeric_token_return_publishes_guarded_const_leaf() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "token".to_string();
    proto
        .upvalues
        .push(rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "token".to_string(),
            is_fn_self_name: false,
        });
    proto.bytecode = vec![Op::LoadUpvalue as u8, 0, 0, Op::Return as u8];
    let captured_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(9.0)));
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![captured_cell.clone()],
        captured_bindings: vec![CapturedBinding::cell(captured_cell.clone())],
        is_arrow: false,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    drop(captured_cell);
    assert_eq!(
        direct_call_private_captured_numeric_return_leaf_for_closure(&closure),
        Some(rusty_js_jit::DirectCallLeaf::ConstNumber(9.0))
    );

    let shared_handle = closure.upvalues[0].clone();
    let guarded_fact = captured_numeric_direct_leaf_fact_for_closure(&closure)
        .expect("shared parser token cells should publish a guarded const-number leaf fact");
    assert_eq!(
        guarded_fact.leaf,
        rusty_js_jit::DirectCallLeaf::ConstNumber(9.0)
    );
    assert_eq!(guarded_fact.guards.len(), 1);
    assert_eq!(guarded_fact.guards[0].upvalue_slot, 0);
    assert_eq!(guarded_fact.guards[0].value_bits, 9.0f64.to_bits());
    drop(shared_handle);
}

#[test]
fn stable_preload_direct_call_leaf_admits_arity1_generic_leaf() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "arg-add".to_string();
    proto.params = 1;
    proto
        .locals
        .push(rusty_js_bytecode::compiler::LocalDescriptor {
            name: "x".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        });
    proto.bytecode = vec![
        Op::LoadArg as u8,
        0,
        0,
        Op::PushI32 as u8,
        7,
        0,
        0,
        0,
        Op::Add as u8,
        Op::Return as u8,
    ];

    assert_eq!(
        stable_preload_direct_call_leaf_for_proto(&proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0AddConst(7.0)),
        "stable-callee preload direct leaves must include arity-1 generic leaves"
    );
}

#[test]
fn stable_preload_direct_call_leaf_admits_arity0_const_number() {
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "token".to_string();
    proto.bytecode = vec![
        Op::PushI32 as u8,
        9,
        0,
        0,
        0,
        Op::Return as u8,
        Op::ReturnUndef as u8,
    ];

    assert_eq!(
        stable_preload_direct_call_leaf_for_proto(&proto),
        Some(rusty_js_jit::DirectCallLeaf::ConstNumber(9.0)),
        "stable-callee preload direct leaves must include zero-arg numeric token returns"
    );
}

fn compiled_function_proto_by_name<'a>(
    module: &'a rusty_js_bytecode::compiler::CompiledModule,
    name: &str,
) -> &'a rusty_js_bytecode::compiler::FunctionProto {
    module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            rusty_js_bytecode::constants::Constant::Function(proto)
                if proto.display_name == name =>
            {
                Some(proto.as_ref())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing function proto {name}"))
}

#[test]
fn stable_self_recursion_leaf_classifier_matches_sync_chain_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function syncChain(k) {
            if (k <= 0) return 1;
            return 1 + syncChain(k - 1);
        }
        "#,
    )
    .expect("compile syncChain");
    let proto = compiled_function_proto_by_name(&module, "syncChain");
    assert_eq!(
        direct_call_stable_self_recursion_leaf_for_proto(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0RecursiveDecAdd {
            base: 1,
            add: 1,
            step: 1
        })
    );
}

#[test]
fn stable_self_recursion_leaf_classifier_rejects_nonmatching_base() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function syncChain(k) {
            if (k <= 0) return 2;
            return 1 + syncChain(k - 1);
        }
        "#,
    )
    .expect("compile syncChain");
    let proto = compiled_function_proto_by_name(&module, "syncChain");
    assert_eq!(
        direct_call_stable_self_recursion_leaf_for_proto(proto),
        None
    );
}

#[test]
fn closure_owned_one_arg_predicate_result_entry_admission_is_allowed() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function isLineBreak(code) {
            return code === 10 || code === 13 || code === 8232 || code === 8233;
        }
        "#,
    )
    .expect("compile isLineBreak");
    let proto = compiled_function_proto_by_name(&module, "isLineBreak");
    assert!(rusty_js_jit::predicate_result_abi_candidate(proto));
    let compiled =
        rusty_js_jit::compile_function_predicate_result_abi_with_stable_preloads_object_and_string(
            proto,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        )
        .expect("compile predicate ABI");

    assert!(
        entry_compiled_value_invoke_admission_allows(
            proto,
            &compiled,
            &[],
            proto.params,
            Some(rusty_js_gc::ObjectId(1)),
            EntryDeoptResumePolicy::Standard,
        ),
        "closure-owned one-arg parser predicates must not be refused by the broad Uglify crash gate"
    );
}

#[test]
fn closure_owned_one_arg_non_predicate_entry_admission_stays_refused() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function addOne(value) {
            return value + 1;
        }
        "#,
    )
    .expect("compile addOne");
    let proto = compiled_function_proto_by_name(&module, "addOne");
    assert!(!rusty_js_jit::predicate_result_abi_candidate(proto));
    let compiled = rusty_js_jit::compile_function(proto).expect("compile ordinary entry");

    assert!(
        !entry_compiled_value_invoke_admission_allows(
            proto,
            &compiled,
            &[],
            proto.params,
            Some(rusty_js_gc::ObjectId(1)),
            EntryDeoptResumePolicy::Standard,
        ),
        "non-predicate closure-owned one-arg entries remain behind the crash-protection gate"
    );
}

fn push_u16_operand(bc: &mut Vec<u8>, slot: u16) {
    bc.push((slot & 0xff) as u8);
    bc.push((slot >> 8) as u8);
}

fn self_recursion_callsite_bytecode(callee_slot: u16, arg_slot: u16) -> Vec<u8> {
    let mut bc = Vec::new();
    bc.push(Op::LoadLocal as u8);
    push_u16_operand(&mut bc, callee_slot);
    bc.push(Op::LoadLocal as u8);
    push_u16_operand(&mut bc, arg_slot);
    bc.push(Op::Call as u8);
    bc.push(1);
    bc.push(Op::Return as u8);
    bc
}

#[test]
fn stable_self_recursion_callsite_guard_admits_integral_current_local() {
    let locals = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Number(8.0),
    ];
    let bc = self_recursion_callsite_bytecode(2, 3);
    assert!(stable_self_recursion_callsite_integer_arg_guard_values(
        &bc, 2, &locals, None
    ));
}

#[test]
fn stable_self_recursion_callsite_guard_admits_literal_i32() {
    let locals = vec![Value::Undefined, Value::Undefined, Value::Undefined];
    let mut bc = Vec::new();
    bc.push(Op::LoadLocal as u8);
    push_u16_operand(&mut bc, 2);
    bc.push(Op::PushI32 as u8);
    bc.extend_from_slice(&8i32.to_le_bytes());
    bc.push(Op::Call as u8);
    bc.push(1);
    bc.push(Op::Return as u8);
    assert!(stable_self_recursion_callsite_integer_arg_guard_values(
        &bc, 2, &locals, None
    ));
}

#[test]
fn stable_self_recursion_callsite_guard_admits_integral_local_minus_i32() {
    let locals = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Number(8.0),
    ];
    let mut bc = Vec::new();
    bc.push(Op::LoadLocal as u8);
    push_u16_operand(&mut bc, 2);
    bc.push(Op::LoadLocal as u8);
    push_u16_operand(&mut bc, 3);
    bc.push(Op::PushI32 as u8);
    bc.extend_from_slice(&1i32.to_le_bytes());
    bc.push(Op::Sub as u8);
    bc.push(Op::Call as u8);
    bc.push(1);
    bc.push(Op::Return as u8);
    assert!(stable_self_recursion_callsite_integer_arg_guard_values(
        &bc, 2, &locals, None
    ));
}

#[test]
fn stable_self_recursion_callsite_guard_admits_integral_upvalue_minus_i32() {
    let locals = vec![Value::Undefined, Value::Undefined, Value::Undefined];
    let upvalues = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Number(8.0),
    ];
    let mut bc = Vec::new();
    bc.push(Op::LoadLocal as u8);
    push_u16_operand(&mut bc, 2);
    bc.push(Op::LoadUpvalue as u8);
    push_u16_operand(&mut bc, 3);
    bc.push(Op::PushI32 as u8);
    bc.extend_from_slice(&1i32.to_le_bytes());
    bc.push(Op::Sub as u8);
    bc.push(Op::Call as u8);
    bc.push(1);
    bc.push(Op::Return as u8);
    assert!(stable_self_recursion_callsite_integer_arg_guard_values(
        &bc,
        2,
        &locals,
        Some(&upvalues),
    ));
}

#[test]
fn stable_self_recursion_callsite_guard_rejects_fractional_local() {
    let locals = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Number(1.5),
    ];
    let bc = self_recursion_callsite_bytecode(2, 3);
    assert!(!stable_self_recursion_callsite_integer_arg_guard_values(
        &bc, 2, &locals, None
    ));
}

#[test]
fn stable_self_recursion_callsite_guard_rejects_dirty_local() {
    let locals = vec![
        Value::Undefined,
        Value::Undefined,
        Value::Undefined,
        Value::Number(8.0),
    ];
    let mut bc = Vec::new();
    bc.push(Op::PushI32 as u8);
    bc.extend_from_slice(&9i32.to_le_bytes());
    bc.push(Op::StoreLocal as u8);
    push_u16_operand(&mut bc, 3);
    bc.extend_from_slice(&self_recursion_callsite_bytecode(2, 3));
    assert!(!stable_self_recursion_callsite_integer_arg_guard_values(
        &bc, 2, &locals, None
    ));
}

#[test]
fn direct_call_indexed_singleton_leaf_for_array_publishes_receiver_slot_fact() {
    let mut rt = Runtime::new();
    let mut proto = empty_proto_with_constants(rusty_js_bytecode::ConstantsPool::new());
    proto.display_name = "captured-add".to_string();
    proto.params = 1;
    proto
        .locals
        .push(rusty_js_bytecode::compiler::LocalDescriptor {
            name: "x".to_string(),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: true,
        });
    proto
        .upvalues
        .push(rusty_js_bytecode::compiler::UpvalueDescriptor {
            source: rusty_js_bytecode::compiler::UpvalueSource::Local(0),
            name: "k".to_string(),
            is_fn_self_name: false,
        });
    proto.bytecode = vec![
        Op::LoadArg as u8,
        0,
        0,
        Op::LoadUpvalue as u8,
        0,
        0,
        Op::Add as u8,
        Op::Return as u8,
    ];
    let captured_cell = std::rc::Rc::new(crate::value::CapturedCell::new(Value::Number(7.0)));
    let closure = crate::value::ClosureInternals {
        proto: std::rc::Rc::new(proto).into(),
        creation_realm: 0,
        creation_global: None,
        import_meta: None,
        upvalues: vec![captured_cell.clone()],
        captured_bindings: vec![CapturedBinding::cell(captured_cell.clone())],
        is_arrow: false,
        bound_this: None,
        bound_this_cell: None,
        bound_derived_initial_this: None,
        bound_executing_function: None,
        bound_new_target: None,
        bound_new_target_allowed: false,
        bound_arguments_forbidden: false,
        captured_with_env_stack: Vec::new(),
        call_count: std::cell::Cell::new(0),
        jit_disabled: std::cell::Cell::new(false),
        tb_metadata_ptr: std::cell::Cell::new(None),
        arity2_numeric_leaf_memo: std::cell::Cell::new(None),
    };
    drop(captured_cell);
    let mut closure_object = crate::value::Object::new_ordinary();
    closure_object.internal_kind = InternalKind::Closure(Box::new(closure));
    let closure_id = rt.alloc_object(closure_object);

    let mut array = crate::value::Object::new_array();
    array.array_dense = true;
    array.dense_elements.push(Value::Object(closure_id));
    let array_id = rt.alloc_object(array);

    let bytecode = Vec::new();
    let constants = rusty_js_bytecode::ConstantsPool::new();
    let source_map = Vec::new();
    let call_method_sites = Vec::new();
    let line_starts = Vec::new();
    let source_url = String::new();
    let construct_tags = Vec::new();
    let locals_names = Vec::new();
    let upvalue_names = Vec::new();
    let frame = Frame {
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
        locals: vec![Value::Undefined, Value::Undefined, Value::Object(array_id)],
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
    let specs = direct_call_leaf_specs_for_frame(&rt, &frame);
    assert!(
        specs.iter().any(|spec| {
            spec.callee_slot == 2 && spec.leaf == rusty_js_jit::DirectCallLeaf::Arg0AddConst(7.0)
        }),
        "singleton dense closure array should publish receiver-slot indexed leaf fact: {specs:?}"
    );
}

#[test]
fn osr_numeric_upvalue_writeback_guard_accepts_changed_finite_number() {
    let read_stable = OsrStableNumericUpvaluePreload {
        upvalue_slot: 0,
        local_slot: 0,
        value_bits: 7.0f64.to_bits(),
        writes_back: false,
    };
    assert!(stable_numeric_upvalue_preload_accepts_current_value(
        &read_stable,
        7.0
    ));
    assert!(
        !stable_numeric_upvalue_preload_accepts_current_value(&read_stable, 8.0),
        "read-only numeric captures remain value-stable guards"
    );

    let writeback = OsrStableNumericUpvaluePreload {
        upvalue_slot: 0,
        local_slot: 0,
        value_bits: 7.0f64.to_bits(),
        writes_back: true,
    };
    assert!(
        stable_numeric_upvalue_preload_accepts_current_value(&writeback, 8.0),
        "numeric writeback captures intentionally change between OSR invocations"
    );
    assert!(
        !stable_numeric_upvalue_preload_accepts_current_value(&writeback, f64::NAN),
        "writeback captures must still remain finite numbers"
    );
}

#[test]
fn lejit_call1_numeric_captured_upvalue_writeback_returns_generated_value() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();
        rt.jit_threshold = 10;
        rt.install_intrinsics();
        rt.evaluate_script(
            r#"
            function make(){ let x=0; return function(n){ x += n; return x; }}
            let f=make();
            let s=0;
            for (let i=0;i<3000;i++) s=f(1);
            globalThis.result = s;
            "#,
            "file://lejit-call1-numeric-captured-upvalue-writeback",
        )
        .expect("closure/upvalue generated writeback fixture should run");
        assert!(
            matches!(rt.global_get("result"), Value::Number(n) if (n - 3000.0).abs() < f64::EPSILON),
            "captured numeric upvalue writeback must preserve the returned accumulator"
        );
    });
}

#[test]
fn lejit_entry_with_arguments_object_keeps_interpreter_semantics() {
    run_test_on_large_stack(|| {
        let mut rt = Runtime::new();
        rt.jit_threshold = 10;
        rt.install_intrinsics();
        rt.evaluate_script(
            r#"
            function argumentCount(a, b, c) { return arguments.length; }
            let result = 0;
            for (let i = 0; i < 128; i++) result = argumentCount(1, 2, 3);
            globalThis.result = result;
            "#,
            "file://lejit-arguments-object-entry-refusal",
        )
        .expect("arguments-object fixture should run");
        let result = rt.global_get("result");
        assert!(
            matches!(result, Value::Number(n) if (n - 3.0).abs() < f64::EPSILON),
            "an entry ABI without an arguments payload must defer to the interpreter; got {result:?}"
        );
    });
}

#[test]
fn frame_array_osr_overlay_applies_stable_object_upvalue_payloads() {
    let object_payload = f64::from_bits(3133);
    let numeric_payload = 7.0;
    let mut arr = vec![11.0, 22.0, 33.0, 44.0, 0.0, 0.0];

    osr_overlay_stable_payloads(&mut arr, &[(4, object_payload), (99, 123.0)]);
    osr_overlay_stable_payloads(&mut arr, &[(5, numeric_payload)]);

    assert_eq!(arr[0], 11.0);
    assert_eq!(arr[4].to_bits(), 3133);
    assert_eq!(arr[5], numeric_payload);
}

#[test]
fn mwor_ext5_raw_value_pointer_hits_shape_and_descriptor_cells() {
    let _guard = MWOR_TEST_LOCK.lock().unwrap();
    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let y_idx = constants.intern(Constant::String("y".to_string()));
    let proto = empty_proto_with_constants(constants);
    let shape_candidate = MultiWriteOsrCandidate {
        receiver_slots: vec![0],
        prop_indices: vec![x_idx],
        getprop_site_indices: vec![1],
        setprop_site_indices: vec![4],
    };
    let dict_candidate = MultiWriteOsrCandidate {
        receiver_slots: vec![0],
        prop_indices: vec![y_idx],
        getprop_site_indices: vec![1],
        setprop_site_indices: vec![4],
    };

    let mut rt = Runtime::new();
    let shaped = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(shaped, "x".to_string(), Value::Number(1.0));
    assert!(mwor_publish_value_ptr_guard(
        &rt,
        &[Value::Object(shaped)],
        &proto,
        &shape_candidate
    ));
    let x_ptr = rusty_js_jit::deopt::mwor_value_ptr_for_test(x_idx);
    assert_ne!(x_ptr, 0);
    unsafe {
        *((x_ptr + crate::value::VALUE_NUMBER_PAYLOAD_OFFSET) as *mut f64) = 41.0;
    }
    assert_eq!(rt.object_get(shaped, "x"), Value::Number(41.0));

    let dict = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(dict).insert_str(
        "y",
        crate::value::PropertyDescriptor {
            value: Value::Number(2.0),
            writable: true,
            enumerable: true,
            configurable: true,
            getter: None,
            setter: None,
        },
    );
    assert!(mwor_publish_value_ptr_guard(
        &rt,
        &[Value::Object(dict)],
        &proto,
        &dict_candidate
    ));
    let y_ptr = rusty_js_jit::deopt::mwor_value_ptr_for_test(y_idx);
    assert_ne!(y_ptr, 0);
    unsafe {
        *((y_ptr + crate::value::VALUE_NUMBER_PAYLOAD_OFFSET) as *mut f64) = 82.0;
    }
    assert_eq!(rt.object_get(dict, "y"), Value::Number(82.0));
}

#[test]
fn jit_setprop_value_status_overwrites_existing_plain_null() {
    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let field_idx = constants.intern(Constant::String("field".to_string()));
    let fresh_idx = constants.intern(Constant::String("fresh".to_string()));
    let proto = empty_proto_with_constants(constants);
    let mut rt = Runtime::new();
    let id = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(id, "field".to_string(), Value::Number(7.0));

    let rt_ptr = &mut rt as *mut Runtime as usize;
    rusty_js_jit::set_current_runtime(rt_ptr);
    rusty_js_jit::set_current_proto(&proto as *const _ as usize);

    let status = runtime_setprop_value_status_on_object(
        id.0 as i64,
        field_idx as i64,
        crate::interp::lejit_value_domain::CALL_DIRECT4_LANE_NULL,
        0.0,
    );
    let fresh_status = runtime_setprop_value_status_on_object(
        id.0 as i64,
        fresh_idx as i64,
        crate::interp::lejit_value_domain::CALL_DIRECT4_LANE_NULL,
        0.0,
    );

    rusty_js_jit::clear_current_proto();
    rusty_js_jit::clear_current_runtime();

    assert_eq!(status, rusty_js_jit::deopt::JIT_SETPROP_STATUS_OK);
    assert_eq!(fresh_status, rusty_js_jit::deopt::JIT_SETPROP_STATUS_MISS);
    assert!(matches!(rt.object_get(id, "field"), Value::Null));
    assert!(matches!(rt.object_get(id, "fresh"), Value::Undefined));
}

#[test]
fn mwor_ext5_guard_clears_stale_ptrs_and_rejects_multi_receiver() {
    let _guard = MWOR_TEST_LOCK.lock().unwrap();
    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let x_idx = constants.intern(Constant::String("x".to_string()));
    let proto = empty_proto_with_constants(constants);
    let candidate = MultiWriteOsrCandidate {
        receiver_slots: vec![0],
        prop_indices: vec![x_idx],
        getprop_site_indices: vec![1],
        setprop_site_indices: vec![4],
    };
    let multi_receiver = MultiWriteOsrCandidate {
        receiver_slots: vec![0, 1],
        prop_indices: vec![x_idx],
        getprop_site_indices: vec![1],
        setprop_site_indices: vec![4],
    };

    let mut rt = Runtime::new();
    let id = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(id, "x".to_string(), Value::Number(1.0));
    assert!(mwor_publish_value_ptr_guard(
        &rt,
        &[Value::Object(id)],
        &proto,
        &candidate
    ));
    assert_ne!(rusty_js_jit::deopt::mwor_value_ptr_for_test(x_idx), 0);

    rt.obj_mut(id).shape_values[0] =
        Value::String(std::rc::Rc::new(crate::value::JsString::from("wide")));
    assert!(!mwor_publish_value_ptr_guard(
        &rt,
        &[Value::Object(id)],
        &proto,
        &candidate
    ));
    assert_eq!(rusty_js_jit::deopt::mwor_value_ptr_for_test(x_idx), 0);

    rt.object_set(id, "x".to_string(), Value::Number(3.0));
    let id2 = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(id2, "x".to_string(), Value::Number(4.0));
    assert!(
        !mwor_publish_value_ptr_guard(
            &rt,
            &[Value::Object(id), Value::Object(id2)],
            &proto,
            &multi_receiver
        ),
        "property-index-keyed raw pointer table must reject multi-receiver candidates"
    );
    assert_eq!(rusty_js_jit::deopt::mwor_value_ptr_for_test(x_idx), 0);
}

#[test]
fn direct_entry_object_field_rmw_guard_publishes_raw_numeric_cells() {
    let _guard = MWOR_TEST_LOCK.lock().unwrap();
    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let left_idx = constants.intern(Constant::String("left".to_string()));
    let right_idx = constants.intern(Constant::String("right".to_string()));
    let proto = empty_proto_with_constants(constants);

    let mut rt = Runtime::new();
    let id = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(id, "left".to_string(), Value::Number(7.0));
    rt.object_set(id, "right".to_string(), Value::Number(11.0));

    assert!(direct_entry_object_field_rmw_publish_value_ptr_guard(
        &rt,
        &[Value::Object(id)],
        &proto,
        &[0],
        &[left_idx, right_idx],
    ));
    let left_ptr = rusty_js_jit::deopt::mwor_value_ptr_for_test(left_idx);
    let right_ptr = rusty_js_jit::deopt::mwor_value_ptr_for_test(right_idx);
    assert_ne!(left_ptr, 0);
    assert_ne!(right_ptr, 0);
    unsafe {
        *((left_ptr + crate::value::VALUE_NUMBER_PAYLOAD_OFFSET) as *mut f64) = 13.0;
        *((right_ptr + crate::value::VALUE_NUMBER_PAYLOAD_OFFSET) as *mut f64) = 17.0;
    }
    assert_eq!(rt.object_get(id, "left"), Value::Number(13.0));
    assert_eq!(rt.object_get(id, "right"), Value::Number(17.0));

    rt.obj_mut(id).shape_values[0] =
        Value::String(std::rc::Rc::new(crate::value::JsString::from("wide")));
    assert!(!direct_entry_object_field_rmw_publish_value_ptr_guard(
        &rt,
        &[Value::Object(id)],
        &proto,
        &[0],
        &[left_idx, right_idx],
    ));
    assert_eq!(rusty_js_jit::deopt::mwor_value_ptr_for_test(left_idx), 0);
    assert_eq!(rusty_js_jit::deopt::mwor_value_ptr_for_test(right_idx), 0);
}

#[test]
fn cwc_ext6_fresh_data_add_guard_accepts_plain_extensible_missing_key() {
    let mut rt = Runtime::new();
    let id = rt.alloc_object(crate::value::Object::new_ordinary());

    assert!(jit_plain_data_fresh_add_ok(&rt, id, "e"));
    runtime_setprop_fresh_data_add_for_test(&mut rt, id, "e", 42.0);
    assert_eq!(rt.object_get(id, "e"), Value::Number(42.0));
}

#[test]
fn cwc_ext6_fresh_data_add_guard_rejects_existing_and_non_extensible() {
    let mut rt = Runtime::new();
    let existing = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.object_set(existing, "e".to_string(), Value::Number(1.0));
    assert!(!jit_plain_data_fresh_add_ok(&rt, existing, "e"));

    let sealed = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(sealed).extensible = false;
    assert!(!jit_plain_data_fresh_add_ok(&rt, sealed, "e"));
    assert_eq!(rt.object_get(sealed, "e"), Value::Undefined);
}

#[test]
fn cwc_ext6_fresh_data_add_guard_rejects_inherited_setter_and_nonwritable_data() {
    let mut rt = Runtime::new();
    let setter_proto = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(setter_proto).insert_str(
        "e",
        crate::value::PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: true,
            configurable: true,
            getter: None,
            setter: Some(Value::Object(setter_proto)),
        },
    );
    let child = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(child).proto = Some(setter_proto);
    assert!(!jit_plain_data_fresh_add_ok(&rt, child, "e"));
    assert_eq!(rt.object_get(child, "e"), Value::Undefined);

    let frozen_proto = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(frozen_proto).insert_str(
        "e",
        crate::value::PropertyDescriptor {
            value: Value::Number(9.0),
            writable: false,
            enumerable: true,
            configurable: true,
            getter: None,
            setter: None,
        },
    );
    let blocked = rt.alloc_object(crate::value::Object::new_ordinary());
    rt.obj_mut(blocked).proto = Some(frozen_proto);
    assert!(!jit_plain_data_fresh_add_ok(&rt, blocked, "e"));
    assert_eq!(rt.object_get(blocked, "e"), Value::Number(9.0));
}

#[test]
fn entry_this_string_prop_const_strict_eq_missing_receiver_deopts_without_panic() {
    let _guard = MWOR_TEST_LOCK.lock().unwrap();
    let mut constants = rusty_js_bytecode::ConstantsPool::new();
    let prop_idx = constants.intern(Constant::String("kind".to_string()));
    let proto = empty_proto_with_constants(constants);
    let mut rt = Runtime::new();
    let missing_receiver = rusty_js_gc::ObjectId(u32::MAX);
    assert!(rt.heap.get(missing_receiver).is_none());

    rusty_js_jit::deopt::clear_osr_deopt_flag();
    rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
    rusty_js_jit::set_current_proto(&proto as *const _ as usize);

    let literal = b"parser";
    let result = runtime_entry_this_string_prop_const_strict_eq(
        missing_receiver.0 as i64,
        prop_idx as i64,
        literal.as_ptr() as i64,
        literal.len() as i64,
    );

    rusty_js_jit::clear_current_proto();
    rusty_js_jit::clear_current_runtime();

    assert_eq!(result, 0.0);
    assert!(rusty_js_jit::deopt::osr_deopt_flag_set());
}

#[test]
fn lejit_entry_with_string_literal_strict_equality_keeps_value_semantics() {
    run_js_runtime_on_large_stack(
        r#"
        function isSetter(key) { return key === "setter" || key === "setterComputed"; }
        const names = ["nullProto", "setter", "setterComputed", "shorthand"];
        for (let i = 0; i < 20_000; i++) {
          const key = names[i % names.length];
          const expected = key === "setter" || key === "setterComputed";
          if (isSetter(key) !== expected) throw new Error("string equality diverged");
        }
        "#,
    );
}

#[test]
fn direct_eval_var_reuse_preserves_unrelated_parameter_cell() {
    run_js_runtime_on_large_stack(
        r#"
        function probe(opt) {
          var a, c;
          eval("var a = 1;");
          if (typeof opt !== "object") throw new Error("direct eval corrupted opt");
          if (a !== 1) throw new Error("direct eval did not update a");
        }
        probe({});
        var opt = {};
        "#,
    );
}

#[test]
fn parameter_string_literal_equality_is_admitted_at_entry_policy() {
    let module = rusty_js_bytecode::compile_module(
        "function isSetter(key) { return key === 'setter' || key === 'setterComputed'; }",
    )
    .expect("predicate source compiles");
    let init = module
        .module_hoisted_functions
        .first()
        .expect("function is module hoisted");
    let proto = match module.constants.get(init.function_const) {
        Some(Constant::Function(proto)) => proto.clone(),
        Some(Constant::LazyFunction(lazy)) => lazy.proto_rc(),
        other => panic!("expected function proto, got {other:?}"),
    };
    assert!(!super::lejit_policy::lejit_entry_negative_speed_policy_refuses_proto(proto.as_ref()));
}

#[test]
fn parameter_string_literal_inequality_is_refused_at_entry_policy() {
    let module =
        rusty_js_bytecode::compile_module("function isNotSetter(key) { return key !== 'setter'; }")
            .expect("predicate source compiles");
    let init = module
        .module_hoisted_functions
        .first()
        .expect("function is module hoisted");
    let proto = match module.constants.get(init.function_const) {
        Some(Constant::Function(proto)) => proto.clone(),
        Some(Constant::LazyFunction(lazy)) => lazy.proto_rc(),
        other => panic!("expected function proto, got {other:?}"),
    };
    assert!(super::lejit_policy::lejit_entry_negative_speed_policy_refuses_proto(proto.as_ref()));
}

#[test]
fn entry_value_domain_facts_are_alpha_rename_invariant() {
    fn facts_for(source: &str) -> super::lejit_policy::EntryValueDomainFacts {
        let module = rusty_js_bytecode::compile_module(source).expect("predicate source compiles");
        let init = module
            .module_hoisted_functions
            .first()
            .expect("function is module hoisted");
        let proto = match module.constants.get(init.function_const) {
            Some(Constant::Function(proto)) => proto.clone(),
            Some(Constant::LazyFunction(lazy)) => lazy.proto_rc(),
            other => panic!("expected function proto, got {other:?}"),
        };
        super::lejit_policy::entry_value_domain_facts(proto.as_ref())
    }

    let alpha = facts_for("function alpha(value) { return value === 'token'; }");
    let beta = facts_for("function beta(value) { return value === 'token'; }");
    assert_eq!(alpha, beta);
    assert!(alpha.has_string_literal_equality);
    assert!(alpha.lowerable_parameter_string_literal_equality);
    assert!(!alpha.has_dynamic_call);
    assert!(!alpha.has_upvalue_access);

    let dynamic = facts_for("function gamma(value) { return helper(value); }");
    assert!(dynamic.has_dynamic_call);
    assert!(!dynamic.has_string_literal_equality);
}
