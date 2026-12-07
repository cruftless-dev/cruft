use super::{parse_bytecode_with_stable_callee_preloads, ParsedOp};
use rusty_js_bytecode::compiler::{FunctionProto, LocalDescriptor, UpvalueDescriptor};
use rusty_js_bytecode::constants::ConstantsPool;

pub(super) fn empty_proto(bytecode: Vec<u8>, params: u16) -> FunctionProto {
    let mut locals = Vec::<LocalDescriptor>::new();
    for i in 0..params {
        locals.push(LocalDescriptor {
            name: format!("arg{}", i),
            kind: rusty_js_ast::VariableKind::Let,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        });
    }
    FunctionProto {
        bytecode,
        constants: ConstantsPool::new(),
        params,
        display_name: "test".to_string(),
        function_length: params,
        has_simple_parameters: true,
        locals,
        catch_param_names: Vec::new(),
        upvalues: Vec::<UpvalueDescriptor>::new(),
        upvalue_binding_origins: None,
        declaration_binding_origin: None,
        rest_param_slot: None,
        arguments_slot: None,
        self_name_slot: None,
        self_name_is_immutable: false,
        param_prologue_end: 0,
        is_generator: false,
        line_starts: Vec::new().into(),
        source_map: Vec::new(),
        call_method_sites: Vec::new(),
        construct_tags: Vec::new(),
        source_url: String::new(),
        source_text: None,
        diagnostic_source_text: None,
        is_async: false,
        strict: false,
        is_method: false,
        arguments_forbidden: false,
        is_class_constructor: false,
    }
}

pub(super) fn osr_proto_with_locals(bytecode: Vec<u8>, locals_len: u16) -> FunctionProto {
    let mut proto = empty_proto(bytecode, 0);
    proto.locals = (0..locals_len)
        .map(|i| LocalDescriptor {
            name: format!("l{}", i),
            kind: rusty_js_ast::VariableKind::Var,
            depth: 0,
            top_level_lexical: false,
            script_global_var: false,
            pure_local_no_mirror: false,
        })
        .collect();
    proto
}

use super::{CalleeBytecodeEffectDescriptor, CalleeBytecodeEffectKind};
use std::sync::Mutex;

pub(super) static ENV_TEST_LOCK: Mutex<()> = Mutex::new(());

pub(super) fn test_effect_descriptor(
    kind: CalleeBytecodeEffectKind,
) -> CalleeBytecodeEffectDescriptor {
    CalleeBytecodeEffectDescriptor {
        kind,
        instruction_count: 0,
        arithmetic_ops: 0,
        numeric_arithmetic_ops: 0,
        relational_ops: 0,
        numeric_relational_ops: 0,
        control_ops: 0,
        structured_control_ops: 0,
        local_ops: 0,
        local_load_arg_ops: 0,
        local_load_local_ops: 0,
        local_store_local_ops: 0,
        local_init_local_ops: 0,
        local_store_arg_ops: 0,
        stack_push_i32_ops: 0,
        stack_push_const_ops: 0,
        stack_dup_ops: 0,
        stack_pop_ops: 0,
        stack_push_tdz_ops: 0,
        stack_swap_ops: 0,
        unsupported_stack_ops: 0,
        return_ops: 0,
        return_undef_ops: 0,
        return_value_ops: 0,
        throw_ops: 0,
        try_enter_ops: 0,
        try_exit_ops: 0,
        iterator_close_reads: 0,
        iterator_close_call_ops: 0,
        unsupported_continuation_ops: 0,
        reset_local_cell_ops: 0,
        numeric_conversion_ops: 0,
        increment_ops: 0,
        forof_fast_next_ops: 0,
        global_read_ops: 0,
        known_global_read_ops: 0,
        iterator_result_check_reads: 0,
        iterator_result_check_call_ops: 0,
        iterator_result_property_read_ops: 0,
        accounted_instruction_ops: 0,
        unsupported_body_fragment_ops: 0,
        property_read_ops: 0,
        decoded_property_read_names: 0,
        known_property_read_ops: 0,
        position_velocity_property_read_ops: 0,
        mass_property_read_ops: 0,
        unknown_property_read_ops: 0,
        property_write_ops: 0,
        decoded_property_write_names: 0,
        position_velocity_property_write_ops: 0,
        unknown_property_write_ops: 0,
        index_read_ops: 0,
        dense_body_array_index_read_ops: 0,
        unknown_index_read_ops: 0,
        index_write_ops: 0,
        call_ops: 0,
        first_call2_pc: None,
        first_getindex_pc: None,
        first_setindex_pc: None,
        mutating_arg_param_mask: None,
        setindex_receiver_param: None,
        setindex_index_local: None,
        setindex_value_local: None,
        first_call2_arg0_local: None,
        first_call2_arg1_local: None,
        first_getindex_receiver_param: None,
        first_getindex_index_local: None,
        length_getprop_ops: 0,
        first_length_receiver_param: None,
        forward_conditional_jump_ops: 0,
        backward_jump_ops: 0,
        first_forward_conditional_jump_pc: None,
        first_backward_jump_pc: None,
        outer_index_local: None,
        inner_index_local: None,
        accumulator_local: None,
        outer_backedge_pc: None,
        inner_backedge_pc: None,
        math_sqrt_reads: 0,
        math_sqrt_call_ops: 0,
        first_math_sqrt_operand_local: None,
        first_math_sqrt_result_local: None,
        body_count: 0,
        numeric_field_count: 0,
        numeric_read_value_count: 0,
        numeric_write_plan_count: 0,
        position_velocity_write_mask: 0,
        captured_object_upvalue_slot: None,
        captured_object_property_idx: None,
        captured_object_arg0_mask: None,
        forwarding_target_upvalue_slot: None,
        forwarding_arg0_mask: None,
        object_field_rmw_field_count: 0,
        object_field_rmw_field_prop_idxs: [0; 8],
        forwarding_target_effect_kind: None,
    }
}

pub(super) fn parse_bytecode(
    bc: &[u8],
    constants: &ConstantsPool,
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Result<Vec<(usize, ParsedOp)>, String> {
    parse_bytecode_with_stable_callee_preloads(
        bc,
        constants,
        locals,
        &std::collections::HashSet::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
}
