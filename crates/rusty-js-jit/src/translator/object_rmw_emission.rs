use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{F64, I32, I64};
use cranelift_codegen::ir::{FuncRef, InstBuilder, MemFlags, Value as ClValue};
use cranelift_frontend::{FunctionBuilder, Variable};

pub(super) fn emit_mwor_value_ptr_load(builder: &mut FunctionBuilder, prop_idx: u16) -> ClValue {
    let m = MemFlags::trusted();
    let ptr_addr = builder.ins().iconst(
        I64,
        (crate::deopt::mwor_value_ptr_base_addr() + (prop_idx as usize) * 8) as i64,
    );
    builder.ins().load(I64, m, ptr_addr, 0)
}

pub(super) fn init_cwc_forward_value_var(builder: &mut FunctionBuilder, var: Variable) {
    builder.declare_var(var, F64);
    let zero = builder.ins().f64const(0.0);
    builder.def_var(var, zero);
}

pub(super) fn emit_mwor_raw_getprop(
    builder: &mut FunctionBuilder,
    value_ptr: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    builder
        .ins()
        .load(F64, m, value_ptr, layout.value_number_payload_off)
}

pub(super) fn emit_mwor_raw_setprop(
    builder: &mut FunctionBuilder,
    value_ptr: ClValue,
    value_f64: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) {
    let m = MemFlags::trusted();
    builder
        .ins()
        .store(m, value_f64, value_ptr, layout.value_number_payload_off);
}

pub(super) fn emit_object_field_rmw_value_cell_lookup(
    builder: &mut FunctionBuilder,
    receiver_object_id: ClValue,
    prop_idx: u16,
    result_var: Variable,
    lookup_ref: Option<FuncRef>,
) -> ClValue {
    if let Some(lookup_ref) = lookup_ref {
        let prop = builder.ins().iconst(I64, prop_idx as i64);
        let call = builder.ins().call(lookup_ref, &[receiver_object_id, prop]);
        return builder.inst_results(call)[0];
    }
    let m = MemFlags::trusted();
    let zero = builder.ins().iconst(I64, 0);
    let prop = builder.ins().iconst(I64, prop_idx as i64);
    let object_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_value_cell_object_base_addr() as i64,
    );
    let prop_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_value_cell_prop_base_addr() as i64,
    );
    let ptr_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_value_cell_ptr_base_addr() as i64,
    );
    let len_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_value_cell_len_addr() as i64,
    );
    let len = builder.ins().load(I64, m, len_addr, 0);
    builder.declare_var(result_var, I64);
    builder.def_var(result_var, zero);

    let done_block = builder.create_block();
    for idx in 0..crate::deopt::OBJECT_FIELD_RMW_VALUE_CELL_MAX {
        let in_range_block = builder.create_block();
        let next_block = builder.create_block();
        let idx_v = builder.ins().iconst(I64, idx as i64);
        let in_range = builder.ins().icmp(IntCC::UnsignedLessThan, idx_v, len);
        builder
            .ins()
            .brif(in_range, in_range_block, &[], done_block, &[]);

        builder.switch_to_block(in_range_block);
        builder.seal_block(in_range_block);
        let object_addr = builder.ins().iadd_imm(object_base_addr, (idx * 4) as i64);
        let row_object_u32 = builder.ins().load(I32, m, object_addr, 0);
        let row_object = builder.ins().uextend(I64, row_object_u32);
        let prop_addr = builder.ins().iadd_imm(prop_base_addr, (idx * 4) as i64);
        let row_prop_u32 = builder.ins().load(I32, m, prop_addr, 0);
        let row_prop = builder.ins().uextend(I64, row_prop_u32);
        let object_match = builder
            .ins()
            .icmp(IntCC::Equal, row_object, receiver_object_id);
        let prop_match = builder.ins().icmp(IntCC::Equal, row_prop, prop);
        let row_match = builder.ins().band(object_match, prop_match);
        let match_block = builder.create_block();
        let miss_block = builder.create_block();
        builder
            .ins()
            .brif(row_match, match_block, &[], miss_block, &[]);

        builder.switch_to_block(match_block);
        builder.seal_block(match_block);
        let ptr_addr = builder.ins().iadd_imm(ptr_base_addr, (idx * 8) as i64);
        let value_ptr = builder.ins().load(I64, m, ptr_addr, 0);
        builder.def_var(result_var, value_ptr);
        builder.ins().jump(next_block, &[]);

        builder.switch_to_block(miss_block);
        builder.seal_block(miss_block);
        builder.ins().jump(next_block, &[]);

        builder.switch_to_block(next_block);
        builder.seal_block(next_block);
    }
    builder.ins().jump(done_block, &[]);
    builder.switch_to_block(done_block);
    builder.seal_block(done_block);
    builder.use_var(result_var)
}

pub(super) fn emit_object_field_rmw_value_cell_ptr_for_one_based_index(
    builder: &mut FunctionBuilder,
    one_based_index: ClValue,
) -> ClValue {
    let m = MemFlags::trusted();
    let one = builder.ins().iconst(I64, 1);
    let zero_based_index = builder.ins().isub(one_based_index, one);
    let byte_offset = builder.ins().imul_imm(zero_based_index, 8);
    let ptr_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_value_cell_ptr_base_addr() as i64,
    );
    let ptr_slot_addr = builder.ins().iadd(ptr_base_addr, byte_offset);
    builder.ins().load(I64, m, ptr_slot_addr, 0)
}

pub(super) fn emit_object_field_rmw_receiver_set_inline_lookup(
    builder: &mut FunctionBuilder,
    site_idx: usize,
    receiver_object_id: ClValue,
    prop_idx: u16,
    result_var: Variable,
) -> ClValue {
    let m = MemFlags::trusted();
    let zero = builder.ins().iconst(I64, 0);
    let prop = builder.ins().iconst(I64, prop_idx as i64);
    let object_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_site_receiver_set_object_base_addr() as i64,
    );
    let prop_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_site_receiver_set_prop_base_addr() as i64,
    );
    let row_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_site_receiver_set_row_base_addr() as i64,
    );
    let value_object_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_value_cell_object_base_addr() as i64,
    );
    let value_prop_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_value_cell_prop_base_addr() as i64,
    );
    let value_ptr_base_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_field_rmw_value_cell_ptr_base_addr() as i64,
    );
    builder.declare_var(result_var, I64);
    builder.def_var(result_var, zero);

    let done_block = builder.create_block();
    let base = site_idx * crate::deopt::OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS;
    for way in 0..crate::deopt::OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS {
        let slot = base + way;
        if slot >= crate::deopt::OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX {
            continue;
        }
        let next_block = builder.create_block();
        let object_addr = builder.ins().iadd_imm(object_base_addr, (slot * 4) as i64);
        let cached_receiver_u32 = builder.ins().load(I32, m, object_addr, 0);
        let cached_receiver = builder.ins().uextend(I64, cached_receiver_u32);
        let prop_addr = builder.ins().iadd_imm(prop_base_addr, (slot * 4) as i64);
        let cached_prop_u32 = builder.ins().load(I32, m, prop_addr, 0);
        let cached_prop = builder.ins().uextend(I64, cached_prop_u32);
        let receiver_match = builder
            .ins()
            .icmp(IntCC::Equal, cached_receiver, receiver_object_id);
        let prop_match = builder.ins().icmp(IntCC::Equal, cached_prop, prop);
        let cache_match = builder.ins().band(receiver_match, prop_match);
        let match_block = builder.create_block();
        builder
            .ins()
            .brif(cache_match, match_block, &[], next_block, &[]);

        builder.switch_to_block(match_block);
        builder.seal_block(match_block);
        let row_addr = builder.ins().iadd_imm(row_base_addr, (slot * 4) as i64);
        let row_one_based_u32 = builder.ins().load(I32, m, row_addr, 0);
        let row_one_based = builder.ins().uextend(I64, row_one_based_u32);
        let row_present = builder.ins().icmp(IntCC::NotEqual, row_one_based, zero);
        let row_present_block = builder.create_block();
        builder
            .ins()
            .brif(row_present, row_present_block, &[], next_block, &[]);

        builder.switch_to_block(row_present_block);
        builder.seal_block(row_present_block);
        let one = builder.ins().iconst(I64, 1);
        let row_idx = builder.ins().isub(row_one_based, one);
        let row_object_offset = builder.ins().imul_imm(row_idx, 4);
        let row_object_addr = builder
            .ins()
            .iadd(value_object_base_addr, row_object_offset);
        let row_object_u32 = builder.ins().load(I32, m, row_object_addr, 0);
        let row_object = builder.ins().uextend(I64, row_object_u32);
        let row_prop_offset = builder.ins().imul_imm(row_idx, 4);
        let row_prop_addr = builder.ins().iadd(value_prop_base_addr, row_prop_offset);
        let row_prop_u32 = builder.ins().load(I32, m, row_prop_addr, 0);
        let row_prop = builder.ins().uextend(I64, row_prop_u32);
        let row_object_match = builder
            .ins()
            .icmp(IntCC::Equal, row_object, receiver_object_id);
        let row_prop_match = builder.ins().icmp(IntCC::Equal, row_prop, prop);
        let row_match = builder.ins().band(row_object_match, row_prop_match);
        let row_match_block = builder.create_block();
        builder
            .ins()
            .brif(row_match, row_match_block, &[], next_block, &[]);

        builder.switch_to_block(row_match_block);
        builder.seal_block(row_match_block);
        let ptr_offset = builder.ins().imul_imm(row_idx, 8);
        let ptr_addr = builder.ins().iadd(value_ptr_base_addr, ptr_offset);
        let value_ptr = builder.ins().load(I64, m, ptr_addr, 0);
        builder.def_var(result_var, value_ptr);
        builder.ins().jump(done_block, &[]);

        builder.switch_to_block(next_block);
        builder.seal_block(next_block);
    }
    builder.ins().jump(done_block, &[]);
    builder.switch_to_block(done_block);
    builder.seal_block(done_block);
    builder.use_var(result_var)
}
