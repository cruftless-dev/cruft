use crate::{Runtime, Value};
use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{decode_i32, instruction_len_at, op_from_byte, Op};
use rusty_js_jit::deopt::*;
use rusty_js_jit::translator::{with_osr_livein_numeric_const_hint, OsrLiveInNumericConst};
use rusty_js_jit::{
    compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_policy,
    OsrScalarStorebackContract,
};

#[doc(hidden)]
pub fn lejit_counted_call_generated_probe() {
    super::publish_native_stack_bounds(64 * 1024 * 1024);
    let module = rusty_js_bytecode::compile_module(
        "function batch(action, object, limit) { for (var index = 0; index < limit; index++) { action(object, 2); } }"
    ).unwrap();
    let original = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "batch" => Some(proto.as_ref()),
            _ => None,
        })
        .unwrap();
    let slot = |name| {
        original
            .locals
            .iter()
            .position(|local| local.name == name)
            .unwrap_or_else(|| panic!("missing {name}: {:?}", original.locals))
    };
    let (callee_slot, object_slot, bound_slot, induction_slot) =
        (slot("action"), slot("object"), slot("limit"), slot("index"));
    let mut pc = 0;
    let (start, end) = loop {
        let next = pc + instruction_len_at(&original.bytecode, pc).unwrap();
        let backedge = match op_from_byte(original.bytecode[pc]) {
            Some(Op::Jump) => Some(decode_i32(&original.bytecode, pc + 1)),

            Some(Op::IncLocalNoResultJump)
                if original.bytecode.get(pc + 3) == Some(&(Op::Jump as u8)) =>
            {
                Some(decode_i32(&original.bytecode, pc + 4))
            }
            _ => None,
        };
        if let Some(displacement) = backedge {
            let target = next.checked_add_signed(displacement as isize).unwrap();
            if target < pc {
                break (target, next);
            }
        }
        pc = next;
        assert!(pc < original.bytecode.len(), "counted loop backedge");
    };
    let mut proto = original.clone();
    proto.bytecode = original.bytecode[start..end].to_vec();
    proto.bytecode.push(Op::ReturnUndef as u8);
    let contract = OsrScalarStorebackContract {
        payload_slots: vec![callee_slot, object_slot, bound_slot, induction_slot],
        object_payload_slots: vec![callee_slot, object_slot],
        i64_payload_slots: vec![],
        string_payload_slots: vec![],
        storeback_slots: Some(vec![induction_slot]),
        storeback_suffix_literals: vec![],
    };
    for (initial, bound, throw_at) in [
        (0, 0, 0),
        (3, 2, 0),
        (0, 5, 0),
        (2, 7, 0),
        (2, 7, 1),
        (2, 7, 3),
        (2, 7, 5),
    ] {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.run_script(&format!(
            "globalThis.receiver = {{value: 0, calls: 0}}; globalThis.result = [receiver]; Object.defineProperty(receiver, 'total', {{get() {{ return this.value; }}, set(n) {{ this.value = n; this.calls++; if (this.calls === {throw_at}) throw this.calls; }}}}); globalThis.callee = function(a, n) {{ a[0].total += Math.sqrt(n * n) * 3; }};"
        ), "generated-callee.js").unwrap();
        let callee = rt.global_get("callee");
        let object = rt.global_get("result");
        let _roots = rt.push_temporary_value_roots(&[callee.clone(), object.clone()]);
        let Value::Object(callee_id) = callee else {
            panic!("callee")
        };
        let Value::Object(object_id) = object else {
            panic!("object")
        };
        let Value::Object(receiver_id) = rt.global_get("receiver") else {
            panic!("receiver")
        };
        let descriptor = {
            let object = rt.obj(callee_id);
            let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
                panic!("callee closure")
            };
            super::lejit_direct_call_helpers::callee_bytecode_effect_descriptor_for_closure(
                &rt, closure,
            )
        };
        let callee_fact = rusty_js_jit::StableCalleePreloadSpec {
            callee_slot: callee_slot as u16,
            callee_payload: i64::from(callee_id.0),
            object_return_nonnull_guard_factory: false,
            string_return_arity: None,
            numeric_return_arity: None,
            object_arg_param_mask: 1,
            object_mutation_arg_param_mask: 1,
            bytecode_effect_descriptor: descriptor,
            pure_primitive_boolean_predicate_effect: false,
        };
        let compiled = with_osr_livein_numeric_const_hint(
            &[OsrLiveInNumericConst {
                slot: bound_slot as u16,
                value: f64::from(bound),
            }],
            || {
                compile_function_osr_mixed_scalar_storeback_entry_this_object_payload_policy(
                    &proto,
                    &[],
                    &contract,
                    &[callee_fact],
                    &[],
                    &[],
                    &[],
                    &[],
                    &[],
                )
            },
        )
        .expect("generated counted body");
        assert_eq!(compiled.func.osr_scalar_mixed_i64_arity(), Some(4));
        assert_eq!(compiled.osr_storeback_slots, vec![induction_slot]);
        assert!(
            compiled.deopt_sites.iter().any(|site| matches!(
                site.reason,
                DeoptReason::CountedCallRegionSideEffectPrefixBailout { .. }
            )),
            "{:?}",
            compiled.deopt_sites
        );
        rusty_js_jit::set_current_runtime(&mut rt as *mut Runtime as usize);
        set_current_deopt_sites(&compiled.deopt_sites);
        take_last_deopt();
        clear_osr_deopt_flag();
        let mut output = [f64::NAN];
        compiled
            .func
            .call_osr_scalar_mixed_i64_storeback(
                &[0.0, 0.0, f64::from(bound), f64::from(initial)],
                &[
                    i64::from(callee_id.0),
                    i64::from(object_id.0),
                    0,
                    i64::from(initial),
                ],
                output.as_mut_ptr(),
            )
            .expect("four-payload invocation");
        let recovered = take_last_deopt();
        rusty_js_jit::clear_current_runtime();
        rusty_js_jit::clear_current_proto();
        clear_current_deopt_sites();
        clear_osr_deopt_flag();
        let calls = if throw_at == 0 {
            (bound - initial).max(0)
        } else {
            throw_at
        };
        assert_eq!(
            rt.object_get(receiver_id, "value"),
            Value::Number(f64::from(calls * 6))
        );
        if throw_at == 0 {
            assert!(recovered.is_none(), "unexpected trip: {recovered:?}");
            assert_eq!(output[0], f64::from(initial.max(bound)));
        } else {
            let state = recovered.expect("generated exception trip");
            assert_eq!(
                state.local_values,
                vec![(induction_slot as u16, i64::from(initial + calls - 1))]
            );
            assert!(state.stack_values.is_empty());
            assert!(
                matches!(state.reason, DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                committed_prefix_count, ..
            } if committed_prefix_count == u64::try_from(calls - 1).unwrap())
            );
            let error = rt.call_function(Value::Object(callee_id), Value::Undefined, vec![]);
            assert!(
                matches!(error, Err(crate::RuntimeError::Thrown(Value::Number(n))) if n == f64::from(throw_at))
            );
            assert_eq!(
                rt.object_get(receiver_id, "value"),
                Value::Number(f64::from(calls * 6)),
                "throw must not replay effects"
            );
        }
        println!(
            "generated initial={initial} bound={bound} throw_at={throw_at} calls={calls} PASS"
        );
    }
}
