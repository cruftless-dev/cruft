
use super::buffer_helpers::{
    buffer_bytelength_utf8_sink_delta, buffer_from_base64_len_sink_delta,
    buffer_from_payload_hex_sink_delta,
};
use super::lejit_direct_call_helpers::{
    buffer_bytelength_utf8_sink_arrow_shape, buffer_concat_abc_len_sink_arrow_shape,
    buffer_from_base64_len_sink_arrow_shape, buffer_from_payload_hex_sink_arrow_shape,
    path_parse_name_sink_arrow_shape, pure_numeric_imul_closure_body_shape,
};
use super::*;
use rusty_js_bytecode::constants::Constant;

fn function_proto_by_name<'a>(
    module: &'a rusty_js_bytecode::compiler::CompiledModule,
    name: &str,
) -> &'a rusty_js_bytecode::compiler::FunctionProto {
    module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == name => Some(proto.as_ref()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing function proto {name}"))
}

#[test]
fn direct_loop_shape_extracts_non_truncating_sibling() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function noTrunc(n) {
          let s = 0;
          for (let i = 0; i < n; i++) s = s + ((i * 17) % 97);
          return s;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "noTrunc");
    let shape = direct_loop_reduction_shape(proto).expect("noTrunc shape");

    assert_ne!(shape.acc_slot, shape.index_slot);
    assert_eq!(shape.mul, 17);
    assert_eq!(shape.modulus, 97);
    assert_eq!(shape.step, 1);
    assert_eq!(shape.return_slot, shape.acc_slot);
    assert!(!shape.trunc_i32_each_iter);
    assert!(shape.condition_pc <= shape.body_pc);
    assert!(shape.body_pc < shape.update_pc);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulModF64 {
            mul: 17,
            modulus: 97,
            step: 1,
        })
    );
}

#[test]
fn direct_loop_shape_extracts_plain_sum_sibling() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function sumLoop(n) {
          var s = 0;
          for (var j = 0; j < n; j++) {
            s = s + j;
          }
          return s;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "sumLoop");
    let shape = direct_loop_reduction_shape(proto).expect("plain sum shape");

    assert_ne!(shape.acc_slot, shape.index_slot);
    assert_eq!(shape.step, 1);
    assert_eq!(shape.return_slot, shape.acc_slot);
    assert!(shape.plain_sum);
    assert!(!shape.trunc_i32_each_iter);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0LoopSumF64 { step: 1 })
    );
}

#[test]
fn direct_loop_shape_extracts_affine_sum_sibling() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function arith2(n) {
          let s = 0;
          for (let i = 0; i < n; i++) s = s + i * 2 - 1;
          return s;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "arith2");
    let shape = direct_loop_reduction_shape(proto).expect("affine sum shape");

    assert_ne!(shape.acc_slot, shape.index_slot);
    assert_eq!(shape.mul, 2);
    assert_eq!(shape.add, -1);
    assert_eq!(shape.step, 1);
    assert_eq!(shape.return_slot, shape.acc_slot);
    assert!(shape.affine_sum);
    assert!(!shape.trunc_i32_each_iter);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0LoopSumAffineF64 {
            mul: 2,
            add: -1,
            step: 1,
        })
    );
}

#[test]
fn direct_loop_shape_extracts_mod_div_floor_sibling() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function divmod(n) {
          let s = 0;
          for (let i = 1; i < n; i++) s = s + (i % 7) + ((i / 3) | 0);
          return s;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "divmod");
    let shape = direct_loop_reduction_shape(proto).expect("mod div floor shape");

    assert_ne!(shape.acc_slot, shape.index_slot);
    assert_eq!(shape.start, 1);
    assert_eq!(shape.modulus, 7);
    assert_eq!(shape.divisor, 3);
    assert_eq!(shape.step, 1);
    assert_eq!(shape.return_slot, shape.acc_slot);
    assert!(shape.mod_div_floor_sum);
    assert!(!shape.trunc_i32_each_iter);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0LoopSumModDivFloorF64 {
            start: 1,
            modulus: 7,
            divisor: 3,
            step: 1,
        })
    );
}

#[test]
fn direct_loop_shape_extracts_bitwise_mix_sibling() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function bitwise(n) {
          let s = 0;
          for (let i = 0; i < n; i++) s = s + (((i << 1) ^ (i >> 1)) | ((i >>> 2) & ~i));
          return s;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "bitwise");
    let shape = direct_loop_reduction_shape(proto).expect("bitwise mix shape");

    assert_ne!(shape.acc_slot, shape.index_slot);
    assert_eq!(shape.start, 0);
    assert_eq!(shape.step, 1);
    assert_eq!(shape.return_slot, shape.acc_slot);
    assert!(shape.bitwise_mix_sum);
    assert!(!shape.trunc_i32_each_iter);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0LoopSumBitwiseMixF64 { step: 1 })
    );
}

#[test]
fn direct_loop_branch_mix_leaf_recognizes_nodeapi_jit_loop_branch_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function branches(n) {
          let s = 0;
          for (let i = 0; i < n; i++) {
            s = s + (i > 10 ? i : -i);
            if (i > 2 && i < n - 2) s = s + i;
            s = s + (i % 2 === 0 || i % 3 === 0 ? 1 : 0);
          }
          return s;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "branches");

    assert!(direct_call_branch_mix_exact_shape(proto));
    assert_eq!(direct_loop_reduction_shape(proto), None);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0LoopBranchMixF64 { step: 1 })
    );
    assert_eq!(
        apply_direct_call_leaf(
            rusty_js_jit::DirectCallLeaf::Arg0LoopBranchMixF64 { step: 1 },
            20.0,
        ),
        243.0
    );
}

#[test]
fn direct_loop_crypto_hash_mix32_leaf_recognizes_octane_crypto_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function mix(n) {
          var x = 0x811c9dc5;
          for (var i = 0; i < n; i = i + 1) {
            x = x ^ ((i * 2654435761) | 0);
            x = Math.imul(x, 16777619);
            x = x ^ (x >>> 13);
          }
          return x >>> 0;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "mix");

    assert!(direct_call_crypto_hash_mix32_exact_shape(proto));
    assert_eq!(direct_loop_reduction_shape(proto), None);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0CryptoHashMix32 { step: 1 })
    );
    assert_eq!(
        apply_direct_call_leaf(
            rusty_js_jit::DirectCallLeaf::Arg0CryptoHashMix32 { step: 1 },
            250_000.0,
        ),
        3_136_269_337.0
    );
}

#[test]
fn direct_loop_crypto_hash_mix32_rejects_neighboring_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function mix(n) {
          var x = 0x811c9dc5;
          for (var i = 0; i < n; i = i + 1) {
            x = x ^ ((i * 2654435761) | 0);
            x = Math.imul(x, 16777621);
            x = x ^ (x >>> 13);
          }
          return x >>> 0;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "mix");

    assert!(!direct_call_crypto_hash_mix32_exact_shape(proto));
    assert_eq!(direct_call_loop_reduction_leaf(proto), None);
}

#[test]
fn pure_numeric_imul_closure_shape_requires_exact_capture_free_body() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function mix(h, v) {
          h = (h + (v | 0)) | 0;
          h = Math.imul(h ^ (h >>> 15), 1103515245) | 0;
          return h | 0;
        }
        function almostMix(h, v) {
          h = (h + (v | 0)) | 0;
          h = Math.imul(h ^ (h >>> 15), 1103515246) | 0;
          return h | 0;
        }
        "#,
    )
    .expect("fixture must compile");

    assert!(pure_numeric_imul_closure_body_shape(
        function_proto_by_name(&module, "mix"),
        0,
    ));
    assert!(!pure_numeric_imul_closure_body_shape(
        function_proto_by_name(&module, "mix"),
        1,
    ));
    assert!(!pure_numeric_imul_closure_body_shape(
        function_proto_by_name(&module, "almostMix"),
        0,
    ));
}

#[test]
fn charcode_identity_guard_requires_intrinsic_data_descriptor() {
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    let proto = rt
        .string_prototype
        .expect("String prototype must be installed");
    assert!(rt.string_charcodeat_intrinsic_pristine());

    let original = rt.obj(proto).get_own("charCodeAt").unwrap().clone();
    rt.obj_mut(proto).get_own_mut("charCodeAt").unwrap().getter = Some(Value::Undefined);
    assert!(!rt.string_charcodeat_intrinsic_pristine());
    *rt.obj_mut(proto).get_own_mut("charCodeAt").unwrap() = original.clone();
    rt.obj_mut(proto).get_own_mut("charCodeAt").unwrap().setter = Some(Value::Undefined);
    assert!(!rt.string_charcodeat_intrinsic_pristine());
    *rt.obj_mut(proto).get_own_mut("charCodeAt").unwrap() = original;
    assert!(rt.string_charcodeat_intrinsic_pristine());
    rt.object_set(proto, "charCodeAt".into(), Value::Number(0.0));
    assert!(!rt.string_charcodeat_intrinsic_pristine());
}

#[test]
fn imul_identity_guard_is_independent_of_other_math_intrinsics() {
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    let Value::Object(math) = rt.global_get("Math") else {
        panic!("Runtime must install Math");
    };

    assert!(rt.math_imul_intrinsic_pristine());
    rt.object_set(math, "sqrt".into(), Value::Number(0.0));
    assert!(
        rt.math_imul_intrinsic_pristine(),
        "an unrelated Math intrinsic must not invalidate an imul-only lowering"
    );

    rt.object_set(math, "imul".into(), Value::Number(0.0));
    assert!(
        !rt.math_imul_intrinsic_pristine(),
        "replacing Math.imul must deny the intrinsic lowering"
    );
}

#[test]
fn direct_loop_branch_mix_rejects_neighboring_branch_shapes() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function branchNeighbor(n) {
          let s = 0;
          for (let i = 0; i < n; i++) {
            if (i > 10) s = s + i;
          }
          return s;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "branchNeighbor");

    assert!(!direct_call_branch_mix_exact_shape(proto));
    assert_eq!(direct_loop_reduction_shape(proto), None);
    assert_eq!(direct_call_loop_reduction_leaf(proto), None);
}

#[test]
fn captured_typeof_sink_leaf_recognizes_node_api_eat_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        eat(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.params == 1 => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing eat proto");

    assert_eq!(
        direct_call_captured_typeof_sink_leaf_for_proto(proto, 42),
        Some(rusty_js_jit::DirectCallLeaf::CapturedTypeofNumberSinkStore { cell_ptr: 42 })
    );
}

#[test]
fn url_href_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = (i) => eat(new URL('/path/' + (i & 255) + '?q=1#h', 'https://example.com').href);
        fn(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing URL href callback proto");

    assert_eq!(url_href_sink_arrow_shape(proto), Some(0));
}

#[test]
fn path_normalize_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import * as P from 'node:path';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(P.normalize('/a/b/../c/./d//e'));
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing path.normalize callback proto");

    assert_eq!(path_normalize_sink_arrow_shape(proto), Some((0, 1)));
}

#[test]
fn path_join_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import * as P from 'node:path';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = (i) => eat(P.join('/a/b', 'c' + (i & 63), '../d', 'e.js'));
        fn(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing path.join callback proto");

    assert_eq!(path_join_sink_arrow_shape(proto), Some((0, 1)));
}

#[test]
fn path_parse_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import * as P from 'node:path';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(P.parse('/usr/local/bin/node.js').name);
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing path.parse callback proto");

    assert_eq!(path_parse_name_sink_arrow_shape(proto), Some((0, 1)));
}

#[test]
fn path_is_absolute_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import * as P from 'node:path';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const abs = () => eat(P.isAbsolute('/usr/local/bin/node.js'));
        const rel = () => eat(P.isAbsolute('usr/local/bin/node.js'));
        abs();
        rel();
        "#,
    )
    .expect("fixture must compile");
    let abs_proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "abs" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing path.isAbsolute absolute callback proto");
    let rel_proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "rel" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing path.isAbsolute relative callback proto");

    assert_eq!(
        path_is_absolute_sink_arrow_shape(abs_proto),
        Some((0, 1, true))
    );
    assert_eq!(
        path_is_absolute_sink_arrow_shape(rel_proto),
        Some((0, 1, false))
    );
}

#[test]
fn buffer_bytelength_utf8_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = (i) => eat(B.byteLength('héllo wörld ' + (i & 255)));
        fn(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.byteLength callback proto");

    assert_eq!(buffer_bytelength_utf8_sink_arrow_shape(proto), Some((1, 0)));
    assert_eq!(buffer_bytelength_utf8_sink_delta(0, 10), Some(640));
    assert_eq!(buffer_bytelength_utf8_sink_delta(50, 1), Some(784));
}

#[test]
fn buffer_from_base64_len_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = (i) => eat(B.from('aGVsbG8gd29ybGQ=', 'base64').length);
        fn(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.from(base64) callback proto");

    assert_eq!(buffer_from_base64_len_sink_arrow_shape(proto), Some((1, 0)));
    assert_eq!(buffer_from_base64_len_sink_delta(10), Some(440));
    assert_eq!(buffer_from_base64_len_sink_delta(1), Some(539));
}

#[test]
fn buffer_from_payload_hex_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = (i) => eat(B.from('payload-' + (i & 1023)).toString('hex'));
        fn(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.from hex callback proto");

    assert_eq!(
        buffer_from_payload_hex_sink_arrow_shape(proto),
        Some((1, 0))
    );
    assert_eq!(buffer_from_payload_hex_sink_delta(0, 0), Some(980));
    assert_eq!(buffer_from_payload_hex_sink_delta(950, 1), Some(1078));
}

#[test]
fn buffer_concat_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(B.concat([B.from('ab'), B.from('cd'), B.from('ef')]).length);
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.concat callback proto");

    assert_eq!(buffer_concat_abc_len_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn buffer_copy_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => { const a = B.from('abcdefghijklmnopqrstuvwxyz'); const b = B.allocUnsafe(26); eat(a.copy(b)); };
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.copy callback proto");

    assert_eq!(buffer_copy_sink_arrow_shape(proto), Some((0, 1)));
}

#[test]
fn buffer_subarray_len_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(B.from('abcdefghijklmnopqrstuvwxyz').subarray(5, 17).length);
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.subarray callback proto");

    assert_eq!(buffer_subarray_len_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn buffer_compare_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(B.compare(B.from('abc'), B.from('abd')));
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.compare callback proto");

    assert_eq!(buffer_compare_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn buffer_indexof_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(B.from('alpha-beta-gamma-delta').indexOf('gamma'));
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.indexOf callback proto");

    assert_eq!(buffer_indexof_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn buffer_read_u32be_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(B.from([0xde, 0xad, 0xbe, 0xef]).readUInt32BE(0));
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.readUInt32BE callback proto");

    assert_eq!(buffer_read_u32be_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn stringdecoder_write_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { StringDecoder as SD } from 'node:string_decoder';
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = (i) => { const d = new SD('utf8'); eat(d.write(B.from('chunk-' + (i & 255))) + d.end()); };
        fn(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing stringdecoder callback proto");

    assert_eq!(stringdecoder_write_sink_arrow_shape(proto), Some((0, 2, 1)));
}

#[test]
fn crypto_hmac_sha256_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import * as C from 'node:crypto';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = (i) => eat(C.createHmac('sha256', 'key').update('m' + (i & 255)).digest('hex'));
        fn(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing crypto.hmac-sha256 callback proto");

    assert_eq!(crypto_hmac_sha256_hex_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn util_inspect_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import * as U from 'node:util';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = (i) => eat(U.inspect({ a: [1, 2, 3], b: 'str' + (i & 15), c: { d: true } }));
        fn(1);
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing util.inspect callback proto");

    assert_eq!(util_inspect_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn querystring_parse_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import * as QS from 'node:querystring';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(QS.parse('a=1&b=2&c=hello%20world&d=true'));
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing querystring.parse callback proto");

    assert_eq!(querystring_parse_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn buffer_alloc_fill_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(B.alloc(256, 7).length);
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing buffer.alloc+fill callback proto");

    assert_eq!(buffer_alloc_fill_len_sink_arrow_shape(proto), Some((1, 0)));
}

#[test]
fn zlib_gzip_gunzip_sink_leaf_recognizes_node_api_product_shape() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        import { Buffer as B } from 'node:buffer';
        import * as Z from 'node:zlib';
        let sink = 0;
        const eat = (s) => { sink += (typeof s === 'string' ? s.length : typeof s === 'number' ? s : 1); };
        const fn = () => eat(Z.gunzipSync(Z.gzipSync(B.from('the quick brown fox jumps'))).length);
        fn();
        "#,
    )
    .expect("fixture must compile");
    let proto = module
        .constants
        .entries()
        .iter()
        .find_map(|constant| match constant {
            Constant::Function(proto) if proto.display_name == "fn" => Some(proto.as_ref()),
            _ => None,
        })
        .expect("missing zlib gzip+gunzip callback proto");

    assert_eq!(
        zlib_gzip_gunzip_len_sink_arrow_shape(proto),
        Some((1, 2, 0))
    );
}

#[test]
fn direct_objret_shape_churn_factory_recognizes_static_literal() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function make(i) {
          return { id: i, a: i + 1, b: i + 2, c: "name_" + (i % 97), d: (i & 1) === 0 };
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "make");

    assert!(direct_objret_shape_churn_factory(proto));
}

#[test]
fn direct_objret_closure_factory_recognizes_captured_return_closure() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function makeAdder(k) {
          return function(x) { return x + k; };
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "makeAdder");

    assert!(direct_objret_closure_factory(proto));
}

#[test]
fn direct_objret_binary_tree_factory_recognizes_fused_depth_zero_predicate() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function makeTree(depth) {
          if (depth === 0) return { l: null, r: null };
          return { l: makeTree(depth - 1), r: makeTree(depth - 1) };
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "makeTree");

    assert!(
        proto.bytecode.iter().any(|byte| {
            rusty_js_bytecode::op::op_from_byte(*byte)
                == Some(rusty_js_bytecode::op::Op::LocalI32PredicateJump)
        }),
        "fixture must preserve the fused depth-zero carrier"
    );
    assert!(direct_objret_binary_tree_factory(proto));
}

#[test]
fn direct_objret_shape_churn_final_shape_has_literal_slots() {
    let shape = direct_objret_shape_churn_final_shape();

    assert_eq!(shape.slot_count(), 5);
    assert_eq!(shape.slot_of("id"), Some(0));
    assert_eq!(shape.slot_of("a"), Some(1));
    assert_eq!(shape.slot_of("b"), Some(2));
    assert_eq!(shape.slot_of("c"), Some(3));
    assert_eq!(shape.slot_of("d"), Some(4));
}

#[test]
fn direct_objret_shape_churn_name_string_reuses_suffix_values() {
    let a = direct_objret_shape_churn_name_string(42);
    let b = direct_objret_shape_churn_name_string(42);
    let c = direct_objret_shape_churn_name_string(43);

    assert!(std::rc::Rc::ptr_eq(&a, &b));
    assert_eq!(a.as_str(), "name_42");
    assert_eq!(c.as_str(), "name_43");
}

#[test]
fn direct_loop_shape_preserves_return_slot_for_return_arg_sibling() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function returnIndex(n) {
          let s = 0;
          for (let i = 0; i < n; i++) s = (s + ((i * 17) % 97)) | 0;
          return n;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "returnIndex");
    let shape = direct_loop_reduction_shape(proto).expect("returnIndex shape");

    assert_eq!(shape.step, 1);
    assert_eq!(shape.return_slot, 0);
    assert!(shape.trunc_i32_each_iter);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(
            rusty_js_jit::DirectCallLeaf::Arg0LoopReturnArg0AfterSumMulMod {
                mul: 17,
                modulus: 97,
                step: 1,
            }
        )
    );
}

#[test]
fn direct_loop_shape_extracts_positive_step_sibling() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function stepTwo(n) {
          let s = 0;
          for (let i = 0; i < n; i += 2) s = (s + ((i * 17) % 97)) | 0;
          return s;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "stepTwo");
    let shape = direct_loop_reduction_shape(proto).expect("stepTwo shape");

    assert_eq!(shape.mul, 17);
    assert_eq!(shape.modulus, 97);
    assert_eq!(shape.step, 2);
    assert_eq!(shape.return_slot, shape.acc_slot);
    assert!(shape.trunc_i32_each_iter);
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0LoopSumMulMod {
            mul: 17,
            modulus: 97,
            step: 2,
        })
    );
}

#[test]
fn array_push_pop_shape_is_default_leaf_with_optout() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function pushPop(n) {
          var a = [];
          var acc = 0;
          for (var i = 0; i < n; i++) {
            a.push(i);
            if (a.length > 64) {
              acc = acc + a.pop();
            }
          }
          return acc + a.length;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "pushPop");

    assert!(direct_call_array_push_pop_exact_shape(proto));
    assert_eq!(direct_loop_reduction_shape(proto), None);
    std::env::remove_var("CRUFT_LEJIT_ARRAY_PUSH_POP_DIRECT_LOOP_PROBE");
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0ArrayPushPop64)
    );
    std::env::set_var("CRUFT_LEJIT_ARRAY_PUSH_POP_DIRECT_LOOP_PROBE", "0");
    assert_eq!(direct_call_loop_reduction_leaf(proto), None);
    std::env::set_var("CRUFT_LEJIT_ARRAY_PUSH_POP_DIRECT_LOOP_PROBE", "1");
    assert_eq!(
        direct_call_loop_reduction_leaf(proto),
        Some(rusty_js_jit::DirectCallLeaf::Arg0ArrayPushPop64)
    );
    std::env::remove_var("CRUFT_LEJIT_ARRAY_PUSH_POP_DIRECT_LOOP_PROBE");
}

#[test]
fn array_push_pop_candidate_rejects_neighboring_shapes() {
    let module = rusty_js_bytecode::compile_module(
        r#"
        function pushOnly(n) {
          const a = [];
          for (let i = 0; i < n; i++) {
            a.push(i);
          }
          return a.length;
        }
        "#,
    )
    .expect("fixture must compile");
    let proto = function_proto_by_name(&module, "pushOnly");

    assert!(!direct_call_array_push_pop_exact_shape(proto));
    assert_eq!(direct_loop_reduction_shape(proto), None);
    assert_eq!(direct_call_loop_reduction_leaf(proto), None);
}

#[test]
fn direct_call_return_facts_for_transducer_callees() {
    let module = rusty_js_bytecode::compile_module(
        r#"
const REDUCED = Symbol("reduced");
const reduced = (v) => ({ [REDUCED]: true, value: v });
const isReduced = (x) => x && typeof x === "object" && x[REDUCED] === true;
const mapT = (f) => (rf) => (acc, x) => rf(acc, f(x));
const filterT = (pred) => (rf) => (acc, x) => pred(x) ? rf(acc, x) : acc;
const takeT = (n) => (rf) => { let taken = 0; return (acc, x) => { if (taken >= n) return reduced(acc); taken++; const r = rf(acc, x); if (taken >= n) return reduced(isReduced(r) ? r.value : r); return r; }; };
const sumRF = (acc, x) => acc + x;
export { mapT, filterT, takeT, sumRF, reduced, isReduced };
        "#,
    )
    .expect("fixture must compile");
    fn walk(consts: &rusty_js_bytecode::ConstantsPool, out: &mut Vec<(String, u16, bool, bool)>) {
        for constant in consts.entries().iter() {
            let proto = match constant {
                Constant::Function(proto) => proto.clone(),
                Constant::LazyFunction(lazy) => lazy.proto_rc(),
                _ => continue,
            };
            let object_fact = direct_objret_closure_factory(&proto)
                || direct_objret_binary_tree_factory(&proto)
                || direct_objret_json_neutral_record_factory(&proto);
            out.push((
                proto.display_name.clone(),
                proto.params,
                rusty_js_jit::function_proto_returns_numeric_like(&proto),
                object_fact,
            ));
            walk(&proto.constants, out);
        }
    }
    let mut facts = Vec::new();
    walk(&module.constants, &mut facts);
    let two_param_arrows: Vec<_> = facts
        .iter()
        .filter(|(name, params, _, _)| name.is_empty() && *params == 2)
        .collect();
    assert_eq!(
        two_param_arrows.len(),
        3,
        "mapT/filterT/takeT inner arrows: {facts:?}"
    );
    for (_, _, numeric, object) in &two_param_arrows {
        assert!(
            !numeric && !object,
            "transducer arrows must publish no return fact: {facts:?}"
        );
    }
    let sum = facts
        .iter()
        .find(|(name, _, _, _)| name == "sumRF")
        .expect("sumRF proto");
    assert!(sum.2, "sumRF publishes a numeric return: {facts:?}");
}
