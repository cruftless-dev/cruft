use super::numeric_helpers::mul_mod_period_constants;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DirectCallLeaf {
    PredicateObjObj,
    PredicateObjNum,
    PredicateNumObj,
    ConstNumber(f64),
    GuardedCapturedConstNumber {
        value: f64,
        cell_ptr: i64,
        value_bits: u64,
    },
    Arg0AddConst(f64),
    Arg0SubConst(f64),
    Arg0MulConst(f64),
    GuardedCapturedArg0AddConst {
        add: f64,
        cell_ptr: i64,
        value_bits: u64,
    },

    EntryValidatedCapturedArg0AddConst {
        add: f64,
        cell_ptr: i64,
        value_bits: u64,
    },
    GuardedCapturedArg0SubConst {
        sub: f64,
        cell_ptr: i64,
        value_bits: u64,
    },
    GuardedCapturedArg0MulConst {
        mul: f64,
        cell_ptr: i64,
        value_bits: u64,
    },
    Arg0MulAddMod {
        mul: i64,
        add: i64,
        modulus: i64,
    },
    Arg0LoopSumF64 {
        step: i64,
    },
    Arg0LoopSumAffineF64 {
        mul: i64,
        add: i64,
        step: i64,
    },
    Arg0LoopSumModDivFloorF64 {
        start: i64,
        modulus: i64,
        divisor: i64,
        step: i64,
    },
    Arg0LoopSumBitwiseMixF64 {
        step: i64,
    },
    Arg0CryptoHashMix32 {
        step: i64,
    },
    Arg0LoopBranchMixF64 {
        step: i64,
    },
    Arg0LoopSumMulMod {
        mul: i64,
        modulus: i64,
        step: i64,
    },
    Arg0LoopSumMulModF64 {
        mul: i64,
        modulus: i64,
        step: i64,
    },
    Arg0LoopReturnArg0AfterSumMulMod {
        mul: i64,
        modulus: i64,
        step: i64,
    },
    Arg0RecursiveDecAdd {
        base: i64,
        add: i64,
        step: i64,
    },
    Arg0ArrayPushPop64,
    Arg0AddArg1,
    Arg0PropAddConst {
        prop_idx: u16,
        add: f64,
    },
    Arg0PackedSumArg1,
    Arg0Arg1SpectralNormA,
    Arg0Arg1AffineDiv {
        arg0_add: f64,
        arg0_mul: f64,
        arg1_add: f64,
        arg1_mul: f64,
        denom_add: f64,
    },
    CapturedIndexedObjectMutationArg,
    CapturedLcgRatio {
        seed_cell_ptr: i64,
        mul_cell_ptr: i64,
        add_cell_ptr: i64,
        modulus_cell_ptr: i64,
        modulus_value: f64,
        seed_local_slot: Option<u16>,
    },
    CapturedAddArgStore {
        cell_ptr: i64,
    },
    CapturedAddArgStoreVoid {
        cell_ptr: i64,
    },
    CapturedAdd3ArgStoreVoid {
        cell_ptr: i64,
    },
    CapturedTypeofNumberSinkStore {
        cell_ptr: i64,
    },
    CapturedConstNumberSinkStore {
        cell_ptr: i64,
        value: f64,
    },
    CapturedBufferWriteU32BeConstOffset0SinkStore {
        cell_ptr: i64,
        receiver_payload: i64,
        value: f64,
    },
    CapturedBufferWriteU32BeConstMaskedOffsetSinkStore {
        cell_ptr: i64,
        receiver_payload: i64,
        value: f64,
        mask: i64,
        scale: i64,
    },
    CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore {
        cell_ptr: i64,
        receiver_payload: i64,
    },
    CapturedBufferWriteU32BeConstOffset0Void {
        receiver_payload: i64,
        value: f64,
    },
    CapturedBufferWriteU32BeArg0U32ConstOffset0Void {
        receiver_payload: i64,
    },
    CapturedBufferWriteU32BeConstOffset0SinkStoreRaw {
        cell_ptr: i64,
        receiver_payload: i64,
        value: f64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw {
        cell_ptr: i64,
        receiver_payload: i64,
        value: f64,
        mask: i64,
        scale: i64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw {
        cell_ptr: i64,
        receiver_payload: i64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedBufferWriteU32BeConstOffset0VoidRaw {
        receiver_payload: i64,
        value: f64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw {
        receiver_payload: i64,
        buffer_payload: i64,
        data_ptr: i64,
        byte_len: i64,
        epoch: i64,
    },
    CapturedMaskedU8DecimalLenSinkStore {
        cell_ptr: i64,
        base_len: i64,
    },
    CapturedMaskedU4DecimalLenSinkStore {
        cell_ptr: i64,
        base_len: i64,
    },
    CapturedMaskedU10DecimalLenSinkStore {
        cell_ptr: i64,
        base_len: i64,
    },
    CapturedStringCharCodeAt {
        cell_ptr: i64,
    },
    CapturedStringCharCodeAtUpvalueIndex {
        text_cell_ptr: i64,
        cursor_cell_ptr: i64,
    },
    CapturedCharCodeEqAdvance {
        text_cell_ptr: i64,
        cursor_cell_ptr: i64,
        owner_payload: i64,
        cursor_upvalue_slot: u16,
    },
    CapturedAsciiIdentAdvance {
        calls_cell_ptr: i64,
        text_cell_ptr: i64,
        cursor_cell_ptr: i64,
        ident_owner_payload: i64,
        pending_calls_local_slot: Option<u16>,
    },
    RuntimeCallDirect0NumRet {
        callee_payload: i64,
        writeback_cell_ptr: i64,
        writeback_local_slot: u16,
    },
    StringFromCodePoint,
    ScannerLineBreakPredicate,
    ScannerAsciiIdentifierStartPredicate,
    ScannerAsciiIdentifierCharPredicate,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectCallLeafSpec {
    pub callee_slot: u16,
    pub leaf: DirectCallLeaf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallablePayloadDirectLeafConsumptionFact {
    pub call_pcs: Vec<u32>,
    pub callee_slots: Vec<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AriaCallsiteDirectEntryContract {
    pub constraints_callee_slot: u16,
    pub attributes_callee_slot: u16,
    pub lhs_slot: u16,
    pub rhs_slot: u16,
    pub name_prop_idx: u16,
    pub constraints_prop_idx: u16,
    pub attributes_prop_idx: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndexedDirectCallLeafArraySpec {
    pub receiver_slot: u16,
    pub leaves: Vec<DirectCallLeaf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GuardedCapturedIndexedLeafFact {
    pub receiver_slot: u16,
    pub leaves: Vec<DirectCallLeaf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardedCapturedDenseReadIndex {
    Constant(i32),
    MaskedLocal { slot: u16, mask: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuardedCapturedDenseReadDescriptor {
    pub read_site_index: usize,
    pub receiver_slot: u16,
    pub index: GuardedCapturedDenseReadIndex,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct IndexedAddConstZeroSpecialTailAffine {
    pub(super) zero_const: f64,
    pub(super) tail_slope: f64,
    pub(super) tail_intercept: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CalleeBytecodeEffectKind {
    PureNumericImulClosure,
    NbodyAdvance,
    ObjectFieldNumericRmw,
    CapturedObjectSetPropMaskedArg,
    CapturedObjectMethodMaskedArg,
    CapturedIndexedObjectMutationArg,
    ComposedIndexedObjectMutationPair,
    CapturedCellAddStoreArg0,
    CapturedCellAddStoreArg0Void,
    CapturedCharCodeEqAdvance,
    ForwardingUpvalueMaskedArg0,
    ConstructorResultIndexStoreSideEffect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CalleeBytecodeEffectDescriptor {
    pub kind: CalleeBytecodeEffectKind,
    pub instruction_count: u16,
    pub arithmetic_ops: u16,
    pub numeric_arithmetic_ops: u16,
    pub relational_ops: u16,
    pub numeric_relational_ops: u16,
    pub control_ops: u16,
    pub structured_control_ops: u16,
    pub local_ops: u16,
    pub local_load_arg_ops: u16,
    pub local_load_local_ops: u16,
    pub local_store_local_ops: u16,
    pub local_init_local_ops: u16,
    pub local_store_arg_ops: u16,
    pub stack_push_i32_ops: u16,
    pub stack_push_const_ops: u16,
    pub stack_dup_ops: u16,
    pub stack_pop_ops: u16,
    pub stack_push_tdz_ops: u16,
    pub stack_swap_ops: u16,
    pub unsupported_stack_ops: u16,
    pub return_ops: u16,
    pub return_undef_ops: u16,
    pub return_value_ops: u16,
    pub throw_ops: u16,
    pub try_enter_ops: u16,
    pub try_exit_ops: u16,
    pub iterator_close_reads: u16,
    pub iterator_close_call_ops: u16,
    pub unsupported_continuation_ops: u16,
    pub reset_local_cell_ops: u16,
    pub numeric_conversion_ops: u16,
    pub increment_ops: u16,
    pub forof_fast_next_ops: u16,
    pub global_read_ops: u16,
    pub known_global_read_ops: u16,
    pub iterator_result_check_reads: u16,
    pub iterator_result_check_call_ops: u16,
    pub iterator_result_property_read_ops: u16,
    pub accounted_instruction_ops: u16,
    pub unsupported_body_fragment_ops: u16,
    pub property_read_ops: u16,
    pub decoded_property_read_names: u16,
    pub known_property_read_ops: u16,
    pub position_velocity_property_read_ops: u16,
    pub mass_property_read_ops: u16,
    pub unknown_property_read_ops: u16,
    pub property_write_ops: u16,
    pub decoded_property_write_names: u16,
    pub position_velocity_property_write_ops: u16,
    pub unknown_property_write_ops: u16,
    pub index_read_ops: u16,
    pub dense_body_array_index_read_ops: u16,
    pub unknown_index_read_ops: u16,
    pub index_write_ops: u16,
    pub call_ops: u16,
    pub first_call2_pc: Option<u16>,
    pub first_getindex_pc: Option<u16>,
    pub first_setindex_pc: Option<u16>,
    pub mutating_arg_param_mask: Option<u64>,
    pub setindex_receiver_param: Option<u16>,
    pub setindex_index_local: Option<u16>,
    pub setindex_value_local: Option<u16>,
    pub first_call2_arg0_local: Option<u16>,
    pub first_call2_arg1_local: Option<u16>,
    pub first_getindex_receiver_param: Option<u16>,
    pub first_getindex_index_local: Option<u16>,
    pub length_getprop_ops: u16,
    pub first_length_receiver_param: Option<u16>,
    pub forward_conditional_jump_ops: u16,
    pub backward_jump_ops: u16,
    pub first_forward_conditional_jump_pc: Option<u16>,
    pub first_backward_jump_pc: Option<u16>,
    pub outer_index_local: Option<u16>,
    pub inner_index_local: Option<u16>,
    pub accumulator_local: Option<u16>,
    pub outer_backedge_pc: Option<u16>,
    pub inner_backedge_pc: Option<u16>,
    pub math_sqrt_reads: u16,
    pub math_sqrt_call_ops: u16,
    pub first_math_sqrt_operand_local: Option<u16>,
    pub first_math_sqrt_result_local: Option<u16>,
    pub body_count: u8,
    pub numeric_field_count: u8,
    pub numeric_read_value_count: u8,
    pub numeric_write_plan_count: u8,
    pub position_velocity_write_mask: u8,
    pub captured_object_upvalue_slot: Option<u16>,
    pub captured_object_property_idx: Option<u16>,
    pub captured_object_arg0_mask: Option<i32>,
    pub forwarding_target_upvalue_slot: Option<u16>,
    pub forwarding_arg0_mask: Option<i32>,
    pub object_field_rmw_field_count: u8,
    pub object_field_rmw_field_prop_idxs: [u16; 8],
    pub forwarding_target_effect_kind: Option<CalleeBytecodeEffectKind>,
}

impl CalleeBytecodeEffectDescriptor {

    pub fn pure_numeric_imul_closure() -> Self {
        Self {
            kind: CalleeBytecodeEffectKind::PureNumericImulClosure,
            instruction_count: 30,
            arithmetic_ops: 1,
            numeric_arithmetic_ops: 1,
            relational_ops: 0,
            numeric_relational_ops: 0,
            control_ops: 0,
            structured_control_ops: 0,
            local_ops: 7,
            local_load_arg_ops: 0,
            local_load_local_ops: 5,
            local_store_local_ops: 2,
            local_init_local_ops: 0,
            local_store_arg_ops: 0,
            stack_push_i32_ops: 6,
            stack_push_const_ops: 0,
            stack_dup_ops: 2,
            stack_pop_ops: 2,
            stack_push_tdz_ops: 0,
            stack_swap_ops: 0,
            unsupported_stack_ops: 0,
            return_ops: 1,
            return_undef_ops: 0,
            return_value_ops: 1,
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
            global_read_ops: 1,
            known_global_read_ops: 1,
            iterator_result_check_reads: 0,
            iterator_result_check_call_ops: 0,
            iterator_result_property_read_ops: 0,
            accounted_instruction_ops: 30,
            unsupported_body_fragment_ops: 0,
            property_read_ops: 1,
            decoded_property_read_names: 1,
            known_property_read_ops: 1,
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
            call_ops: 1,
            first_call2_pc: None,
            first_getindex_pc: None,
            first_setindex_pc: None,
            mutating_arg_param_mask: None,
            setindex_receiver_param: None,
            setindex_index_local: None,
            setindex_value_local: None,
            first_call2_arg0_local: Some(0),
            first_call2_arg1_local: Some(0),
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
            accumulator_local: Some(0),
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StableCalleePreloadSpec {
    pub callee_slot: u16,
    pub callee_payload: i64,
    pub object_return_nonnull_guard_factory: bool,
    pub string_return_arity: Option<u8>,
    pub numeric_return_arity: Option<u8>,
    pub object_arg_param_mask: u64,
    pub object_mutation_arg_param_mask: u64,
    pub bytecode_effect_descriptor: Option<CalleeBytecodeEffectDescriptor>,

    pub pure_primitive_boolean_predicate_effect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectFieldRmwDescriptorFact {
    pub callee_slot: u16,
    pub object_mutation_local_slot: u16,
    pub object_arg_param_mask: u64,
    pub object_mutation_arg_param_mask: u64,
    pub field_count: u8,
    pub field_prop_idxs: [u16; 8],
    pub first_call2_pc: Option<u16>,
    pub first_getindex_pc: Option<u16>,
    pub first_setindex_pc: Option<u16>,
    pub arithmetic_ops: u16,
    pub numeric_arithmetic_ops: u16,
    pub math_sqrt_reads: u16,
    pub math_sqrt_call_ops: u16,
    pub first_math_sqrt_operand_local: Option<u16>,
    pub first_math_sqrt_result_local: Option<u16>,
    pub numeric_read_value_count: u8,
    pub numeric_write_plan_count: u8,
    pub setindex_receiver_param: Option<u16>,
    pub setindex_index_local: Option<u16>,
    pub setindex_value_local: Option<u16>,
    pub first_call2_arg0_local: Option<u16>,
    pub first_call2_arg1_local: Option<u16>,
    pub first_getindex_receiver_param: Option<u16>,
    pub first_getindex_index_local: Option<u16>,
    pub length_getprop_ops: u16,
    pub first_length_receiver_param: Option<u16>,
    pub forward_conditional_jump_ops: u16,
    pub backward_jump_ops: u16,
    pub first_forward_conditional_jump_pc: Option<u16>,
    pub first_backward_jump_pc: Option<u16>,
    pub outer_index_local: Option<u16>,
    pub inner_index_local: Option<u16>,
    pub accumulator_local: Option<u16>,
    pub outer_backedge_pc: Option<u16>,
    pub inner_backedge_pc: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectFieldRmwOwnSegmentFact {
    pub segment_index: u16,
    pub first_pc: u32,
    pub last_pc: u32,
    pub write_receiver_slots: Vec<u16>,
    pub write_prop_idxs: Vec<u16>,
    pub write_value_local_slots: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectFieldRmwDeoptDomainMap {
    pub resume_pc: u32,
    pub object_local_slots: Vec<u16>,
    pub numeric_local_slots: Vec<u16>,
    pub f64_bits_local_slots: Vec<u16>,
    pub owned_string_local_slots: Vec<u16>,
    pub materialized_local_slots: Vec<u16>,
    pub object_stack_indices: Vec<u8>,
    pub f64_bits_stack_indices: Vec<u8>,
    pub owned_string_stack_indices: Vec<u8>,
    pub ready_for_mixed_domain_frame_snapshot: bool,
}

impl ObjectFieldRmwDeoptDomainMap {

    pub fn matches_mixed_domain_snapshot_site(&self, site: &crate::deopt::DeoptSite) -> bool {
        if !self.ready_for_mixed_domain_frame_snapshot || self.resume_pc != site.resume_pc {
            return false;
        }

        let mut local_slots = std::collections::HashSet::new();
        for slot in self
            .object_local_slots
            .iter()
            .chain(&self.numeric_local_slots)
            .chain(&self.f64_bits_local_slots)
            .chain(&self.owned_string_local_slots)
        {
            if !local_slots.insert(*slot) {
                return false;
            }
        }
        let live_local_slots: std::collections::HashSet<_> = site
            .live_locals
            .iter()
            .map(|live| live.interp_slot)
            .collect();
        let materialized_slots: std::collections::HashSet<_> =
            self.materialized_local_slots.iter().copied().collect();
        if live_local_slots.len() != site.live_locals.len()
            || materialized_slots.len() != self.materialized_local_slots.len()
            || local_slots != materialized_slots
            || materialized_slots != live_local_slots
        {
            return false;
        }

        if usize::from(site.stack_depth) != site.stack_slots.len()
            || !site
                .stack_slots
                .iter()
                .enumerate()
                .all(|(index, live)| live.interp_slot == index as u16)
        {
            return false;
        }
        let mut stack_indices = std::collections::HashSet::new();
        self.object_stack_indices
            .iter()
            .chain(&self.f64_bits_stack_indices)
            .chain(&self.owned_string_stack_indices)
            .all(|index| {
                usize::from(*index) < site.stack_slots.len() && stack_indices.insert(*index)
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TaggedRuntimePayloadDeoptDomainMap {
    pub resume_pc: u32,
    pub object_local_slots: Vec<u16>,
    pub numeric_local_slots: Vec<u16>,
    pub f64_bits_local_slots: Vec<u16>,
    pub owned_string_local_slots: Vec<u16>,
    pub materialized_local_slots: Vec<u16>,
    pub object_stack_indices: Vec<u8>,
    pub f64_bits_stack_indices: Vec<u8>,
    pub owned_string_stack_indices: Vec<u8>,
}

impl TaggedRuntimePayloadDeoptDomainMap {
    pub fn matches_tagged_runtime_payload_site(&self, site: &crate::deopt::DeoptSite) -> bool {
        if self.resume_pc != site.resume_pc {
            return false;
        }
        let mut local_slots = std::collections::HashSet::new();
        for slot in self
            .object_local_slots
            .iter()
            .chain(&self.numeric_local_slots)
            .chain(&self.f64_bits_local_slots)
            .chain(&self.owned_string_local_slots)
        {
            if !local_slots.insert(*slot) {
                return false;
            }
        }
        let live_local_slots: std::collections::HashSet<_> = site
            .live_locals
            .iter()
            .map(|live| live.interp_slot)
            .collect();
        let materialized_slots: std::collections::HashSet<_> =
            self.materialized_local_slots.iter().copied().collect();
        if live_local_slots.len() != site.live_locals.len()
            || materialized_slots.len() != self.materialized_local_slots.len()
            || local_slots != materialized_slots
            || materialized_slots != live_local_slots
        {
            return false;
        }
        if usize::from(site.stack_depth) != site.stack_slots.len()
            || !site
                .stack_slots
                .iter()
                .enumerate()
                .all(|(index, live)| live.interp_slot == index as u16)
        {
            return false;
        }
        let mut stack_indices = std::collections::HashSet::new();
        self.object_stack_indices
            .iter()
            .chain(&self.f64_bits_stack_indices)
            .chain(&self.owned_string_stack_indices)
            .all(|index| {
                usize::from(*index) < site.stack_slots.len() && stack_indices.insert(*index)
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Site135PackedReadDeoptDomainMap {
    pub site_id: u32,
    pub read_pc: u32,
    pub resume_pc: u32,
    pub safe_i64_prefix_stack_index: Option<u8>,
    pub object_stack_index: u8,
    pub numeric_stack_index: u8,
}

impl Site135PackedReadDeoptDomainMap {
    fn matches_site(&self, site_id: u32, site: &crate::deopt::DeoptSite) -> bool {
        let crate::deopt::DeoptReason::Site135HolePrototypeMiss { read_pc } = site.reason else {
            return false;
        };
        self.site_id == site_id
            && self.read_pc == read_pc
            && self.resume_pc == site.resume_pc
            && self.object_stack_index != self.numeric_stack_index
            && self.safe_i64_prefix_stack_index.is_none_or(|index| {
                index != self.object_stack_index && index != self.numeric_stack_index
            })
            && site.resume_pc == read_pc
            && site.live_locals.is_empty()
            && site.stack_depth as usize == site.stack_slots.len()
            && site.stack_slots[self.object_stack_index as usize].interp_slot
                == u16::from(self.object_stack_index)
            && site.stack_slots[self.numeric_stack_index as usize].interp_slot
                == u16::from(self.numeric_stack_index)
            && matches!(
                site.stack_slots[self.object_stack_index as usize].jit_location,
                crate::deopt::JitLocation::Register(_)
            )
            && self.safe_i64_prefix_stack_index.is_none_or(|index| {
                site.stack_slots.get(index as usize).is_some_and(|slot| {
                    slot.interp_slot == u16::from(index)
                        && matches!(slot.jit_location, crate::deopt::JitLocation::Register(_))
                })
            })
            && matches!(
                site.stack_slots[self.numeric_stack_index as usize].jit_location,
                crate::deopt::JitLocation::Register(_)
            )
    }
}

pub fn site135_packed_read_deopt_domain_maps(
    sites: &[crate::deopt::DeoptSite],
) -> Vec<Site135PackedReadDeoptDomainMap> {
    sites
        .iter()
        .enumerate()
        .filter_map(|(site_id, site)| {
            let site_id = u32::try_from(site_id).ok()?;
            let crate::deopt::DeoptReason::Site135HolePrototypeMiss { read_pc } = site.reason
            else {
                return None;
            };
            let lanes = if site.resume_pc == read_pc
                && site.live_locals.is_empty()
                && site.stack_depth == 2
                && site.stack_slots.len() == 2
                && site.stack_slots[0].interp_slot == 0
                && site.stack_slots[1].interp_slot == 1
                && matches!(
                    site.stack_slots[0].jit_location,
                    crate::deopt::JitLocation::Register(_)
                )
                && matches!(
                    site.stack_slots[1].jit_location,
                    crate::deopt::JitLocation::Register(_)
                ) {
                Some((None, 0, 1))
            } else if site.resume_pc == read_pc
                && site.live_locals.is_empty()
                && site.stack_depth == 3
                && site.stack_slots.len() == 3
                && site.stack_slots.iter().enumerate().all(|(index, slot)| {
                    slot.interp_slot == index as u16
                        && matches!(slot.jit_location, crate::deopt::JitLocation::Register(_))
                })
            {
                Some((Some(0), 1, 2))
            } else {
                None
            };
            lanes.map(
                |(safe_i64_prefix_stack_index, object_stack_index, numeric_stack_index)| {
                    Site135PackedReadDeoptDomainMap {
                        site_id,
                        read_pc,
                        resume_pc: site.resume_pc,
                        safe_i64_prefix_stack_index,
                        object_stack_index,
                        numeric_stack_index,
                    }
                },
            )
        })
        .collect()
}

pub fn site135_packed_read_deopt_domain_map_for_site<'a>(
    maps: &'a [Site135PackedReadDeoptDomainMap],
    site_id: u32,
    site: &crate::deopt::DeoptSite,
) -> Option<&'a Site135PackedReadDeoptDomainMap> {
    let mut candidates = maps.iter().filter(|map| map.site_id == site_id);
    let map = candidates.next()?;
    if candidates.next().is_some() || !map.matches_site(site_id, site) {
        return None;
    }
    Some(map)
}

pub fn site135_packed_read_deopt_domain_map_for_recovered_state<'a>(
    maps: &'a [Site135PackedReadDeoptDomainMap],
    sites: &[crate::deopt::DeoptSite],
    state: &crate::deopt::DeoptRecoveredState,
) -> Option<&'a Site135PackedReadDeoptDomainMap> {
    let mut matching_sites = sites.iter().enumerate().filter(|(_, site)| {
        site.reason == state.reason
            && site.resume_pc == state.resume_pc
            && site.live_locals.len() == state.local_values.len()
            && site.stack_slots.len() == state.stack_values.len()
            && site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .eq(state.local_values.iter().map(|(slot, _)| *slot))
            && site
                .stack_slots
                .iter()
                .map(|slot| slot.interp_slot)
                .eq(state.stack_values.iter().map(|(slot, _)| *slot))
    });
    let (site_id, site) = matching_sites.next()?;
    if matching_sites.next().is_some() {
        return None;
    }
    site135_packed_read_deopt_domain_map_for_site(maps, u32::try_from(site_id).ok()?, site)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SafeIntOverflowDeoptDomainMap {
    pub site_id: u32,
    pub op_pc: u32,
    pub resume_pc: u32,
    pub safe_i64_local_slots: Vec<u16>,
    pub safe_i64_stack_indices: Vec<u8>,
    pub f64_bits_stack_indices: Vec<u8>,
    pub object_stack_indices: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SpectralFusedReadDeoptDomainMap {
    pub site_id: u32,
    pub generated_resume_pc: u32,
    pub source_read_resume_pc: u32,
    pub f64_bits_stack_indices: Vec<u8>,
    pub object_stack_indices: Vec<u8>,
}

impl SpectralFusedReadDeoptDomainMap {
    pub fn matches_site(&self, site_id: u32, site: &crate::deopt::DeoptSite) -> bool {
        self.site_id == site_id
            && self.generated_resume_pc == site.resume_pc
            && matches!(
                site.reason,
                crate::deopt::DeoptReason::IntegerOverflow { .. }
            )
            && site.live_locals.is_empty()
            && site.stack_depth == 3
            && site.stack_slots.len() == 3
            && site
                .stack_slots
                .iter()
                .enumerate()
                .all(|(index, lane)| usize::from(lane.interp_slot) == index)
            && self.f64_bits_stack_indices == [0, 2]
            && self.object_stack_indices == [1]
    }
}

impl SafeIntOverflowDeoptDomainMap {
    fn matches_site(&self, site_id: u32, site: &crate::deopt::DeoptSite) -> bool {
        let crate::deopt::DeoptReason::IntegerOverflow { op_pc } = site.reason else {
            return false;
        };
        self.site_id == site_id
            && self.op_pc == op_pc
            && self.resume_pc == site.resume_pc
            && (!self.safe_i64_local_slots.is_empty() || !self.safe_i64_stack_indices.is_empty())
            && self
                .safe_i64_local_slots
                .iter()
                .enumerate()
                .all(|(index, slot)| {
                    !self.safe_i64_local_slots[..index]
                        .iter()
                        .any(|other| other == slot)
                })
            && self
                .safe_i64_stack_indices
                .iter()
                .enumerate()
                .all(|(position, index)| {
                    !self.safe_i64_stack_indices[..position]
                        .iter()
                        .any(|other| other == index)
                })
            && self
                .object_stack_indices
                .iter()
                .enumerate()
                .all(|(position, index)| {
                    !self.object_stack_indices[..position]
                        .iter()
                        .any(|other| other == index)
                        && !self.safe_i64_stack_indices.contains(index)
                        && !self.f64_bits_stack_indices.contains(index)
                })
            && self
                .f64_bits_stack_indices
                .iter()
                .enumerate()
                .all(|(position, index)| {
                    !self.f64_bits_stack_indices[..position]
                        .iter()
                        .any(|other| other == index)
                        && !self.safe_i64_stack_indices.contains(index)
                })
            && self.safe_i64_local_slots.iter().all(|slot| {
                site.live_locals.iter().any(|live| {
                    live.interp_slot == *slot
                        && matches!(live.jit_location, crate::deopt::JitLocation::Register(_))
                })
            })
            && self.safe_i64_stack_indices.iter().all(|index| {
                site.stack_slots.iter().any(|slot| {
                    slot.interp_slot == u16::from(*index)
                        && matches!(slot.jit_location, crate::deopt::JitLocation::Register(_))
                })
            })
            && self.object_stack_indices.iter().all(|index| {
                site.stack_slots.iter().any(|slot| {
                    slot.interp_slot == u16::from(*index)
                        && matches!(slot.jit_location, crate::deopt::JitLocation::Register(_))
                })
            })
            && self.f64_bits_stack_indices.iter().all(|index| {
                site.stack_slots.iter().any(|slot| {
                    slot.interp_slot == u16::from(*index)
                        && matches!(slot.jit_location, crate::deopt::JitLocation::Register(_))
                })
            })
    }
}

pub fn safe_int_overflow_deopt_domain_map_for_site<'a>(
    maps: &'a [SafeIntOverflowDeoptDomainMap],
    site_id: u32,
    site: &crate::deopt::DeoptSite,
) -> Option<&'a SafeIntOverflowDeoptDomainMap> {
    let mut candidates = maps.iter().filter(|map| map.site_id == site_id);
    let map = candidates.next()?;
    if candidates.next().is_some() || !map.matches_site(site_id, site) {
        return None;
    }
    Some(map)
}

pub fn safe_int_overflow_deopt_domain_map_for_recovered_state<'a>(
    maps: &'a [SafeIntOverflowDeoptDomainMap],
    sites: &[crate::deopt::DeoptSite],
    state: &crate::deopt::DeoptRecoveredState,
) -> Option<&'a SafeIntOverflowDeoptDomainMap> {
    let mut matching_sites = sites.iter().enumerate().filter(|(_, site)| {
        site.reason == state.reason
            && site.resume_pc == state.resume_pc
            && site.live_locals.len() == state.local_values.len()
            && site.stack_slots.len() == state.stack_values.len()
            && site
                .live_locals
                .iter()
                .map(|live| live.interp_slot)
                .eq(state.local_values.iter().map(|(slot, _)| *slot))
            && site
                .stack_slots
                .iter()
                .map(|slot| slot.interp_slot)
                .eq(state.stack_values.iter().map(|(slot, _)| *slot))
    });
    let (site_id, site) = matching_sites.next()?;
    if matching_sites.next().is_some() {
        return None;
    }
    safe_int_overflow_deopt_domain_map_for_site(maps, u32::try_from(site_id).ok()?, site)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeoptLocalRepresentation {
    F64Bits,
    I64,
    ObjectBits,
    OwnedString,
    Nullish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StableHostGlobalObjectPreloadSpec {
    pub local_slot: u16,
    pub object_payload: i64,
    pub object_kind: crate::ic_table::HostGlobalObjectKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StableHostObjectPreloadSpec {
    pub local_slot: u16,
    pub object_payload: i64,
    pub object_kind: crate::ic_table::HostNativeObjectKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StableObjectUpvaluePreloadSpec {
    pub upvalue_slot: Option<u16>,
    pub local_slot: u16,
    pub object_payload: i64,
    pub numeric_return_arity: Option<u8>,
    pub object_return_nonnull_guard_factory: bool,
    pub object_arg_param_mask: u64,
    pub object_mutation_arg_param_mask: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StableNumericUpvaluePreloadSpec {
    pub local_slot: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StableStringUpvaluePreloadSpec {
    pub local_slot: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BranchJoinedSetIndexEntryPayloadSpec {
    pub source_entry_pc: usize,
    pub receiver_slot: u16,
    pub index_slot: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsrScalarReturnContract {
    pub payload_slots: Vec<usize>,
    pub i64_payload_slots: Vec<usize>,
    pub return_slot: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardedCapturedLeafNumericContinuationContract {
    pub replay_pc: u32,
    pub normal_result_is_f64: bool,
    pub normal_operand_stack_empty: bool,

    pub replay_stack_prefix_local_slots: Vec<u16>,

    pub post_effect_domain_map: ObjectFieldRmwDeoptDomainMap,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GuardedCapturedCellFact {
    pub cell_ptr: i64,
    pub expected_bits: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OsrScalarStorebackContract {
    pub payload_slots: Vec<usize>,
    pub i64_payload_slots: Vec<usize>,
    pub object_payload_slots: Vec<usize>,
    pub string_payload_slots: Vec<usize>,
    pub storeback_slots: Option<Vec<usize>>,
    pub storeback_suffix_literals: Vec<OsrStorebackSuffixLiteral>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OsrRuntimePayloadContinuationContract {
    pub payload_slots: Vec<usize>,
    pub object_payload_slots: Vec<usize>,
    pub string_payload_slots: Vec<usize>,
    pub runtime_numeric_payload_slots: Vec<usize>,
    pub storeback_slots: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OsrRuntimePayloadKind {
    NumericF64,
    String,
    ObjectIdentity,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OsrRuntimePayloadSlot {
    pub slot: usize,
    pub kind: OsrRuntimePayloadKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsrTaggedRuntimePayloadVectorAbi {
    pub lane_count: usize,
    pub kinds: Vec<OsrRuntimePayloadKind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsrTaggedRuntimePayloadEntryAbi {
    pub vector: OsrTaggedRuntimePayloadVectorAbi,
    pub storeback_lane_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsrTaggedNormalReturnFact {
    pub abi: OsrTaggedRuntimePayloadEntryAbi,
    pub typed_slots: Vec<OsrRuntimePayloadSlot>,
    pub storeback_slots: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaggedNormalReturnTlsRequirements {
    pub runtime: bool,
    pub proto: bool,
    pub deopt: bool,

    pub may_synthetic_deopt: bool,
}

impl TaggedNormalReturnTlsRequirements {
    pub const fn conservative() -> Self {
        Self {
            runtime: true,
            proto: true,
            deopt: true,
            may_synthetic_deopt: true,
        }
    }

    pub const fn none() -> Self {
        Self {
            runtime: false,
            proto: false,
            deopt: false,
            may_synthetic_deopt: false,
        }
    }

    pub const fn union(self, other: Self) -> Self {
        Self {
            runtime: self.runtime || other.runtime,
            proto: self.proto || other.proto,
            deopt: self.deopt || other.deopt,
            may_synthetic_deopt: self.may_synthetic_deopt || other.may_synthetic_deopt,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OsrTaggedRuntimePayloadDeoptSlot {
    Local {
        interp_slot: u16,
        payload_lane: usize,
    },
    Stack {
        stack_slot: u16,
        payload_lane: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsrTaggedRuntimePayloadDeoptContract {
    pub resume_pc: u32,
    pub abi: OsrTaggedRuntimePayloadVectorAbi,

    pub stack_depth: u16,
    pub slots: Vec<OsrTaggedRuntimePayloadDeoptSlot>,
}

impl OsrTaggedRuntimePayloadDeoptContract {

    pub fn new(
        resume_pc: u32,
        abi: OsrTaggedRuntimePayloadVectorAbi,
        stack_depth: u16,
        slots: Vec<OsrTaggedRuntimePayloadDeoptSlot>,
    ) -> Option<Self> {
        if abi.lane_count == 0 || abi.lane_count != abi.kinds.len() || slots.is_empty() {
            return None;
        }

        let mut locals = std::collections::BTreeSet::new();
        let mut stack = std::collections::BTreeSet::new();
        for slot in &slots {
            let (destination_is_unique, payload_lane) = match *slot {
                OsrTaggedRuntimePayloadDeoptSlot::Local {
                    interp_slot,
                    payload_lane,
                } => (locals.insert(interp_slot), payload_lane),
                OsrTaggedRuntimePayloadDeoptSlot::Stack {
                    stack_slot,
                    payload_lane,
                } => (stack.insert(stack_slot), payload_lane),
            };
            if !destination_is_unique || payload_lane >= abi.lane_count {
                return None;
            }
        }
        if stack.len() != usize::from(stack_depth) || stack.iter().copied().ne(0..stack_depth) {
            return None;
        }

        Some(Self {
            resume_pc,
            abi,
            stack_depth,
            slots,
        })
    }

    pub fn from_deopt_site(
        continuation: &OsrRuntimePayloadContinuationContract,
        site: &crate::deopt::DeoptSite,
        stack_payload_slots: &[usize],
    ) -> Option<Self> {
        let abi = continuation.tagged_vector_abi()?;
        if usize::from(site.stack_depth) != stack_payload_slots.len()
            || site.stack_slots.len() != usize::from(site.stack_depth)
        {
            return None;
        }
        let lane_for = |slot: usize| {
            continuation
                .payload_slots
                .iter()
                .position(|value| *value == slot)
        };
        let mut slots = Vec::with_capacity(site.live_locals.len() + stack_payload_slots.len());
        for local in &site.live_locals {
            slots.push(OsrTaggedRuntimePayloadDeoptSlot::Local {
                interp_slot: local.interp_slot,
                payload_lane: lane_for(usize::from(local.interp_slot))?,
            });
        }
        for (stack_slot, payload_slot) in stack_payload_slots.iter().copied().enumerate() {
            slots.push(OsrTaggedRuntimePayloadDeoptSlot::Stack {
                stack_slot: u16::try_from(stack_slot).ok()?,
                payload_lane: lane_for(payload_slot)?,
            });
        }
        Self::new(site.resume_pc, abi, u16::from(site.stack_depth), slots)
    }
}

impl OsrRuntimePayloadContinuationContract {

    pub fn scalar_storeback_mismatch_reason(
        &self,
        scalar: &OsrScalarStorebackContract,
    ) -> Option<&'static str> {
        let Some(storeback_slots) = scalar.storeback_slots.as_ref() else {
            return Some("missing-scalar-storeback-slots");
        };
        if self.payload_slots != scalar.payload_slots {
            return Some("payload-slots");
        }
        if self.object_payload_slots != scalar.object_payload_slots {
            return Some("object-payload-slots");
        }
        if self.string_payload_slots != scalar.string_payload_slots {
            return Some("string-payload-slots");
        }
        if self.storeback_slots != *storeback_slots {
            return Some("storeback-slots");
        }
        if self.typed_slots().is_none() {
            return Some("typed-slot-partition");
        }

        let expected_numeric_slots = scalar
            .payload_slots
            .iter()
            .copied()
            .filter(|slot| {
                !scalar.object_payload_slots.contains(slot)
                    && !scalar.string_payload_slots.contains(slot)
            })
            .collect::<Vec<_>>();
        (self.runtime_numeric_payload_slots != expected_numeric_slots)
            .then_some("runtime-numeric-payload-slots")
    }

    pub fn matches_scalar_storeback_contract(&self, scalar: &OsrScalarStorebackContract) -> bool {
        self.scalar_storeback_mismatch_reason(scalar).is_none()
    }

    pub fn typed_slots(&self) -> Option<Vec<OsrRuntimePayloadSlot>> {
        use std::collections::BTreeMap;

        let mut kinds = BTreeMap::new();
        for (slots, kind) in [
            (
                &self.runtime_numeric_payload_slots,
                OsrRuntimePayloadKind::NumericF64,
            ),
            (&self.string_payload_slots, OsrRuntimePayloadKind::String),
            (
                &self.object_payload_slots,
                OsrRuntimePayloadKind::ObjectIdentity,
            ),
        ] {
            for &slot in slots {
                if kinds.insert(slot, kind).is_some() {
                    return None;
                }
            }
        }

        if self.payload_slots.windows(2).any(|pair| pair[0] >= pair[1])
            || self
                .storeback_slots
                .iter()
                .any(|slot| !self.payload_slots.contains(slot))
            || kinds.keys().any(|slot| !self.payload_slots.contains(slot))
        {
            return None;
        }

        self.payload_slots
            .iter()
            .map(|&slot| {
                kinds
                    .get(&slot)
                    .copied()
                    .map(|kind| OsrRuntimePayloadSlot { slot, kind })
            })
            .collect()
    }

    pub fn tagged_vector_abi(&self) -> Option<OsrTaggedRuntimePayloadVectorAbi> {
        let typed_slots = self.typed_slots()?;
        let kinds = typed_slots.iter().map(|slot| slot.kind).collect::<Vec<_>>();
        (!kinds.is_empty()
            && kinds
                .iter()
                .any(|kind| !matches!(kind, OsrRuntimePayloadKind::NumericF64)))
        .then_some(OsrTaggedRuntimePayloadVectorAbi {
            lane_count: kinds.len(),
            kinds,
        })
    }

    pub fn tagged_entry_abi(&self) -> Option<OsrTaggedRuntimePayloadEntryAbi> {
        Some(OsrTaggedRuntimePayloadEntryAbi {
            vector: self.tagged_vector_abi()?,
            storeback_lane_count: self.storeback_slots.len(),
        })
    }

    pub fn tagged_normal_return_fact(&self) -> Option<OsrTaggedNormalReturnFact> {
        Some(OsrTaggedNormalReturnFact {
            abi: self.tagged_entry_abi()?,
            typed_slots: self.typed_slots()?,
            storeback_slots: self.storeback_slots.clone(),
        })
    }

    pub fn zero_storeback_tagged_entry_abi(
        &self,
        scalar: &OsrScalarStorebackContract,
    ) -> Option<OsrTaggedRuntimePayloadEntryAbi> {
        if !self.matches_scalar_storeback_contract(scalar)
            || !scalar.storeback_slots.as_ref().is_some_and(Vec::is_empty)
        {
            return None;
        }
        let abi = self.tagged_entry_abi()?;
        (abi.storeback_lane_count == 0).then_some(abi)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OsrStorebackSuffixLiteral {
    pub source_pc: usize,
    pub values: Vec<f64>,
}

pub(super) fn direct_call_leaf_arity(leaf: DirectCallLeaf) -> u8 {
    match leaf {
        DirectCallLeaf::CapturedLcgRatio { .. } => 0,
        DirectCallLeaf::Arg0AddConst(_)
        | DirectCallLeaf::EntryValidatedCapturedArg0AddConst { .. }
        | DirectCallLeaf::Arg0SubConst(_)
        | DirectCallLeaf::Arg0MulConst(_)
        | DirectCallLeaf::GuardedCapturedArg0AddConst { .. }
        | DirectCallLeaf::GuardedCapturedArg0SubConst { .. }
        | DirectCallLeaf::GuardedCapturedArg0MulConst { .. }
        | DirectCallLeaf::Arg0MulAddMod { .. }
        | DirectCallLeaf::Arg0LoopSumF64 { .. }
        | DirectCallLeaf::Arg0LoopSumAffineF64 { .. }
        | DirectCallLeaf::Arg0LoopSumModDivFloorF64 { .. }
        | DirectCallLeaf::Arg0LoopSumBitwiseMixF64 { .. }
        | DirectCallLeaf::Arg0CryptoHashMix32 { .. }
        | DirectCallLeaf::Arg0LoopBranchMixF64 { .. }
        | DirectCallLeaf::Arg0LoopSumMulMod { .. }
        | DirectCallLeaf::Arg0LoopSumMulModF64 { .. }
        | DirectCallLeaf::Arg0LoopReturnArg0AfterSumMulMod { .. }
        | DirectCallLeaf::Arg0RecursiveDecAdd { .. }
        | DirectCallLeaf::Arg0ArrayPushPop64
        | DirectCallLeaf::Arg0PropAddConst { .. }
        | DirectCallLeaf::CapturedAddArgStore { .. }
        | DirectCallLeaf::CapturedAddArgStoreVoid { .. }
        | DirectCallLeaf::CapturedTypeofNumberSinkStore { .. }
        | DirectCallLeaf::CapturedConstNumberSinkStore { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStore { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStore { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStore { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0Void { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0Void { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0SinkStoreRaw { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeConstMaskedOffsetSinkStoreRaw { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0SinkStoreRaw { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeConstOffset0VoidRaw { .. }
        | DirectCallLeaf::CapturedBufferWriteU32BeArg0U32ConstOffset0VoidRaw { .. }
        | DirectCallLeaf::CapturedMaskedU8DecimalLenSinkStore { .. }
        | DirectCallLeaf::CapturedMaskedU4DecimalLenSinkStore { .. }
        | DirectCallLeaf::CapturedMaskedU10DecimalLenSinkStore { .. }
        | DirectCallLeaf::CapturedStringCharCodeAt { .. }
        | DirectCallLeaf::CapturedCharCodeEqAdvance { .. }
        | DirectCallLeaf::StringFromCodePoint
        | DirectCallLeaf::ScannerLineBreakPredicate => 1,
        DirectCallLeaf::ConstNumber(_)
        | DirectCallLeaf::GuardedCapturedConstNumber { .. }
        | DirectCallLeaf::CapturedStringCharCodeAtUpvalueIndex { .. }
        | DirectCallLeaf::CapturedAsciiIdentAdvance { .. }
        | DirectCallLeaf::RuntimeCallDirect0NumRet { .. } => 0,
        DirectCallLeaf::Arg0AddArg1
        | DirectCallLeaf::Arg0PackedSumArg1
        | DirectCallLeaf::Arg0Arg1SpectralNormA
        | DirectCallLeaf::Arg0Arg1AffineDiv { .. }
        | DirectCallLeaf::CapturedIndexedObjectMutationArg
        | DirectCallLeaf::ScannerAsciiIdentifierStartPredicate
        | DirectCallLeaf::ScannerAsciiIdentifierCharPredicate
        | DirectCallLeaf::PredicateObjObj
        | DirectCallLeaf::PredicateObjNum
        | DirectCallLeaf::PredicateNumObj => 2,
        DirectCallLeaf::CapturedAdd3ArgStoreVoid { .. } => 3,
    }
}

fn push_unique_sorted(values: &mut Vec<u16>, value: u16) {
    if !values.contains(&value) {
        values.push(value);
        values.sort_unstable();
    }
}

pub(super) fn captured_lcg_seed_local_storeback_slots(
    direct_call_leafs: &[DirectCallLeafSpec],
) -> Vec<u16> {
    let mut slots = Vec::new();
    for spec in direct_call_leafs {
        if let DirectCallLeaf::CapturedLcgRatio {
            seed_local_slot: Some(slot),
            ..
        } = spec.leaf
        {
            push_unique_sorted(&mut slots, slot);
        }
    }
    slots
}

pub(super) fn direct_call_leaf_const_i32_result(leaf: DirectCallLeaf, arg0: i32) -> Option<f64> {
    if leaf == DirectCallLeaf::ScannerLineBreakPredicate {
        return Some(match arg0 {
            10 | 13 | 8232 | 8233 => 1.0,
            _ => 0.0,
        });
    }
    if leaf == DirectCallLeaf::Arg0ArrayPushPop64 {
        if arg0 <= 0 {
            return Some(0.0);
        }
        let n = i64::from(arg0);
        if n <= 64 {
            return Some(n as f64);
        }
        let count = n - 64;
        let suffix_sum = (64 + n - 1) * count / 2;
        return Some((suffix_sum + 64) as f64);
    }
    if let DirectCallLeaf::Arg0MulAddMod { mul, add, modulus } = leaf {
        if modulus <= 0 {
            return None;
        }
        let affine = i64::from(arg0).checked_mul(mul)?.checked_add(add)?;
        return Some(affine.rem_euclid(modulus) as f64);
    }
    if let DirectCallLeaf::Arg0RecursiveDecAdd { base, add, step } = leaf {
        if step <= 0 {
            return None;
        }
        if arg0 <= 0 {
            return Some(base as f64);
        }
        let iterations = (i64::from(arg0) + step - 1) / step;
        let result =
            i128::from(base).checked_add(i128::from(iterations).checked_mul(add.into())?)?;
        if result < i128::from(i64::MIN) || result > i128::from(i64::MAX) {
            return None;
        }
        return Some(result as f64);
    }
    let DirectCallLeaf::Arg0LoopSumMulMod { mul, modulus, step } = leaf else {
        return None;
    };
    if arg0 < 0 || step != 1 {
        return None;
    }
    let bound = i64::from(arg0);
    let (period, period_sum) = mul_mod_period_constants(mul, modulus, step)?;
    let full_cycles = bound / period;
    let rem_count = bound - full_cycles * period;
    let mut acc = i128::from(full_cycles).checked_mul(i128::from(period_sum))?;
    let stride = i128::from(mul).checked_mul(i128::from(step))?;
    for j in 0..rem_count {
        let product = i128::from(j).checked_mul(stride)?;
        acc = acc.checked_add(product.rem_euclid(i128::from(modulus)))?;
    }
    Some(f64::from(acc as i32))
}

pub(super) fn indexed_leaf_arrays_from_direct_specs(
    specs: &[DirectCallLeafSpec],
) -> Vec<IndexedDirectCallLeafArraySpec> {
    let mut by_slot: std::collections::BTreeMap<u16, Vec<DirectCallLeaf>> =
        std::collections::BTreeMap::new();
    for spec in specs {
        if direct_call_leaf_arity(spec.leaf) != 1 {
            continue;
        }
        if !matches!(
            spec.leaf,
            DirectCallLeaf::Arg0AddConst(_)
                | DirectCallLeaf::Arg0SubConst(_)
                | DirectCallLeaf::Arg0MulConst(_)
                | DirectCallLeaf::GuardedCapturedArg0AddConst { .. }
                | DirectCallLeaf::GuardedCapturedArg0SubConst { .. }
                | DirectCallLeaf::GuardedCapturedArg0MulConst { .. }
        ) {
            continue;
        }
        by_slot.entry(spec.callee_slot).or_default().push(spec.leaf);
    }
    by_slot
        .into_iter()
        .filter_map(|(receiver_slot, leaves)| {
            (leaves.len() > 1 && leaves.len() <= 16 && leaves.len().is_power_of_two()).then_some(
                IndexedDirectCallLeafArraySpec {
                    receiver_slot,
                    leaves,
                },
            )
        })
        .collect()
}

pub(super) fn indexed_add_const_zero_special_tail_affine(
    leaves: &[DirectCallLeaf],
) -> Option<IndexedAddConstZeroSpecialTailAffine> {
    if leaves.len() < 4 {
        return None;
    }
    let mut constants = Vec::with_capacity(leaves.len());
    for leaf in leaves {
        let DirectCallLeaf::Arg0AddConst(n) = *leaf else {
            return None;
        };
        if !n.is_finite() {
            return None;
        }
        constants.push(n);
    }
    let slope = constants[2] - constants[1];
    if slope == 0.0 {
        return None;
    }
    let intercept = constants[1] - slope;
    for (idx, value) in constants.iter().copied().enumerate().skip(1) {
        let expected = slope * idx as f64 + intercept;
        if value.to_bits() != expected.to_bits() {
            return None;
        }
    }
    if constants[0].to_bits() == intercept.to_bits() {
        return None;
    }
    Some(IndexedAddConstZeroSpecialTailAffine {
        zero_const: constants[0],
        tail_slope: slope,
        tail_intercept: intercept,
    })
}

pub(super) fn direct_call_leaf_may_deopt(leaf: DirectCallLeaf) -> bool {
    !matches!(
        leaf,
        DirectCallLeaf::Arg0AddConst(_)
            | DirectCallLeaf::EntryValidatedCapturedArg0AddConst { .. }
            | DirectCallLeaf::Arg0SubConst(_)
            | DirectCallLeaf::Arg0MulConst(_)
            | DirectCallLeaf::Arg0MulAddMod { .. }
            | DirectCallLeaf::Arg0AddArg1
            | DirectCallLeaf::Arg0Arg1AffineDiv { .. }
            | DirectCallLeaf::Arg0ArrayPushPop64
            | DirectCallLeaf::CapturedConstNumberSinkStore { .. }
            | DirectCallLeaf::CapturedAddArgStoreVoid { .. }
            | DirectCallLeaf::CapturedAdd3ArgStoreVoid { .. }
            | DirectCallLeaf::CapturedMaskedU8DecimalLenSinkStore { .. }
            | DirectCallLeaf::CapturedMaskedU4DecimalLenSinkStore { .. }
            | DirectCallLeaf::CapturedMaskedU10DecimalLenSinkStore { .. }
            | DirectCallLeaf::PredicateObjNum
            | DirectCallLeaf::PredicateNumObj
            | DirectCallLeaf::ScannerLineBreakPredicate
    )
}
