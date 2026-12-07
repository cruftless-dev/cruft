use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{I64, I8};
use cranelift_codegen::ir::{FuncRef, InstBuilder, MemFlags};
use cranelift_frontend::FunctionBuilder;

use super::policy::{
    aria_generated_constraints_dense_string_array_comparison_enabled,
    aria_generated_constraints_element_string_comparison_enabled,
    aria_generated_constraints_element_string_content_comparison_enabled,
    aria_generated_constraints_element_string_payload_comparison_enabled,
    aria_generated_constraints_element_value_dereference_enabled,
    aria_generated_entry_table_prebody_publication_contract_enabled,
    aria_generated_predicate_body_consumption_enabled,
    aria_generated_tag_payload_dereference_enabled,
};

pub(super) fn emit_aria_generated_entry_table_load_opcode_contract(
    builder: &mut FunctionBuilder,
    _layout: &crate::deopt::InlineIcLayout,
    aria_string_content_eq_ref: Option<FuncRef>,
) {
    let m = MemFlags::trusted();
    let base = crate::deopt::aria_shape_value_cell_base_addr();
    let zero = builder.ins().iconst(I64, 0);
    let generated_tag_payload_dereference = aria_generated_tag_payload_dereference_enabled()
        && aria_generated_entry_table_prebody_publication_contract_enabled();
    let generated_predicate_body_consumption =
        generated_tag_payload_dereference && aria_generated_predicate_body_consumption_enabled();
    let mut tags = Vec::with_capacity(crate::deopt::ARIA_SHAPE_CELL_COUNT);
    let mut payloads = Vec::with_capacity(crate::deopt::ARIA_SHAPE_CELL_COUNT);
    for cell in 0..crate::deopt::ARIA_SHAPE_CELL_COUNT {
        let ptr_addr = builder
            .ins()
            .iconst(I64, (base + cell * std::mem::size_of::<usize>()) as i64);
        let value_ptr = builder.ins().load(I64, m, ptr_addr, 0);
        let _nonzero = builder.ins().icmp(IntCC::NotEqual, value_ptr, zero);
        if generated_tag_payload_dereference {
            let tag = builder.ins().load(I8, m, value_ptr, 0);
            let payload = builder.ins().load(
                I64,
                m,
                value_ptr,
                crate::deopt::inline_ic_layout().value_number_payload_off,
            );
            let _tag_wide = builder.ins().uextend(I64, tag);
            let _payload_nonzero = builder.ins().icmp(IntCC::NotEqual, payload, zero);
            tags.push(tag);
            payloads.push(payload);
        }
    }
    if generated_predicate_body_consumption
        && tags.len() == crate::deopt::ARIA_SHAPE_CELL_COUNT
        && payloads.len() == crate::deopt::ARIA_SHAPE_CELL_COUNT
    {
        let string_tag = builder.ins().iconst(I8, 4);
        let object_tag = builder.ins().iconst(I8, 7);
        let mut ok = builder.ins().icmp(IntCC::Equal, tags[0], string_tag);
        let rhs_name_tag_ok = builder.ins().icmp(IntCC::Equal, tags[1], string_tag);
        ok = builder.ins().band(ok, rhs_name_tag_ok);
        for tag in tags.iter().skip(2) {
            let object_tag_ok = builder.ins().icmp(IntCC::Equal, *tag, object_tag);
            ok = builder.ins().band(ok, object_tag_ok);
        }
        let name_payload_eq = builder.ins().icmp(IntCC::Equal, payloads[0], payloads[1]);
        let _generated_body_candidate = builder.ins().band(ok, name_payload_eq);
        if aria_generated_constraints_dense_string_array_comparison_enabled()
            && _layout.array_verified
        {
            let lhs_constraints_obj =
                crate::stub_aarch64::emit_array_object_addr(builder, payloads[2], _layout);
            let rhs_constraints_obj =
                crate::stub_aarch64::emit_array_object_addr(builder, payloads[3], _layout);
            let lhs_dense_flag =
                builder
                    .ins()
                    .load(I8, m, lhs_constraints_obj, _layout.object_array_dense_off);
            let rhs_dense_flag =
                builder
                    .ins()
                    .load(I8, m, rhs_constraints_obj, _layout.object_array_dense_off);
            let zero_i8 = builder.ins().iconst(I8, 0);
            let lhs_dense_ok = builder.ins().icmp(IntCC::NotEqual, lhs_dense_flag, zero_i8);
            let rhs_dense_ok = builder.ins().icmp(IntCC::NotEqual, rhs_dense_flag, zero_i8);
            let _constraints_dense_ok = builder.ins().band(lhs_dense_ok, rhs_dense_ok);
            let lhs_len = builder.ins().load(
                I64,
                m,
                lhs_constraints_obj,
                _layout.object_dense_elements_off + _layout.vec_len_off,
            );
            let rhs_len = builder.ins().load(
                I64,
                m,
                rhs_constraints_obj,
                _layout.object_dense_elements_off + _layout.vec_len_off,
            );
            let _constraints_len_eq = builder.ins().icmp(IntCC::Equal, lhs_len, rhs_len);
            if aria_generated_constraints_element_string_comparison_enabled() {
                let lhs_data = builder.ins().load(
                    I64,
                    m,
                    lhs_constraints_obj,
                    _layout.object_dense_elements_off + _layout.vec_ptr_off,
                );
                let rhs_data = builder.ins().load(
                    I64,
                    m,
                    rhs_constraints_obj,
                    _layout.object_dense_elements_off + _layout.vec_ptr_off,
                );
                let lhs_data_nonzero = builder.ins().icmp(IntCC::NotEqual, lhs_data, zero);
                let rhs_data_nonzero = builder.ins().icmp(IntCC::NotEqual, rhs_data, zero);
                let _constraints_dense_storage_ready =
                    builder.ins().band(lhs_data_nonzero, rhs_data_nonzero);
                if aria_generated_constraints_element_value_dereference_enabled() {
                    let elem_blk = builder.create_block();
                    let cont_blk = builder.create_block();
                    let lhs_nonempty =
                        builder
                            .ins()
                            .icmp(IntCC::UnsignedGreaterThan, lhs_len, zero);
                    let rhs_nonempty =
                        builder
                            .ins()
                            .icmp(IntCC::UnsignedGreaterThan, rhs_len, zero);
                    let both_nonempty = builder.ins().band(lhs_nonempty, rhs_nonempty);
                    builder
                        .ins()
                        .brif(both_nonempty, elem_blk, &[], cont_blk, &[]);

                    builder.switch_to_block(elem_blk);
                    builder.seal_block(elem_blk);
                    let lhs_elem_tag = builder.ins().load(I8, m, lhs_data, 0);
                    let rhs_elem_tag = builder.ins().load(I8, m, rhs_data, 0);
                    let lhs_elem_payload =
                        builder
                            .ins()
                            .load(I64, m, lhs_data, _layout.value_payload_off);
                    let rhs_elem_payload =
                        builder
                            .ins()
                            .load(I64, m, rhs_data, _layout.value_payload_off);
                    let lhs_elem_is_string =
                        builder.ins().icmp(IntCC::Equal, lhs_elem_tag, string_tag);
                    let rhs_elem_is_string =
                        builder.ins().icmp(IntCC::Equal, rhs_elem_tag, string_tag);
                    let _constraints_first_element_string_pair =
                        builder.ins().band(lhs_elem_is_string, rhs_elem_is_string);
                    if aria_generated_constraints_element_string_payload_comparison_enabled() {
                        let first_payload_eq =
                            builder
                                .ins()
                                .icmp(IntCC::Equal, lhs_elem_payload, rhs_elem_payload);
                        let _constraints_first_element_payload_string_eq = builder
                            .ins()
                            .band(_constraints_first_element_string_pair, first_payload_eq);
                        if aria_generated_constraints_element_string_content_comparison_enabled() {
                            if let Some(helper) = aria_string_content_eq_ref {
                                let call = builder
                                    .ins()
                                    .call(helper, &[lhs_elem_payload, rhs_elem_payload]);
                                let _constraints_first_element_content_eq =
                                    builder.inst_results(call)[0];
                            }
                        }
                    }
                    builder.ins().jump(cont_blk, &[]);

                    builder.switch_to_block(cont_blk);
                    builder.seal_block(cont_blk);
                }
            }
        }
    }
}
