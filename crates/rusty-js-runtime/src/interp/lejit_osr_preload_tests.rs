use super::lejit_osr_preload::osr_rewrite_coordinate_proof;
use super::lejit_osr_preload::osr_rewrite_upvalue_host_global_preloads_tracked;
use super::*;
use crate::value::InternalKind;
use rusty_js_bytecode::op::Op;

fn run_on_large_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name("lejit-osr-preload-test".to_string())
        .stack_size(64 * 1024 * 1024)
        .spawn(f)
        .expect("spawn large-stack LeJIT preload test runner")
        .join()
        .expect("large-stack LeJIT preload test runner must not panic");
}

#[test]
fn cjs_captured_path_namespace_rewrites_to_a_current_host_global_preload() {
    run_on_large_stack(|| cjs_captured_path_namespace_rewrite_impl());
}

fn cjs_captured_path_namespace_rewrite_impl() {
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.install_host_hook(crate::module::HostHook::ResolveBuiltinModule(Box::new(
        |rt, specifier| {
            if specifier != "node:path" {
                return Ok(None);
            }
            let path = rt.alloc_object(crate::value::Object::new_ordinary());
            for property in [
                "parse",
                "join",
                "normalize",
                "sep",
                "delimiter",
                "isAbsolute",
            ] {
                rt.object_set(path, property.into(), Value::Undefined);
            }
            Ok(Some(path))
        },
    )));
    let namespace = rt
        .evaluate_cjs_module(
            "const path = require('path'); exports.isAbsolute = function(value) { return path.isAbsolute(value); };",
            "file:///tmp/lejit-osr-preload-path.cjs",
        )
        .expect("CJS Path fixture should evaluate");
    let Value::Object(closure_id) = rt.object_get(namespace, "isAbsolute") else {
        panic!("CJS fixture should export the closure");
    };
    let InternalKind::Closure(closure) = &rt.obj(closure_id).internal_kind else {
        panic!("CJS export should remain a closure");
    };
    let path_upvalue_slot = closure
        .upvalues
        .iter()
        .position(|cell| {
            matches!(
                &*cell.borrow(),
                Value::Object(object_id)
                    if super::host_helpers::entry_object_is_path_namespace(rt.obj(*object_id))
            )
        })
        .expect("fixture should capture the Path namespace");

    let empty_module = rusty_js_bytecode::compile_module("").expect("empty module should compile");
    let mut frame = Frame::new_module(&empty_module);
    frame
        .upvalues
        .push(closure.upvalues[path_upvalue_slot].clone());

    let source = vec![Op::LoadUpvalue as u8, 0, 0, Op::Return as u8];
    let mut proof = osr_rewrite_coordinate_proof(&source);
    let (rewritten, locals, preloads, specs) = osr_rewrite_upvalue_host_global_preloads_tracked(
        &rt as *const Runtime,
        &frame,
        17,
        3,
        source.clone(),
        frame.locals_names.to_vec(),
        &mut proof,
    )
    .expect("captured current Path namespace should publish a preload");

    assert_eq!(preloads.len(), 1);
    assert_eq!(specs.len(), 1);
    assert!(matches!(
        preloads[0].source,
        super::lejit_osr_types::OsrStableHostGlobalPreloadSource::Upvalue { upvalue_slot: 0 }
    ));
    assert_eq!(
        preloads[0].object_kind,
        rusty_js_jit::ic_table::HostGlobalObjectKind::Path
    );
    assert_eq!(specs[0].object_kind, preloads[0].object_kind);
    assert_eq!(locals.len(), 1);
    assert_eq!(rewritten[0], Op::LoadUpvalue as u8);
    assert_eq!(rewritten[3], Op::InitLocal as u8);
    assert_eq!(rewritten[6], Op::LoadLocal as u8);
    assert_eq!(&rewritten[9..], &source[3..]);
    assert_eq!(proof.source_pc(0, 3), Some(3));
    assert_eq!(proof.source_pc(9, 3), Some(6));
}
