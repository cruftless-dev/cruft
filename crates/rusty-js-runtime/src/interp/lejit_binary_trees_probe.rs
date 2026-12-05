use super::lejit_captured_upvalue_helpers::direct_callee_captured_upvalue_rewrite;
use super::Runtime;
use crate::value::{ClosureInternals, InternalKind, Object, Value};
use rusty_js_bytecode::op::Op;

fn lejit_probe_empty_proto(
    constants: rusty_js_bytecode::ConstantsPool,
) -> rusty_js_bytecode::compiler::FunctionProto {
    rusty_js_bytecode::compiler::FunctionProto {
        bytecode: Vec::new(),
        constants,
        params: 0,
        display_name: "lejit-probe".to_string(),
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

#[doc(hidden)]
pub fn lejit_binary_trees_stable_callee_publication_probe() -> Result<(), &'static str> {
    let mut rt = Runtime::new();

    let mut make_tree_proto = lejit_probe_empty_proto(rusty_js_bytecode::ConstantsPool::new());
    make_tree_proto.display_name = "makeTree".to_string();
    make_tree_proto.params = 1;
    make_tree_proto.bytecode = vec![Op::ReturnUndef as u8];
    let make_tree_closure = ClosureInternals {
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
    let mut make_tree_object = Object::new_ordinary();
    make_tree_object.internal_kind = InternalKind::Closure(Box::new(make_tree_closure));
    let make_tree_id = rt.alloc_object(make_tree_object);

    let mut check_proto = lejit_probe_empty_proto(rusty_js_bytecode::ConstantsPool::new());
    check_proto.display_name = "check".to_string();
    check_proto.params = 1;
    check_proto.bytecode = vec![Op::ReturnUndef as u8];
    let check_closure = ClosureInternals {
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
    let mut check_object = Object::new_ordinary();
    check_object.internal_kind = InternalKind::Closure(Box::new(check_closure));
    let check_id = rt.alloc_object(check_object);

    let mut wrapper_proto = lejit_probe_empty_proto(rusty_js_bytecode::ConstantsPool::new());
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
    let wrapper_closure = ClosureInternals {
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

    let rewrite = direct_callee_captured_upvalue_rewrite(&rt, &wrapper_closure)?;
    if rewrite.callee_specs.len() != 2 || rewrite.callee_guards.len() != 2 {
        return Err("binary-trees callee pair did not publish two stable callees");
    }
    let payloads: Vec<i64> = rewrite
        .callee_specs
        .iter()
        .map(|spec| spec.callee_payload)
        .collect();
    if payloads != vec![i64::from(make_tree_id.0), i64::from(check_id.0)] {
        return Err("binary-trees callee payloads do not match captured closures");
    }
    if !rewrite
        .proto
        .locals
        .iter()
        .any(|local| local.name.contains("makeTree.callee"))
    {
        return Err("makeTree callee preload local missing");
    }
    if !rewrite
        .proto
        .locals
        .iter()
        .any(|local| local.name.contains("check.callee"))
    {
        return Err("check callee preload local missing");
    }
    Ok(())
}
