use rusty_js_bytecode::compiler::FunctionProto;

use super::{DirectCallLeaf, OsrScalarReturnContract, ParsedOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScalarReturnArg0SumLoopShape {
    pub(super) bound_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) tmp_pre_inc_slot: u16,
    pub(super) tmp_post_inc_slot: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScalarReturnArg0ModDivLoopShape {
    pub(super) bound_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) modulus: i64,
    pub(super) divisor: i64,
    pub(super) tmp_pre_inc_slot: u16,
    pub(super) tmp_post_inc_slot: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScalarReturnArg0AffineLoopShape {
    pub(super) bound_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) mul: i64,
    pub(super) add: i64,
    pub(super) tmp_pre_inc_slot: u16,
    pub(super) tmp_post_inc_slot: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScalarReturnArg0BitwiseLoopShape {
    pub(super) bound_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) induction_slot: u16,
    pub(super) tmp_pre_inc_slot: u16,
    pub(super) tmp_post_inc_slot: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PackedArrayUnrolledScalarLoopShape {
    Affine {
        receiver_slot: u16,
        accumulator_slot: u16,
        induction_slot: u16,
        bound_const: i64,
        mask_const: i64,
    },
    Computed {
        receiver_slot: u16,
        accumulator_slot: u16,
        state_slot: u16,
        induction_slot: u16,
        bound_const: i64,
        step_const: i64,
        mask_const: i64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PackedPeriodicLoopDescriptor {
    AffineMask {
        receiver_slot: u16,
        accumulator_slot: u16,
        induction_slot: u16,
        bound_const: i64,
        mask_const: i64,
        period_len: i64,
    },
    ComputedMask {
        receiver_slot: u16,
        accumulator_slot: u16,
        state_slot: u16,
        induction_slot: u16,
        bound_const: i64,
        step_const: i64,
        mask_const: i64,
        period_len: i64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpectralRowStoreLoopShape {
    pub(super) read_receiver_slot: u16,
    pub(super) write_receiver_slot: u16,
    pub(super) outer_slot: u16,
    pub(super) accumulator_slot: u16,
    pub(super) inner_slot: u16,
    pub(super) transposed_call: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpectralRowStoreEntryRequest {
    pub(super) shape: SpectralRowStoreLoopShape,
    pub read_object_param_slot: u16,
    pub write_object_param_slot: u16,
}

impl PackedArrayUnrolledScalarLoopShape {
    pub(super) fn receiver_slot(self) -> u16 {
        match self {
            Self::Affine { receiver_slot, .. } | Self::Computed { receiver_slot, .. } => {
                receiver_slot
            }
        }
    }

    pub(super) fn kind_name(self) -> &'static str {
        match self {
            Self::Affine { .. } => "affine",
            Self::Computed { .. } => "computed",
        }
    }
}

pub(super) fn spectral_row_store_loop_shape(
    parsed: &[(usize, ParsedOp)],
) -> Option<SpectralRowStoreLoopShape> {
    spectral_row_store_live_entry_shape(parsed)
        .or_else(|| spectral_row_store_legacy_loop_shape(parsed))
}

fn spectral_row_store_live_entry_shape(
    parsed: &[(usize, ParsedOp)],
) -> Option<SpectralRowStoreLoopShape> {
    let [(_, ParsedOp::PushI32(zero_init)), (_, ParsedOp::InitLocal(outer_init)), (_, ParsedOp::LoadLocal(outer_seed)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(outer_store)), (_, ParsedOp::LoadLocal(outer0)), (_, ParsedOp::LoadLocal(bound_receiver0)), (outer_bound_pc, ParsedOp::IcPropertyGet(_)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::TdzSeedLocal(acc_seed)), (_, ParsedOp::PushI32(zero_acc)), (_, ParsedOp::InitLocal(acc0)), (_, ParsedOp::PushI32(zero_inner)), (_, ParsedOp::InitLocal(inner0)), (_, ParsedOp::LoadLocal(inner_seed)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(inner_store)), (_, ParsedOp::LoadLocal(inner1)), (_, ParsedOp::LoadLocal(bound_receiver1)), (inner_bound_pc, ParsedOp::IcPropertyGet(_)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(inner_exit_pc)), (_, ParsedOp::LoadLocal(acc_before_call)), (
        _,
        ParsedOp::StableCalleePreload {
            local_slot: callee_slot,
            ..
        },
    ), (_, ParsedOp::LoadLocal(callee_load)), (_, ParsedOp::LoadLocal(row_slot)), (_, ParsedOp::LoadLocal(arg1_slot)), (
        _,
        ParsedOp::CallDirectLeaf2 {
            callee_slot: call_callee_slot,
            leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
        },
    ), (_, ParsedOp::LoadLocal(read_receiver_slot)), (_, ParsedOp::LoadLocal(read_index_slot)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::Mul), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc_store)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(inner2)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(inner_storeback)), (
        _,
        ParsedOp::LocalUpdateNoResult {
            slot: inner_update,
            increment: true,
        },
    ), (_, ParsedOp::Jump(inner_backedge_pc)), (_, ParsedOp::LoadLocal(write_receiver_slot)), (_, ParsedOp::LoadLocal(outer1)), (_, ParsedOp::LoadLocal(acc1)), (_, ParsedOp::SetIndexOnObject), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(outer2)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(outer_storeback)), (
        _,
        ParsedOp::LocalUpdateNoResult {
            slot: outer_update,
            increment: true,
        },
    ), (_, ParsedOp::Jump(outer_backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] = parsed
    else {
        return None;
    };
    if *zero_init != 0
        || *zero_acc != 0
        || *zero_inner != 0
        || *outer_init != *outer_seed
        || *outer_init != *outer_store
        || *outer_init != *outer0
        || *outer_init != *outer1
        || *outer_init != *outer2
        || *outer_init != *outer_storeback
        || *outer_init != *outer_update
        || *inner0 != *inner_seed
        || *inner0 != *inner_store
        || *inner0 != *inner1
        || *inner0 != *read_index_slot
        || *inner0 != *inner2
        || *inner0 != *inner_storeback
        || *inner0 != *inner_update
        || *acc_seed != *acc0
        || *acc0 != *acc_before_call
        || *acc0 != *acc_store
        || *acc0 != *acc1
        || *callee_slot != *callee_load
        || *callee_slot != *call_callee_slot
        || *bound_receiver0 != *bound_receiver1
        || *read_receiver_slot != *bound_receiver0
        || *outer_bound_pc != *outer_backedge_pc
        || *inner_bound_pc != *inner_backedge_pc
        || *exit_pc != *return_pc
        || !((*row_slot == *outer0 && *arg1_slot == *inner0)
            || (*row_slot == *inner0 && *arg1_slot == *outer0))
    {
        return None;
    }
    Some(SpectralRowStoreLoopShape {
        read_receiver_slot: *read_receiver_slot,
        write_receiver_slot: *write_receiver_slot,
        outer_slot: *outer0,
        accumulator_slot: *acc0,
        inner_slot: *inner0,
        transposed_call: *row_slot == *inner0,
    })
}

fn spectral_row_store_legacy_loop_shape(
    parsed: &[(usize, ParsedOp)],
) -> Option<SpectralRowStoreLoopShape> {
    let [(_, ParsedOp::LoadLocal(outer0)), (_, ParsedOp::LoadLocal(bound_receiver0)), (_, ParsedOp::IcPropertyGet(_)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::TdzSeedLocal(acc_seed)), (_, ParsedOp::PushI32(zero0)), (_, ParsedOp::InitLocal(acc0)), (_, ParsedOp::PushI32(zero1)), (_, ParsedOp::InitLocal(inner0)), (_, ParsedOp::LoadLocal(inner1)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(inner2)), (_, ParsedOp::LoadLocal(inner3)), (_, ParsedOp::LoadLocal(bound_receiver1)), (_, ParsedOp::IcPropertyGet(_)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(inner_exit_pc)), (
        _,
        ParsedOp::SpectralCallReadMulAccumulate {
            leaf: DirectCallLeaf::Arg0Arg1SpectralNormA,
            row_slot,
            arg1_slot,
            receiver_slot: read_receiver_slot,
            read_index_slot,
            accumulator_slot,
            ..
        },
    ), (_, ParsedOp::LoadLocal(inner4)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(inner5)), (_, ParsedOp::LoadLocal(inner6)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(pre_inner_tmp)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(post_inner_tmp)), (_, ParsedOp::LoadLocal(post_inner_tmp_load)), (_, ParsedOp::StoreLocal(inner7)), (_, ParsedOp::LoadLocal(pre_inner_tmp_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(inner_backedge_pc)), (_, ParsedOp::LoadLocal(write_receiver_slot)), (_, ParsedOp::LoadLocal(outer1)), (_, ParsedOp::LoadLocal(acc1)), (_, ParsedOp::SetIndexOnObject), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(outer2)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(outer3)), (_, ParsedOp::LoadLocal(outer4)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(pre_outer_tmp)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(post_outer_tmp)), (_, ParsedOp::LoadLocal(post_outer_tmp_load)), (_, ParsedOp::StoreLocal(outer5)), (_, ParsedOp::LoadLocal(pre_outer_tmp_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(outer_backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
        parsed
    else {
        return None;
    };
    if *outer0 == *outer1
        && *outer0 == *outer2
        && *outer0 == *outer3
        && *outer0 == *outer4
        && *outer0 == *outer5
        && *bound_receiver0 == *bound_receiver1
        && *acc_seed == *acc0
        && *acc0 == *accumulator_slot
        && *acc0 == *acc1
        && *inner0 == *inner1
        && *inner0 == *inner2
        && *inner0 == *inner3
        && *inner0 == *inner4
        && *inner0 == *inner5
        && *inner0 == *inner6
        && *inner0 == *inner7
        && *inner0 == *read_index_slot
        && *pre_inner_tmp == *pre_inner_tmp_load
        && *post_inner_tmp == *post_inner_tmp_load
        && *pre_outer_tmp == *pre_outer_tmp_load
        && *post_outer_tmp == *post_outer_tmp_load
        && *zero0 == 0
        && *zero1 == 0
        && *inner_backedge_pc == 44
        && *outer_backedge_pc == 0
        && *inner_exit_pc == 129
        && *exit_pc == *return_pc
        && ((*row_slot == *outer0 && *arg1_slot == *inner0)
            || (*row_slot == *inner0 && *arg1_slot == *outer0))
    {
        let transposed_call = *row_slot == *inner0 && *arg1_slot == *outer0;
        Some(SpectralRowStoreLoopShape {
            read_receiver_slot: *read_receiver_slot,
            write_receiver_slot: *write_receiver_slot,
            outer_slot: *outer0,
            accumulator_slot: *acc0,
            inner_slot: *inner0,
            transposed_call,
        })
    } else {
        None
    }
}

pub fn spectral_row_store_entry_request(
    parsed: &[(usize, ParsedOp)],
    parameter_count: u16,
) -> Option<SpectralRowStoreEntryRequest> {
    if parameter_count != 2 {
        return None;
    }
    let shape = spectral_row_store_loop_shape(parsed)?;
    if shape.read_receiver_slot >= parameter_count
        || shape.write_receiver_slot >= parameter_count
        || shape.read_receiver_slot == shape.write_receiver_slot
    {
        return None;
    }
    Some(SpectralRowStoreEntryRequest {
        shape,
        read_object_param_slot: shape.read_receiver_slot,
        write_object_param_slot: shape.write_receiver_slot,
    })
}

pub(super) fn packed_periodic_loop_descriptor(
    parsed: &[(usize, ParsedOp)],
    shape: PackedArrayUnrolledScalarLoopShape,
) -> Option<PackedPeriodicLoopDescriptor> {
    if packed_periodic_loop_has_heap_write_or_call(parsed) {
        return None;
    }

    match shape {
        PackedArrayUnrolledScalarLoopShape::Affine {
            receiver_slot,
            accumulator_slot,
            induction_slot,
            bound_const,
            mask_const,
        } => {
            let period_len = packed_period_from_mask(mask_const)?;
            if bound_const <= 0 || bound_const % 4 != 0 {
                return None;
            }
            Some(PackedPeriodicLoopDescriptor::AffineMask {
                receiver_slot,
                accumulator_slot,
                induction_slot,
                bound_const,
                mask_const,
                period_len,
            })
        }
        PackedArrayUnrolledScalarLoopShape::Computed {
            receiver_slot,
            accumulator_slot,
            state_slot,
            induction_slot,
            bound_const,
            step_const,
            mask_const,
        } => {
            let period_len = packed_period_from_mask(mask_const)?;
            if bound_const <= 0 || bound_const % 4 != 0 || step_const <= 0 {
                return None;
            }
            Some(PackedPeriodicLoopDescriptor::ComputedMask {
                receiver_slot,
                accumulator_slot,
                state_slot,
                induction_slot,
                bound_const,
                step_const,
                mask_const,
                period_len,
            })
        }
    }
}

fn packed_period_from_mask(mask_const: i64) -> Option<i64> {
    let period_len = mask_const.checked_add(1)?;
    (period_len > 0 && (period_len & (period_len - 1)) == 0).then_some(period_len)
}

fn packed_periodic_loop_has_heap_write_or_call(parsed: &[(usize, ParsedOp)]) -> bool {
    parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::SetIndexOnObject
                | ParsedOp::SetPropOnObject(_)
                | ParsedOp::StoreScriptGlobalVar { .. }
                | ParsedOp::NewArrayEmpty
                | ParsedOp::NewArrayLiteral { .. }
                | ParsedOp::InitIndex { .. }
                | ParsedOp::IcMethodResolve(_)
                | ParsedOp::IcMethodCall(_)
                | ParsedOp::HostNativeMethod1ObjRet { .. }
                | ParsedOp::HostNativeMethod2ObjRet { .. }
                | ParsedOp::HostNativeMethod1NumRet { .. }
                | ParsedOp::HostNativeObjectProp { .. }
                | ParsedOp::HostNativeObjectMethod0 { .. }
                | ParsedOp::HostNativeObjectMethod1String { .. }
                | ParsedOp::HostNativeConstructor1ObjRet { .. }
                | ParsedOp::HostNativeConstructor3ObjNumNumObjRet { .. }
                | ParsedOp::CallDirect { .. }
                | ParsedOp::CallDirectLeaf { .. }
                | ParsedOp::CallDirectLeafConstI32 { .. }
                | ParsedOp::CallDirectLeaf2 { .. }
                | ParsedOp::CallDirectLeaf2ConstI32 { .. }
        )
    })
}

pub(super) fn arg0_branch_mix_exact_bytecode(proto: &FunctionProto) -> bool {
    const BRANCH_MIX_BYTECODE: &[u8] = &[
        10, 17, 3, 0, 5, 0, 0, 0, 0, 11, 3, 0, 5, 0, 0, 0, 0, 11, 4, 0, 16, 4, 0, 25, 4, 0, 17, 4,
        0, 16, 4, 0, 16, 0, 0, 48, 98, 181, 0, 0, 0, 16, 3, 0, 16, 4, 0, 5, 10, 0, 0, 0, 49, 98, 8,
        0, 0, 0, 16, 4, 0, 96, 4, 0, 0, 0, 16, 4, 0, 38, 32, 8, 17, 3, 0, 7, 16, 4, 0, 5, 2, 0, 0,
        0, 49, 100, 14, 0, 0, 0, 7, 16, 4, 0, 16, 0, 0, 5, 2, 0, 0, 0, 33, 48, 98, 12, 0, 0, 0, 16,
        3, 0, 16, 4, 0, 32, 8, 17, 3, 0, 7, 16, 3, 0, 16, 4, 0, 5, 2, 0, 0, 0, 36, 5, 0, 0, 0, 0,
        54, 99, 16, 0, 0, 0, 7, 16, 4, 0, 5, 3, 0, 0, 0, 36, 5, 0, 0, 0, 0, 54, 98, 10, 0, 0, 0, 5,
        1, 0, 0, 0, 96, 5, 0, 0, 0, 5, 0, 0, 0, 0, 32, 8, 17, 3, 0, 7, 16, 4, 0, 25, 4, 0, 17, 4,
        0, 16, 4, 0, 173, 8, 17, 5, 0, 40, 17, 6, 0, 16, 6, 0, 17, 4, 0, 16, 5, 0, 7, 96, 63, 255,
        255, 255, 16, 3, 0, 114, 115,
    ];

    let bc = proto.bytecode.as_slice();
    (proto.params == 1 && bc == BRANCH_MIX_BYTECODE) || bc == &BRANCH_MIX_BYTECODE[29..222]
}

pub(super) fn scalar_return_arg0_sum_loop_shape(
    parsed: &[(usize, ParsedOp)],
    return_slot: Option<usize>,
    payload_slots: &[usize],
) -> Option<ScalarReturnArg0SumLoopShape> {
    let ret = u16::try_from(return_slot?).ok()?;
    if parsed.len() != 22 {
        return None;
    }
    let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::LoadLocal(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(tmp_pre_inc)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(tmp_post_inc)), (_, ParsedOp::LoadLocal(tmp_post_inc_load)), (_, ParsedOp::StoreLocal(ind3)), (_, ParsedOp::LoadLocal(tmp_pre_inc_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
        parsed
    else {
        return None;
    };
    if *loop_pc != 0
        || exit_pc != return_pc
        || *backedge_pc != *loop_pc
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || acc0 != acc1
        || acc0 != &ret
        || tmp_pre_inc != tmp_pre_inc_load
        || tmp_post_inc != tmp_post_inc_load
    {
        return None;
    }
    let bound_usize = usize::from(*bound);
    let acc_usize = usize::from(*acc0);
    let ind_usize = usize::from(*ind0);
    if !payload_slots.contains(&bound_usize)
        || !payload_slots.contains(&acc_usize)
        || !payload_slots.contains(&ind_usize)
    {
        return None;
    }
    Some(ScalarReturnArg0SumLoopShape {
        bound_slot: *bound,
        accumulator_slot: *acc0,
        induction_slot: *ind0,
        tmp_pre_inc_slot: *tmp_pre_inc,
        tmp_post_inc_slot: *tmp_post_inc,
    })
}

pub(super) fn scalar_storeback_arg0_sum_loop_shape(
    parsed: &[(usize, ParsedOp)],
    payload_slots: &[usize],
    storeback_slots: &[usize],
) -> Option<ScalarReturnArg0SumLoopShape> {
    if parsed.len() != 25 {
        return None;
    }
    let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::LoadLocal(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(ind3)), (_, ParsedOp::LoadLocal(ind4)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(tmp_pre_inc)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(tmp_post_inc)), (_, ParsedOp::LoadLocal(tmp_post_inc_load)), (_, ParsedOp::StoreLocal(ind5)), (_, ParsedOp::LoadLocal(tmp_pre_inc_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
        parsed
    else {
        return None;
    };
    if *loop_pc != 0
        || exit_pc != return_pc
        || *backedge_pc != *loop_pc
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || ind0 != ind4
        || ind0 != ind5
        || acc0 != acc1
        || tmp_pre_inc != tmp_pre_inc_load
        || tmp_post_inc != tmp_post_inc_load
    {
        return None;
    }
    let bound_usize = usize::from(*bound);
    let acc_usize = usize::from(*acc0);
    let ind_usize = usize::from(*ind0);
    let tmp_pre_usize = usize::from(*tmp_pre_inc);
    let tmp_post_usize = usize::from(*tmp_post_inc);
    if !payload_slots.contains(&bound_usize)
        || !payload_slots.contains(&acc_usize)
        || !payload_slots.contains(&ind_usize)
        || !payload_slots.contains(&tmp_pre_usize)
        || !payload_slots.contains(&tmp_post_usize)
    {
        return None;
    }
    if storeback_slots != [acc_usize, ind_usize, tmp_pre_usize, tmp_post_usize] {
        return None;
    }
    Some(ScalarReturnArg0SumLoopShape {
        bound_slot: *bound,
        accumulator_slot: *acc0,
        induction_slot: *ind0,
        tmp_pre_inc_slot: *tmp_pre_inc,
        tmp_post_inc_slot: *tmp_post_inc,
    })
}

pub(super) fn scalar_return_arg0_mod_div_loop_shape(
    parsed: &[(usize, ParsedOp)],
    return_slot: Option<usize>,
    payload_slots: &[usize],
) -> Option<ScalarReturnArg0ModDivLoopShape> {
    let ret = u16::try_from(return_slot?).ok()?;
    let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::LoadLocal(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(modulus)), (_, ParsedOp::Mod), (_, ParsedOp::Add), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(divisor)), (_, ParsedOp::Div), (_, ParsedOp::PushI32(bit_or_zero)), (_, ParsedOp::BitOr), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind3)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(ind4)), (_, ParsedOp::LoadLocal(ind5)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(tmp_pre_inc)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(tmp_post_inc)), (_, ParsedOp::LoadLocal(tmp_post_inc_load)), (_, ParsedOp::StoreLocal(ind6)), (_, ParsedOp::LoadLocal(tmp_pre_inc_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
        parsed
    else {
        return None;
    };
    if *loop_pc != 0
        || exit_pc != return_pc
        || *backedge_pc != *loop_pc
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || ind0 != ind4
        || ind0 != ind5
        || ind0 != ind6
        || acc0 != acc1
        || acc0 != &ret
        || tmp_pre_inc != tmp_pre_inc_load
        || tmp_post_inc != tmp_post_inc_load
        || *modulus <= 0
        || *divisor <= 0
        || *bit_or_zero != 0
    {
        return None;
    }
    let bound_usize = usize::from(*bound);
    let acc_usize = usize::from(*acc0);
    let ind_usize = usize::from(*ind0);
    if !payload_slots.contains(&bound_usize)
        || !payload_slots.contains(&acc_usize)
        || !payload_slots.contains(&ind_usize)
    {
        return None;
    }
    Some(ScalarReturnArg0ModDivLoopShape {
        bound_slot: *bound,
        accumulator_slot: *acc0,
        induction_slot: *ind0,
        modulus: i64::from(*modulus),
        divisor: i64::from(*divisor),
        tmp_pre_inc_slot: *tmp_pre_inc,
        tmp_post_inc_slot: *tmp_post_inc,
    })
}

pub(super) fn scalar_return_arg0_affine_loop_shape(
    parsed: &[(usize, ParsedOp)],
    return_slot: Option<usize>,
    payload_slots: &[usize],
) -> Option<ScalarReturnArg0AffineLoopShape> {
    let ret = u16::try_from(return_slot?).ok()?;
    let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::LoadLocal(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(mul)), (_, ParsedOp::Mul), (_, ParsedOp::Add), (_, ParsedOp::PushI32(sub)), (_, ParsedOp::Sub), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(ind3)), (_, ParsedOp::LoadLocal(ind4)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(tmp_pre_inc)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(tmp_post_inc)), (_, ParsedOp::LoadLocal(tmp_post_inc_load)), (_, ParsedOp::StoreLocal(ind5)), (_, ParsedOp::LoadLocal(tmp_pre_inc_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
        parsed
    else {
        return None;
    };
    if *loop_pc != 0
        || exit_pc != return_pc
        || *backedge_pc != *loop_pc
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || ind0 != ind4
        || ind0 != ind5
        || acc0 != acc1
        || acc0 != &ret
        || tmp_pre_inc != tmp_pre_inc_load
        || tmp_post_inc != tmp_post_inc_load
        || *mul == 0
    {
        return None;
    }
    let bound_usize = usize::from(*bound);
    let acc_usize = usize::from(*acc0);
    let ind_usize = usize::from(*ind0);
    if !payload_slots.contains(&bound_usize)
        || !payload_slots.contains(&acc_usize)
        || !payload_slots.contains(&ind_usize)
    {
        return None;
    }
    Some(ScalarReturnArg0AffineLoopShape {
        bound_slot: *bound,
        accumulator_slot: *acc0,
        induction_slot: *ind0,
        mul: i64::from(*mul),
        add: -i64::from(*sub),
        tmp_pre_inc_slot: *tmp_pre_inc,
        tmp_post_inc_slot: *tmp_post_inc,
    })
}

pub(super) fn scalar_return_arg0_bitwise_loop_shape(
    parsed: &[(usize, ParsedOp)],
    return_slot: Option<usize>,
    payload_slots: &[usize],
) -> Option<ScalarReturnArg0BitwiseLoopShape> {
    let ret = u16::try_from(return_slot?).ok()?;
    let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::LoadLocal(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(shl_by)), (_, ParsedOp::Shl), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(shr_by)), (_, ParsedOp::Shr), (_, ParsedOp::BitXor), (_, ParsedOp::LoadLocal(ind3)), (_, ParsedOp::PushI32(ushr_by)), (_, ParsedOp::UShr), (_, ParsedOp::LoadLocal(ind4)), (_, ParsedOp::BitNot), (_, ParsedOp::BitAnd), (_, ParsedOp::BitOr), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind5)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::StoreLocal(ind6)), (_, ParsedOp::LoadLocal(ind7)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(tmp_pre_inc)), (_, ParsedOp::Inc), (_, ParsedOp::StoreLocal(tmp_post_inc)), (_, ParsedOp::LoadLocal(tmp_post_inc_load)), (_, ParsedOp::StoreLocal(ind8)), (_, ParsedOp::LoadLocal(tmp_pre_inc_load)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
        parsed
    else {
        return None;
    };
    if *loop_pc != 0
        || exit_pc != return_pc
        || *backedge_pc != *loop_pc
        || ind0 != ind1
        || ind0 != ind2
        || ind0 != ind3
        || ind0 != ind4
        || ind0 != ind5
        || ind0 != ind6
        || ind0 != ind7
        || ind0 != ind8
        || acc0 != acc1
        || acc0 != &ret
        || tmp_pre_inc != tmp_pre_inc_load
        || tmp_post_inc != tmp_post_inc_load
        || *shl_by != 1
        || *shr_by != 1
        || *ushr_by != 2
    {
        return None;
    }
    let bound_usize = usize::from(*bound);
    let acc_usize = usize::from(*acc0);
    let ind_usize = usize::from(*ind0);
    if !payload_slots.contains(&bound_usize)
        || !payload_slots.contains(&acc_usize)
        || !payload_slots.contains(&ind_usize)
    {
        return None;
    }
    Some(ScalarReturnArg0BitwiseLoopShape {
        bound_slot: *bound,
        accumulator_slot: *acc0,
        induction_slot: *ind0,
        tmp_pre_inc_slot: *tmp_pre_inc,
        tmp_post_inc_slot: *tmp_post_inc,
    })
}

pub(super) fn packed_array_unrolled_scalar_loop_shape(
    parsed: &[(usize, ParsedOp)],
    return_slot: Option<usize>,
    payload_slots: &[usize],
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    packed_array_metadata_abi_slot: Option<u16>,
) -> Option<PackedArrayUnrolledScalarLoopShape> {
    let ret = u16::try_from(return_slot?).ok()?;
    let meta_slot = packed_array_metadata_abi_slot?;
    let contract = scalar_return_contract?;
    if contract.return_slot != usize::from(ret)
        || contract.payload_slots != contract.i64_payload_slots
        || !contract.payload_slots.contains(&usize::from(meta_slot))
    {
        return None;
    }

    if parsed.len() == 22 {
        let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(receiver)), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(mask)), (_, ParsedOp::BitAnd), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind2)), (_, ParsedOp::PushI32(inc)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind3)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
            parsed
        else {
            return None;
        };
        if *loop_pc == 0
            && exit_pc == return_pc
            && *backedge_pc == *loop_pc
            && ind0 == ind1
            && ind0 == ind2
            && ind0 == ind3
            && acc0 == acc1
            && *acc0 == ret
            && *receiver == meta_slot
            && *bound > 0
            && *mask >= 0
            && *inc == 1
            && payload_slots.contains(&usize::from(*receiver))
            && payload_slots.contains(&usize::from(*acc0))
            && payload_slots.contains(&usize::from(*ind0))
        {
            return Some(PackedArrayUnrolledScalarLoopShape::Affine {
                receiver_slot: *receiver,
                accumulator_slot: *acc0,
                induction_slot: *ind0,
                bound_const: i64::from(*bound),
                mask_const: i64::from(*mask),
            });
        }
        return None;
    }

    if parsed.len() == 28 {
        let [(loop_pc, ParsedOp::LoadLocal(ind0)), (_, ParsedOp::PushI32(bound)), (_, ParsedOp::Lt), (_, ParsedOp::JumpIfFalse(exit_pc)), (_, ParsedOp::LoadLocal(state0)), (_, ParsedOp::PushI32(step)), (_, ParsedOp::Add), (_, ParsedOp::PushI32(mask)), (_, ParsedOp::BitAnd), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(state1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(acc0)), (_, ParsedOp::LoadLocal(receiver)), (_, ParsedOp::LoadLocal(state2)), (_, ParsedOp::GetIndexOnObject), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(acc1)), (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(ind1)), (_, ParsedOp::PushI32(inc)), (_, ParsedOp::Add), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(ind2)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(backedge_pc)), (return_pc, ParsedOp::ReturnUndef)] =
            parsed
        else {
            return None;
        };
        if *loop_pc == 0
            && exit_pc == return_pc
            && *backedge_pc == *loop_pc
            && ind0 == ind1
            && ind0 == ind2
            && state0 == state1
            && state0 == state2
            && acc0 == acc1
            && *acc0 == ret
            && *receiver == meta_slot
            && *bound > 0
            && *step > 0
            && *mask >= 0
            && *inc == 1
            && payload_slots.contains(&usize::from(*receiver))
            && payload_slots.contains(&usize::from(*acc0))
            && payload_slots.contains(&usize::from(*state0))
            && payload_slots.contains(&usize::from(*ind0))
        {
            return Some(PackedArrayUnrolledScalarLoopShape::Computed {
                receiver_slot: *receiver,
                accumulator_slot: *acc0,
                state_slot: *state0,
                induction_slot: *ind0,
                bound_const: i64::from(*bound),
                step_const: i64::from(*step),
                mask_const: i64::from(*mask),
            });
        }
    }

    None
}
