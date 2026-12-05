use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F64, I32, I64};
use cranelift_codegen::ir::{FuncRef, InstBuilder, MemFlags, Value as ClValue};
use cranelift_frontend::{FunctionBuilder, Variable};

use super::deopt_lowering::emit_deopt_if;
use super::{DirectCallLeaf, IcSiteDescriptor, IcSiteKind, ParsedOp};

pub(super) struct IndexedReadRepresentationFact {
    pub(super) value: ClValue,
    pub(super) representation: ClValue,
    pub(super) obj_addr: ClValue,
    pub(super) elem_addr: ClValue,
}

pub(super) fn emit_inline_ic_heap_base_load(builder: &mut FunctionBuilder) -> ClValue {
    let m = MemFlags::trusted();
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    builder.ins().load(I64, m, hb_addr, 0)
}

pub(super) fn emit_poly_inline_ic_lane_load(
    builder: &mut FunctionBuilder,
    site_id: crate::stub_aarch64::ICSiteId,
    lane: usize,
) -> (ClValue, ClValue) {
    let m = MemFlags::trusted();
    let cell = (site_id as usize) * crate::deopt::POLY_INLINE_IC_MAX_SHAPES + lane;
    let shape_addr = builder.ins().iconst(
        I64,
        (crate::deopt::poly_inline_ic_shape_base_addr() + cell * 8) as i64,
    );
    let slot_addr = builder.ins().iconst(
        I64,
        (crate::deopt::poly_inline_ic_slot_base_addr() + cell * 4) as i64,
    );
    let shape = builder.ins().load(I64, m, shape_addr, 0);
    let slot32 = builder
        .ins()
        .load(cranelift_codegen::ir::types::I32, m, slot_addr, 0);
    let slot = builder.ins().uextend(I64, slot32);
    (shape, slot)
}

pub(super) fn emit_poly_indexed_slot_table_load(
    builder: &mut FunctionBuilder,
    site_id: crate::stub_aarch64::ICSiteId,
) -> (ClValue, ClValue) {
    let m = MemFlags::trusted();
    let site = site_id as usize;
    let len_addr = builder.ins().iconst(
        I64,
        (crate::deopt::poly_indexed_slot_len_base_addr() + site * 4) as i64,
    );
    let len32 = builder
        .ins()
        .load(cranelift_codegen::ir::types::I32, m, len_addr, 0);
    let len = builder.ins().uextend(I64, len32);
    let slot_ptr_addr = builder.ins().iconst(
        I64,
        (crate::deopt::poly_indexed_slot_ptr_base_addr() + site * 8) as i64,
    );
    let slot_base = builder.ins().load(I64, m, slot_ptr_addr, 0);
    (len, slot_base)
}

pub(super) fn init_proved_poly_index_var(builder: &mut FunctionBuilder, var: Variable) {
    builder.declare_var(var, I64);
    let zero = builder.ins().iconst(I64, 0);
    builder.def_var(var, zero);
}

pub(super) fn allocate_ic_sites(
    parsed: &[(usize, ParsedOp)],
    lejit_stub: bool,
) -> (Vec<crate::stub_aarch64::ICSiteId>, Vec<IcSiteDescriptor>) {
    let ic_site_ids: Vec<crate::stub_aarch64::ICSiteId> = if lejit_stub {
        parsed
            .iter()
            .filter(|(_, op)| {
                matches!(
                    op,
                    ParsedOp::GetPropOnObject(_) | ParsedOp::SetPropOnObject(_)
                ) || matches!(
                    op,
                    ParsedOp::CallDirectLeaf {
                        leaf: DirectCallLeaf::Arg0PropAddConst { .. },
                        ..
                    }
                )
            })
            .map(|_| crate::stub_aarch64::alloc_ic_site())
            .collect()
    } else {
        Vec::new()
    };
    let ic_site_descriptors: Vec<IcSiteDescriptor> = if lejit_stub {
        parsed
            .iter()
            .enumerate()
            .filter_map(|(parse_index, (pc, op))| match op {
                ParsedOp::GetPropOnObject(prop_idx) => {
                    Some((parse_index, *pc, IcSiteKind::GetPropOnObject, *prop_idx))
                }
                ParsedOp::SetPropOnObject(prop_idx) => {
                    Some((parse_index, *pc, IcSiteKind::SetPropOnObject, *prop_idx))
                }
                ParsedOp::CallDirectLeaf {
                    leaf: DirectCallLeaf::Arg0PropAddConst { prop_idx, .. },
                    ..
                } => Some((parse_index, *pc, IcSiteKind::GetPropOnObject, *prop_idx)),
                _ => None,
            })
            .zip(ic_site_ids.iter().copied())
            .map(
                |((parse_index, pc, kind, prop_idx), site_id)| IcSiteDescriptor {
                    site_id,
                    parse_index,
                    pc,
                    kind,
                    prop_idx,
                },
            )
            .collect()
    } else {
        Vec::new()
    };

    (ic_site_ids, ic_site_descriptors)
}

pub(super) fn emit_inline_getprop_ic(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    prop_v: ClValue,
    site_id: crate::stub_aarch64::ICSiteId,
    gpref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();

    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);

    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let shape = builder
        .ins()
        .load(I64, m, obj_addr, layout.object_shape_off);

    let cs_addr = builder.ins().iconst(
        I64,
        (crate::deopt::inline_ic_shape_base_addr() + (site_id as usize) * 8) as i64,
    );
    let cached_shape = builder.ins().load(I64, m, cs_addr, 0);
    let csl_addr = builder.ins().iconst(
        I64,
        (crate::deopt::inline_ic_slot_base_addr() + (site_id as usize) * 4) as i64,
    );
    let cached_slot32 = builder
        .ins()
        .load(cranelift_codegen::ir::types::I32, m, csl_addr, 0);
    let cached_slot = builder.ins().uextend(I64, cached_slot32);
    let zero = builder.ins().iconst(I64, 0);
    let nonzero = builder.ins().icmp(IntCC::NotEqual, cached_shape, zero);
    let shape_eq = builder.ins().icmp(IntCC::Equal, shape, cached_shape);
    let guard = builder.ins().band(nonzero, shape_eq);

    let load_blk = builder.create_block();
    let mono_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let num_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(load_blk, I64);
    builder.append_block_param(cont_blk, F64);

    let poly_count_addr = builder.ins().iconst(
        I64,
        (crate::deopt::poly_inline_ic_count_base_addr() + (site_id as usize) * 4) as i64,
    );
    let poly_count = builder
        .ins()
        .load(cranelift_codegen::ir::types::I32, m, poly_count_addr, 0);
    let zero32 = builder.ins().iconst(cranelift_codegen::ir::types::I32, 0);
    let has_poly = builder.ins().icmp(IntCC::NotEqual, poly_count, zero32);
    let first_poly_blk = builder.create_block();
    builder
        .ins()
        .brif(has_poly, first_poly_blk, &[], mono_blk, &[]);

    let mut next_poly_blk = first_poly_blk;
    for lane in 0..crate::deopt::POLY_INLINE_IC_MAX_SHAPES {
        builder.switch_to_block(next_poly_blk);
        builder.seal_block(next_poly_blk);
        let miss_blk = if lane + 1 == crate::deopt::POLY_INLINE_IC_MAX_SHAPES {
            slow_blk
        } else {
            builder.create_block()
        };
        let lane_count = builder
            .ins()
            .iconst(cranelift_codegen::ir::types::I32, lane as i64);
        let has_lane = builder
            .ins()
            .icmp(IntCC::UnsignedGreaterThan, poly_count, lane_count);
        let cell = (site_id as usize) * crate::deopt::POLY_INLINE_IC_MAX_SHAPES + lane;
        let shape_addr = builder.ins().iconst(
            I64,
            (crate::deopt::poly_inline_ic_shape_base_addr() + cell * 8) as i64,
        );
        let poly_shape = builder.ins().load(I64, m, shape_addr, 0);
        let poly_nonzero = builder.ins().icmp(IntCC::NotEqual, poly_shape, zero);
        let poly_shape_eq = builder.ins().icmp(IntCC::Equal, shape, poly_shape);
        let lane_guard = builder.ins().band(has_lane, poly_nonzero);
        let lane_guard = builder.ins().band(lane_guard, poly_shape_eq);
        let slot_addr = builder.ins().iconst(
            I64,
            (crate::deopt::poly_inline_ic_slot_base_addr() + cell * 4) as i64,
        );
        let poly_slot32 = builder
            .ins()
            .load(cranelift_codegen::ir::types::I32, m, slot_addr, 0);
        let poly_slot = builder.ins().uextend(I64, poly_slot32);
        builder
            .ins()
            .brif(lane_guard, load_blk, &[poly_slot], miss_blk, &[]);
        next_poly_blk = miss_blk;
    }

    builder.switch_to_block(mono_blk);
    builder.seal_block(mono_blk);
    builder
        .ins()
        .brif(guard, load_blk, &[cached_slot], slow_blk, &[]);

    builder.switch_to_block(load_blk);
    builder.seal_block(load_blk);
    let slot = builder.block_params(load_blk)[0];
    let vals = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_shape_values_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(slot, vsize);
    let elem_addr = builder.ins().iadd(vals, elem_off);
    let tag = builder
        .ins()
        .load(cranelift_codegen::ir::types::I8, m, elem_addr, 0);
    let tag64 = builder.ins().uextend(I64, tag);
    let numtag = builder.ins().iconst(I64, layout.value_tag_number as i64);
    let is_num = builder.ins().icmp(IntCC::Equal, tag64, numtag);
    builder.ins().brif(is_num, num_blk, &[], slow_blk, &[]);

    builder.switch_to_block(num_blk);
    builder.seal_block(num_blk);
    let val = builder
        .ins()
        .load(F64, m, elem_addr, layout.value_number_payload_off);
    builder.ins().jump(cont_blk, &[val]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let site_v = builder.ins().iconst(I64, site_id as i64);
    let call_inst = builder.ins().call(gpref, &[site_v, receiver, prop_v]);
    let r_i64 = builder.inst_results(call_inst)[0];
    let r_f64 = builder.ins().fcvt_from_sint(F64, r_i64);
    builder.ins().jump(cont_blk, &[r_f64]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_object_bool_flag_direct_truthy(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    prop_v: ClValue,
    slot_lane: usize,
    gpref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let live_shape = builder
        .ins()
        .load(I64, m, obj_addr, layout.object_shape_off);

    let expected_addr = builder.ins().iconst(
        I64,
        crate::deopt::object_bool_flag_expected_shape_bits_addr() as i64,
    );
    let expected_shape = builder.ins().load(I64, m, expected_addr, 0);
    let zero = builder.ins().iconst(I64, 0);
    let published = builder.ins().icmp(IntCC::NotEqual, expected_shape, zero);
    let shape_eq = builder.ins().icmp(IntCC::Equal, live_shape, expected_shape);
    let shape_guard = builder.ins().band(published, shape_eq);
    let slot_addr = builder.ins().iconst(
        I64,
        crate::deopt::entry_this_bool_slot_addr(slot_lane) as i64,
    );
    let slot32 = builder
        .ins()
        .load(cranelift_codegen::ir::types::I32, m, slot_addr, 0);
    let slot_const = builder.ins().uextend(I64, slot32);
    let unpublished = builder.ins().iconst(I64, u32::MAX as i64);
    let slot_published = builder.ins().icmp(IntCC::NotEqual, slot_const, unpublished);
    let slot_guard = builder.ins().band(shape_guard, slot_published);

    let len_blk = builder.create_block();
    let load_blk = builder.create_block();
    let bool_blk = builder.create_block();
    let true_blk = builder.create_block();
    let false_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    builder.ins().brif(slot_guard, len_blk, &[], slow_blk, &[]);

    builder.switch_to_block(len_blk);
    builder.seal_block(len_blk);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_shape_values_off + layout.vec_len_off,
    );
    let in_bounds = builder
        .ins()
        .icmp(IntCC::UnsignedGreaterThan, len, slot_const);
    builder.ins().brif(in_bounds, load_blk, &[], slow_blk, &[]);

    builder.switch_to_block(load_blk);
    builder.seal_block(load_blk);
    let vals = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_shape_values_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(slot_const, vsize);
    let elem_addr = builder.ins().iadd(vals, elem_off);
    let tag = builder
        .ins()
        .load(cranelift_codegen::ir::types::I8, m, elem_addr, 0);
    let tag64 = builder.ins().uextend(I64, tag);
    let booltag = builder.ins().iconst(I64, layout.value_tag_boolean as i64);
    let is_bool = builder.ins().icmp(IntCC::Equal, tag64, booltag);
    builder.ins().brif(is_bool, bool_blk, &[], slow_blk, &[]);

    builder.switch_to_block(bool_blk);
    builder.seal_block(bool_blk);
    let payload = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        elem_addr,
        layout.value_payload_off,
    );
    let payload64 = builder.ins().uextend(I64, payload);
    let truthy = builder.ins().icmp(IntCC::NotEqual, payload64, zero);
    builder.ins().brif(truthy, true_blk, &[], false_blk, &[]);

    builder.switch_to_block(true_blk);
    builder.seal_block(true_blk);
    let one = builder.ins().f64const(1.0);
    builder.ins().jump(cont_blk, &[one]);

    builder.switch_to_block(false_blk);
    builder.seal_block(false_blk);
    let none = builder.ins().f64const(0.0);
    builder.ins().jump(cont_blk, &[none]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(gpref, &[receiver, prop_v]);
    let result_f64 = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[result_f64]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_proved_poly_getprop_ic(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    prop_v: ClValue,
    site_id: crate::stub_aarch64::ICSiteId,
    lane_vars: Option<&Vec<(Variable, Variable)>>,
    elide_number_tag_check: bool,
    gpref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let shape = builder
        .ins()
        .load(I64, m, obj_addr, layout.object_shape_off);

    let load_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(load_blk, I64);
    builder.append_block_param(cont_blk, F64);

    let zero = builder.ins().iconst(I64, 0);
    let mut next_blk = builder.create_block();
    builder.ins().jump(next_blk, &[]);
    for lane in 0..crate::deopt::POLY_INLINE_IC_MAX_SHAPES {
        builder.switch_to_block(next_blk);
        builder.seal_block(next_blk);
        let miss_blk = if lane + 1 == crate::deopt::POLY_INLINE_IC_MAX_SHAPES {
            slow_blk
        } else {
            builder.create_block()
        };
        let cell = (site_id as usize) * crate::deopt::POLY_INLINE_IC_MAX_SHAPES + lane;
        let poly_shape = lane_vars
            .and_then(|vars| vars.get(lane))
            .map(|(shape_var, _)| builder.use_var(*shape_var))
            .unwrap_or_else(|| {
                let shape_addr = builder.ins().iconst(
                    I64,
                    (crate::deopt::poly_inline_ic_shape_base_addr() + cell * 8) as i64,
                );
                builder.ins().load(I64, m, shape_addr, 0)
            });
        let poly_nonzero = builder.ins().icmp(IntCC::NotEqual, poly_shape, zero);
        let poly_shape_eq = builder.ins().icmp(IntCC::Equal, shape, poly_shape);
        let lane_guard = builder.ins().band(poly_nonzero, poly_shape_eq);
        let poly_slot = lane_vars
            .and_then(|vars| vars.get(lane))
            .map(|(_, slot_var)| builder.use_var(*slot_var))
            .unwrap_or_else(|| {
                let slot_addr = builder.ins().iconst(
                    I64,
                    (crate::deopt::poly_inline_ic_slot_base_addr() + cell * 4) as i64,
                );
                let poly_slot32 =
                    builder
                        .ins()
                        .load(cranelift_codegen::ir::types::I32, m, slot_addr, 0);
                builder.ins().uextend(I64, poly_slot32)
            });
        builder
            .ins()
            .brif(lane_guard, load_blk, &[poly_slot], miss_blk, &[]);
        next_blk = miss_blk;
    }

    builder.switch_to_block(load_blk);
    builder.seal_block(load_blk);
    let slot = builder.block_params(load_blk)[0];
    let vals = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_shape_values_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(slot, vsize);
    let elem_addr = builder.ins().iadd(vals, elem_off);
    if elide_number_tag_check {
        let val = builder
            .ins()
            .load(F64, m, elem_addr, layout.value_number_payload_off);
        builder.ins().jump(cont_blk, &[val]);
    } else {
        let num_blk = builder.create_block();
        let tag = builder
            .ins()
            .load(cranelift_codegen::ir::types::I8, m, elem_addr, 0);
        let tag64 = builder.ins().uextend(I64, tag);
        let numtag = builder.ins().iconst(I64, layout.value_tag_number as i64);
        let is_num = builder.ins().icmp(IntCC::Equal, tag64, numtag);
        builder.ins().brif(is_num, num_blk, &[], slow_blk, &[]);

        builder.switch_to_block(num_blk);
        builder.seal_block(num_blk);
        let val = builder
            .ins()
            .load(F64, m, elem_addr, layout.value_number_payload_off);
        builder.ins().jump(cont_blk, &[val]);
    }

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let site_v = builder.ins().iconst(I64, site_id as i64);
    let call_inst = builder.ins().call(gpref, &[site_v, receiver, prop_v]);
    let r_i64 = builder.inst_results(call_inst)[0];
    let r_f64 = builder.ins().fcvt_from_sint(F64, r_i64);
    builder.ins().jump(cont_blk, &[r_f64]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_proved_poly_indexed_getprop_ic(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    prop_v: ClValue,
    index: ClValue,
    site_id: crate::stub_aarch64::ICSiteId,
    indexed_table_vars: Option<(Variable, Variable)>,
    heap_base_var: Option<Variable>,
    gpref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let site = site_id as usize;
    let len = indexed_table_vars
        .map(|(len_var, _)| builder.use_var(len_var))
        .unwrap_or_else(|| {
            let len_addr = builder.ins().iconst(
                I64,
                (crate::deopt::poly_indexed_slot_len_base_addr() + site * 4) as i64,
            );
            let len32 = builder
                .ins()
                .load(cranelift_codegen::ir::types::I32, m, len_addr, 0);
            builder.ins().uextend(I64, len32)
        });
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index, len);
    builder.ins().brif(in_bounds, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let slot_base = indexed_table_vars
        .map(|(_, slot_base_var)| builder.use_var(slot_base_var))
        .unwrap_or_else(|| {
            let slot_ptr_addr = builder.ins().iconst(
                I64,
                (crate::deopt::poly_indexed_slot_ptr_base_addr() + site * 8) as i64,
            );
            builder.ins().load(I64, m, slot_ptr_addr, 0)
        });
    let four = builder.ins().iconst(I64, 4);
    let slot_off = builder.ins().imul(index, four);
    let slot_addr = builder.ins().iadd(slot_base, slot_off);
    let slot32 = builder
        .ins()
        .load(cranelift_codegen::ir::types::I32, m, slot_addr, 0);
    let invalid = builder.ins().iconst(I32, u32::MAX as i64);
    let slot_ok = builder.ins().icmp(IntCC::NotEqual, slot32, invalid);
    let load_blk = builder.create_block();
    builder.ins().brif(slot_ok, load_blk, &[], slow_blk, &[]);

    builder.switch_to_block(load_blk);
    builder.seal_block(load_blk);
    let slot = builder.ins().uextend(I64, slot32);
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let heap_base = heap_base_var
        .map(|var| builder.use_var(var))
        .unwrap_or_else(|| {
            let hb_addr = builder
                .ins()
                .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
            builder.ins().load(I64, m, hb_addr, 0)
        });
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let vals = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_shape_values_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(slot, vsize);
    let elem_addr = builder.ins().iadd(vals, elem_off);
    let val = builder
        .ins()
        .load(F64, m, elem_addr, layout.value_number_payload_off);
    builder.ins().jump(cont_blk, &[val]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let site_v = builder.ins().iconst(I64, site_id as i64);
    let call_inst = builder.ins().call(gpref, &[site_v, receiver, prop_v]);
    let r_i64 = builder.inst_results(call_inst)[0];
    let r_f64 = builder.ins().fcvt_from_sint(F64, r_i64);
    builder.ins().jump(cont_blk, &[r_f64]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_inline_getindex_ic(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    index_i64: ClValue,
    giref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let zero = builder.ins().iconst(I64, 0);

    let packed_blk = builder.create_block();
    let dense_chk_blk = builder.create_block();
    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let num_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let packed_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let is_packed = builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero);
    let plen = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let p_in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, plen);
    let p_guard = builder.ins().band(is_packed, p_in_bounds);
    builder
        .ins()
        .brif(p_guard, packed_blk, &[], dense_chk_blk, &[]);

    builder.switch_to_block(packed_blk);
    builder.seal_block(packed_blk);
    let pdata = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let eight = builder.ins().iconst(I64, 8);
    let p_elem_off = builder.ins().imul(index_i64, eight);
    let p_elem_addr = builder.ins().iadd(pdata, p_elem_off);
    let pval = builder.ins().load(F64, m, p_elem_addr, 0);
    builder.ins().jump(cont_blk, &[pval]);

    builder.switch_to_block(dense_chk_blk);
    builder.seal_block(dense_chk_blk);

    let dense_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_dense_off,
    );
    let dense_flag64 = builder.ins().uextend(I64, dense_flag);
    let is_dense = builder.ins().icmp(IntCC::NotEqual, dense_flag64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_len_off,
    );
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, len);
    let guard = builder.ins().band(is_dense, in_bounds);
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(index_i64, vsize);
    let elem_addr = builder.ins().iadd(data, elem_off);
    let tag = builder
        .ins()
        .load(cranelift_codegen::ir::types::I8, m, elem_addr, 0);
    let tag64 = builder.ins().uextend(I64, tag);
    let numtag = builder.ins().iconst(I64, layout.value_tag_number as i64);
    let is_num = builder.ins().icmp(IntCC::Equal, tag64, numtag);
    builder.ins().brif(is_num, num_blk, &[], slow_blk, &[]);

    builder.switch_to_block(num_blk);
    builder.seal_block(num_blk);
    let val = builder
        .ins()
        .load(F64, m, elem_addr, layout.value_number_payload_off);
    builder.ins().jump(cont_blk, &[val]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(giref, &[receiver, index_i64]);
    let r_f64 = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[r_f64]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_inline_getindex_ic_with_representation_fact(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    index_i64: ClValue,
    giref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> IndexedReadRepresentationFact {
    let m = MemFlags::trusted();
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let zero = builder.ins().iconst(I64, 0);

    let packed_blk = builder.create_block();
    let dense_chk_blk = builder.create_block();
    let dense_load_blk = builder.create_block();
    let dense_num_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);
    builder.append_block_param(cont_blk, I64);
    builder.append_block_param(cont_blk, I64);

    let packed_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let is_packed = builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero);
    let plen = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let p_in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, plen);
    let p_guard = builder.ins().band(is_packed, p_in_bounds);
    builder
        .ins()
        .brif(p_guard, packed_blk, &[], dense_chk_blk, &[]);

    builder.switch_to_block(packed_blk);
    builder.seal_block(packed_blk);
    let pdata = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let eight = builder.ins().iconst(I64, 8);
    let p_elem_off = builder.ins().imul(index_i64, eight);
    let p_elem_addr = builder.ins().iadd(pdata, p_elem_off);
    let pval = builder.ins().load(F64, m, p_elem_addr, 0);
    let packed_repr = builder.ins().iconst(I64, 1);
    builder
        .ins()
        .jump(cont_blk, &[pval, packed_repr, p_elem_addr]);

    builder.switch_to_block(dense_chk_blk);
    builder.seal_block(dense_chk_blk);
    let dense_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_dense_off,
    );
    let dense_flag64 = builder.ins().uextend(I64, dense_flag);
    let is_dense = builder.ins().icmp(IntCC::NotEqual, dense_flag64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_len_off,
    );
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, len);
    let d_guard = builder.ins().band(is_dense, in_bounds);
    builder
        .ins()
        .brif(d_guard, dense_load_blk, &[], slow_blk, &[]);

    builder.switch_to_block(dense_load_blk);
    builder.seal_block(dense_load_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(index_i64, vsize);
    let elem_addr = builder.ins().iadd(data, elem_off);
    let tag = builder
        .ins()
        .load(cranelift_codegen::ir::types::I8, m, elem_addr, 0);
    let tag64 = builder.ins().uextend(I64, tag);
    let numtag = builder.ins().iconst(I64, layout.value_tag_number as i64);
    let is_num = builder.ins().icmp(IntCC::Equal, tag64, numtag);
    builder
        .ins()
        .brif(is_num, dense_num_blk, &[], slow_blk, &[]);

    builder.switch_to_block(dense_num_blk);
    builder.seal_block(dense_num_blk);
    let val = builder
        .ins()
        .load(F64, m, elem_addr, layout.value_number_payload_off);
    let dense_repr = builder.ins().iconst(I64, 2);
    builder.ins().jump(cont_blk, &[val, dense_repr, elem_addr]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(giref, &[receiver, index_i64]);
    let r_f64 = builder.inst_results(call_inst)[0];
    let slow_repr = builder.ins().iconst(I64, 0);
    let zero_addr = builder.ins().iconst(I64, 0);
    builder.ins().jump(cont_blk, &[r_f64, slow_repr, zero_addr]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    IndexedReadRepresentationFact {
        value: builder.block_params(cont_blk)[0],
        representation: builder.block_params(cont_blk)[1],
        obj_addr,
        elem_addr: builder.block_params(cont_blk)[2],
    }
}

pub(super) fn emit_inline_getindex_obj_ic(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    index_i64: ClValue,
    giref: FuncRef,
    deopt_giref: Option<FuncRef>,
    deopt_site_id: Option<i64>,
    deopt_frame_base: Option<ClValue>,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let zero = builder.ins().iconst(I64, 0);

    let fast_blk = builder.create_block();
    let obj_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, I64);

    let dense_flag = builder.ins().load(
        cranelift_codegen::ir::types::I8,
        m,
        obj_addr,
        layout.object_array_dense_off,
    );
    let dense_flag64 = builder.ins().uextend(I64, dense_flag);
    let is_dense = builder.ins().icmp(IntCC::NotEqual, dense_flag64, zero);
    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_len_off,
    );
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, len);
    let guard = builder.ins().band(is_dense, in_bounds);
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(index_i64, vsize);
    let elem_addr = builder.ins().iadd(data, elem_off);
    let tag = builder
        .ins()
        .load(cranelift_codegen::ir::types::I8, m, elem_addr, 0);
    let tag64 = builder.ins().uextend(I64, tag);
    let objtag = builder.ins().iconst(I64, layout.value_tag_object as i64);
    let is_obj = builder.ins().icmp(IntCC::Equal, tag64, objtag);
    builder.ins().brif(is_obj, obj_blk, &[], slow_blk, &[]);

    builder.switch_to_block(obj_blk);
    builder.seal_block(obj_blk);
    let obj_bits = builder
        .ins()
        .load(I64, m, elem_addr, layout.value_number_payload_off);
    builder.ins().jump(cont_blk, &[obj_bits]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = if let (Some(deopt_ref), Some(site_id), Some(frame_base)) =
        (deopt_giref, deopt_site_id, deopt_frame_base)
    {
        let site_v = builder.ins().iconst(I64, site_id);
        builder
            .ins()
            .call(deopt_ref, &[receiver, index_i64, site_v, frame_base])
    } else {
        builder.ins().call(giref, &[receiver, index_i64])
    };
    let r_obj = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[r_obj]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_proved_poly_receiver_getindex_obj_ic(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    index_i64: ClValue,
    site_id: crate::stub_aarch64::ICSiteId,
    indexed_len_var: Option<Variable>,
    heap_base_var: Option<Variable>,
    giref: FuncRef,
    deopt_giref: Option<FuncRef>,
    deopt_site_id: Option<i64>,
    deopt_frame_base: Option<ClValue>,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let m = MemFlags::trusted();
    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, I64);

    let site = site_id as usize;
    let len = indexed_len_var
        .map(|len_var| builder.use_var(len_var))
        .unwrap_or_else(|| {
            let len_addr = builder.ins().iconst(
                I64,
                (crate::deopt::poly_indexed_slot_len_base_addr() + site * 4) as i64,
            );
            let len32 = builder
                .ins()
                .load(cranelift_codegen::ir::types::I32, m, len_addr, 0);
            builder.ins().uextend(I64, len32)
        });
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, len);
    builder.ins().brif(in_bounds, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let heap_base = heap_base_var
        .map(|var| builder.use_var(var))
        .unwrap_or_else(|| {
            let hb_addr = builder
                .ins()
                .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
            builder.ins().load(I64, m, hb_addr, 0)
        });
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    let obj0 = builder.ins().iadd(heap_base, scaled);
    let obj_addr = builder.ins().iadd_imm(obj0, layout.slot_payload_off as i64);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_elements_off + layout.vec_ptr_off,
    );
    let vsize = builder.ins().iconst(I64, layout.value_size as i64);
    let elem_off = builder.ins().imul(index_i64, vsize);
    let elem_addr = builder.ins().iadd(data, elem_off);
    let obj_bits = builder
        .ins()
        .load(I64, m, elem_addr, layout.value_number_payload_off);
    builder.ins().jump(cont_blk, &[obj_bits]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = if let (Some(deopt_ref), Some(site_id), Some(frame_base)) =
        (deopt_giref, deopt_site_id, deopt_frame_base)
    {
        let site_v = builder.ins().iconst(I64, site_id);
        builder
            .ins()
            .call(deopt_ref, &[receiver, index_i64, site_v, frame_base])
    } else {
        builder.ins().call(giref, &[receiver, index_i64])
    };
    let r_obj = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[r_obj]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_packed_getindex_elided(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    index_i64: ClValue,
    giref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    crate::stub_aarch64::emit_packed_array_read_probe(builder, receiver, index_i64, giref, layout)
}

pub(super) fn emit_packed_getindex_helper_probe(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    index_i64: ClValue,
    giref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    crate::stub_aarch64::emit_packed_array_read_probe(builder, receiver, index_i64, giref, layout)
}

pub(super) fn emit_string_length_mod_or_fallback(
    builder: &mut FunctionBuilder,
    lhs_f64: ClValue,
    rhs_f64: ClValue,
    len: ClValue,
    fallback_ref: FuncRef,
) -> ClValue {
    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let lhs_i64 = builder.ins().fcvt_to_sint_sat(I64, lhs_f64);
    let lhs_roundtrip = builder.ins().fcvt_from_sint(F64, lhs_i64);
    let lhs_integer = builder.ins().fcmp(FloatCC::Equal, lhs_roundtrip, lhs_f64);
    let zero_i64 = builder.ins().iconst(I64, 0);
    let lhs_non_negative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, lhs_i64, zero_i64);
    let len_positive = builder.ins().icmp(IntCC::SignedGreaterThan, len, zero_i64);
    let lhs_ok = builder.ins().band(lhs_integer, lhs_non_negative);
    let guard = builder.ins().band(lhs_ok, len_positive);
    builder.ins().brif(guard, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let rem = builder.ins().urem(lhs_i64, len);
    let rem_f64 = builder.ins().fcvt_from_uint(F64, rem);
    builder.ins().jump(cont_blk, &[rem_f64]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(fallback_ref, &[lhs_f64, rhs_f64]);
    let fallback = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[fallback]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub(super) fn emit_array_length_mod_or_fallback(
    builder: &mut FunctionBuilder,
    lhs_f64: ClValue,
    rhs_f64: ClValue,
    len: ClValue,
    fallback_ref: FuncRef,
) -> ClValue {
    emit_string_length_mod_or_fallback(builder, lhs_f64, rhs_f64, len, fallback_ref)
}

pub(super) fn emit_proved_array_length_mod_i64_or_deopt(
    builder: &mut FunctionBuilder,
    lhs_i64: ClValue,
    site_id: crate::stub_aarch64::ICSiteId,
    indexed_len_var: Option<Variable>,
    trip_ref: FuncRef,
    pc: usize,
    deopt_sites: &mut crate::deopt::DeoptSiteTable,
) -> ClValue {
    let m = MemFlags::trusted();
    let zero = builder.ins().iconst(I64, 0);
    let negative = builder.ins().icmp(IntCC::SignedLessThan, lhs_i64, zero);
    let lhs = emit_deopt_if(builder, negative, lhs_i64, trip_ref, pc, &[], deopt_sites);

    let site = site_id as usize;
    let len = indexed_len_var
        .map(|len_var| builder.use_var(len_var))
        .unwrap_or_else(|| {
            let len_addr = builder.ins().iconst(
                I64,
                (crate::deopt::poly_indexed_slot_len_base_addr() + site * 4) as i64,
            );
            let len32 = builder
                .ins()
                .load(cranelift_codegen::ir::types::I32, m, len_addr, 0);
            builder.ins().uextend(I64, len32)
        });
    let len_zero = builder.ins().icmp(IntCC::Equal, len, zero);
    let len = emit_deopt_if(builder, len_zero, len, trip_ref, pc, &[], deopt_sites);
    builder.ins().urem(lhs, len)
}

pub(super) fn emit_proved_array_length_mod_i64_no_deopt(
    builder: &mut FunctionBuilder,
    lhs_i64: ClValue,
    site_id: crate::stub_aarch64::ICSiteId,
    indexed_len_var: Option<Variable>,
) -> ClValue {
    let m = MemFlags::trusted();
    let site = site_id as usize;
    let len = indexed_len_var
        .map(|len_var| builder.use_var(len_var))
        .unwrap_or_else(|| {
            let len_addr = builder.ins().iconst(
                I64,
                (crate::deopt::poly_indexed_slot_len_base_addr() + site * 4) as i64,
            );
            let len32 = builder
                .ins()
                .load(cranelift_codegen::ir::types::I32, m, len_addr, 0);
            builder.ins().uextend(I64, len32)
        });
    builder.ins().urem(lhs_i64, len)
}
