
use super::direct_call_facts::{
    OsrScalarReturnContract, OsrScalarStorebackContract, OsrTaggedRuntimePayloadEntryAbi,
};
use super::domain::LocalDomain;
use super::policy::env_flag_truthy;
use cranelift_codegen::ir::types::{F64, I64};
use cranelift_codegen::ir::{AbiParam, Signature};

pub(super) struct CraneliftEntrySignatureInputs<'a> {
    pub(super) proto_params: u16,
    pub(super) osr_mode: bool,
    pub(super) osr_scalar_payload_slots: &'a [usize],
    pub(super) osr_scalar_i64_payload: bool,
    pub(super) tagged_runtime_payload_entry_abi: Option<&'a OsrTaggedRuntimePayloadEntryAbi>,
    pub(super) scalar_return_contract: Option<&'a OsrScalarReturnContract>,
    pub(super) scalar_storeback_contract: Option<&'a OsrScalarStorebackContract>,
    pub(super) mixed_local_domains: Option<&'a [LocalDomain]>,
    pub(super) typed_array_metadata_abi_slot: Option<u16>,
    pub(super) packed_array_metadata_abi_slot: Option<u16>,
    pub(super) osr_scalar_single_return_slot: Option<usize>,
    pub(super) entry_this_object_payload: bool,
    pub(super) entry_object_param_slots: &'a [u16],

    pub(super) spectral_row_store_pair_entry: bool,
}

pub(super) fn osr_scalar_i64_payload_slots(
    payload_slots: &[usize],
    osr_scalar_i64_payload: bool,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Vec<usize> {
    payload_slots
        .iter()
        .copied()
        .filter(|slot| {
            scalar_return_contract.is_some_and(|contract| contract.i64_payload_slots.contains(slot))
                || scalar_storeback_contract.is_some_and(|contract| {
                    contract.i64_payload_slots.contains(slot)
                        || contract.object_payload_slots.contains(slot)
                        || contract.string_payload_slots.contains(slot)
                })
                || (osr_scalar_i64_payload
                    && mixed_local_domains
                        .is_some_and(|domains| domains[*slot] == LocalDomain::SafeI64))
        })
        .collect()
}

pub(super) fn populate_cranelift_entry_signature(
    signature: &mut Signature,
    inputs: CraneliftEntrySignatureInputs<'_>,
) {
    if inputs.osr_mode {
        if let Some(abi) = inputs.tagged_runtime_payload_entry_abi {
            populate_tagged_runtime_payload_entry_signature(signature, abi);
            return;
        }
        if !inputs.osr_scalar_payload_slots.is_empty() {
            let i64_payload_slots = osr_scalar_i64_payload_slots(
                inputs.osr_scalar_payload_slots,
                inputs.osr_scalar_i64_payload,
                inputs.scalar_return_contract,
                inputs.scalar_storeback_contract,
                inputs.mixed_local_domains,
            );
            for &slot in inputs.osr_scalar_payload_slots {
                let ty = if i64_payload_slots.contains(&slot) {
                    I64
                } else {
                    F64
                };
                signature.params.push(AbiParam::new(ty));
            }
            if inputs.typed_array_metadata_abi_slot.is_some() {
                signature.params.push(AbiParam::new(I64));
                signature.params.push(AbiParam::new(I64));
                signature.params.push(AbiParam::new(I64));
            }
            if inputs.packed_array_metadata_abi_slot.is_some() {
                signature.params.push(AbiParam::new(I64));
                signature.params.push(AbiParam::new(I64));
            }
            if inputs.osr_scalar_single_return_slot.is_none() {
                signature.params.push(AbiParam::new(I64));
            }
        } else {
            if inputs.entry_this_object_payload {
                signature.params.push(AbiParam::new(I64));
            }
            signature.params.push(AbiParam::new(I64));
        }
    } else if inputs.spectral_row_store_pair_entry {
        for _ in 0..5 {
            signature.params.push(AbiParam::new(I64));
        }
    } else if inputs.entry_this_object_payload {
        signature.params.push(AbiParam::new(I64));
        for _ in 0..inputs.proto_params {
            signature.params.push(AbiParam::new(F64));
        }
    } else if inputs.proto_params == 2 && inputs.entry_object_param_slots == [0] {
        signature.params.push(AbiParam::new(I64));
        signature.params.push(AbiParam::new(F64));
    } else if inputs.proto_params == 2 && inputs.entry_object_param_slots == [1] {
        signature.params.push(AbiParam::new(F64));
        signature.params.push(AbiParam::new(I64));
    } else if inputs.proto_params == 2 && inputs.entry_object_param_slots == [0, 1] {
        signature.params.push(AbiParam::new(I64));
        signature.params.push(AbiParam::new(I64));
    } else {
        for _ in 0..inputs.proto_params {
            signature.params.push(AbiParam::new(F64));
        }
    }
    signature.returns.push(AbiParam::new(F64));
}

pub(super) fn populate_tagged_runtime_payload_entry_signature(
    signature: &mut Signature,
    abi: &OsrTaggedRuntimePayloadEntryAbi,
) {
    debug_assert_eq!(abi.vector.lane_count, abi.vector.kinds.len());
    signature.params.push(AbiParam::new(I64));
    signature.params.push(AbiParam::new(I64));
    signature.params.push(AbiParam::new(I64));
    signature.params.push(AbiParam::new(I64));
    signature.returns.push(AbiParam::new(F64));
}

pub type JitFn0 = extern "C" fn() -> f64;
pub type JitFn1 = extern "C" fn(f64) -> f64;
pub type JitFn2 = extern "C" fn(f64, f64) -> f64;

pub type JitFn2ObjectSecond = extern "C" fn(f64, i64) -> f64;

pub type JitFn2ObjectFirst = extern "C" fn(i64, f64) -> f64;

pub type JitFn2ObjectPair = extern "C" fn(i64, i64) -> f64;

pub type JitFnSpectralRowStorePairPayload = extern "C" fn(i64, i64, i64, i64, i64) -> f64;
pub type JitFn3 = extern "C" fn(f64, f64, f64) -> f64;
pub type JitFn4 = extern "C" fn(f64, f64, f64, f64) -> f64;
pub type JitFnThis0 = extern "C" fn(i64) -> f64;
pub type JitFnThis1 = extern "C" fn(i64, f64) -> f64;
pub type JitFnThis2 = extern "C" fn(i64, f64, f64) -> f64;
pub type JitFnThis3 = extern "C" fn(i64, f64, f64, f64) -> f64;
pub type JitFnThis4 = extern "C" fn(i64, f64, f64, f64, f64) -> f64;

pub type JitFnOsr = extern "C" fn(*mut f64) -> f64;

pub type JitFnOsrTaggedRuntimePayload = extern "C" fn(*const f64, *const i64, i64, *mut f64) -> f64;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaggedCallableEntryStatus {
    Normal = 0,
    DeoptBeforeEffect = 1,
    Abrupt = 2,
}

impl TaggedCallableEntryStatus {
    pub fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Normal),
            1 => Some(Self::DeoptBeforeEffect),
            2 => Some(Self::Abrupt),
            _ => None,
        }
    }
}

pub type JitFnTaggedCallableEntry = unsafe extern "C" fn(*const *const u8, i64, *mut u8) -> i32;
pub type JitFnOsrThis = extern "C" fn(i64, *mut f64) -> f64;

pub type JitFnOsrScalar1 = extern "C" fn(f64, *mut f64) -> f64;
pub type JitFnOsrScalar2 = extern "C" fn(f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar3 = extern "C" fn(f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar4 = extern "C" fn(f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar5 = extern "C" fn(f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar6 = extern "C" fn(f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar7 = extern "C" fn(f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar8 = extern "C" fn(f64, f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar9 =
    extern "C" fn(f64, f64, f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar10 =
    extern "C" fn(f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar11 =
    extern "C" fn(f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar12 =
    extern "C" fn(f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar13 =
    extern "C" fn(f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalar15 = extern "C" fn(
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    *mut f64,
) -> f64;
pub type JitFnOsrScalar16 = extern "C" fn(
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    *mut f64,
) -> f64;
pub type JitFnOsrScalar17 = extern "C" fn(
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    *mut f64,
) -> f64;
pub type JitFnOsrScalarMixedI64Storeback3 = extern "C" fn(i64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback2ObjectHead = extern "C" fn(i64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback2StringHead = extern "C" fn(i64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback3StringHead = extern "C" fn(i64, f64, f64, *mut f64) -> f64;

pub type JitFnOsrScalarMixedI64Storeback3StringObjectHead =
    extern "C" fn(i64, i64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback3ObjectMiddle =
    extern "C" fn(f64, i64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback3StringTail = extern "C" fn(f64, f64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback4 = extern "C" fn(i64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback4ObjectSecond =
    extern "C" fn(f64, i64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback4ObjectPairHead =
    extern "C" fn(i64, i64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback4ObjectSeparated =
    extern "C" fn(i64, f64, i64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback4ObjectHeadStringTail =
    extern "C" fn(i64, f64, f64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback5 = extern "C" fn(f64, f64, f64, i64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback5StringHead =
    extern "C" fn(i64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback5ObjectHead =
    extern "C" fn(i64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback5ObjectSecondNoStoreback =
    extern "C" fn(f64, i64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback5ObjectStringMiddle =
    extern "C" fn(i64, f64, i64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback5ObjectHeadStringSecond =
    extern "C" fn(i64, i64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback5MapStringKey =
    extern "C" fn(f64, i64, f64, f64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback5StringPairObjectPair =
    extern "C" fn(i64, i64, i64, i64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback6 =
    extern "C" fn(f64, i64, f64, f64, i64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback6IdentifierKeyword =
    extern "C" fn(i64, i64, i64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback7 =
    extern "C" fn(f64, f64, f64, f64, i64, i64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback8 =
    extern "C" fn(f64, f64, f64, f64, f64, i64, i64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback8ObjectTripleMiddle =
    extern "C" fn(f64, f64, i64, i64, i64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback8ObjectPair =
    extern "C" fn(i64, f64, i64, f64, i64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback8F64Tail =
    extern "C" fn(f64, f64, f64, f64, f64, i64, i64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback9 =
    extern "C" fn(f64, f64, f64, f64, f64, f64, i64, i64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback12 =
    extern "C" fn(f64, i64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback12StringObjectHead =
    extern "C" fn(i64, i64, i64, i64, i64, f64, f64, f64, f64, f64, f64, f64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback13 =
    extern "C" fn(f64, i64, f64, f64, i64, i64, i64, f64, f64, f64, f64, f64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarMixedI64Storeback18 = extern "C" fn(
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    i64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    *mut f64,
) -> f64;
pub type JitFnOsrScalarMixedI64Storeback22 = extern "C" fn(
    i64,
    f64,
    i64,
    f64,
    i64,
    f64,
    f64,
    f64,
    f64,
    f64,
    i64,
    f64,
    i64,
    f64,
    i64,
    f64,
    i64,
    f64,
    i64,
    f64,
    i64,
    f64,
    *mut f64,
) -> f64;
pub type JitFnOsrScalarMixedI64Storeback23 = extern "C" fn(
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    i64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    *mut f64,
) -> f64;
pub type JitFnOsrScalarMixedI64Storeback24 = extern "C" fn(
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    i64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    *mut f64,
) -> f64;

pub type JitFnOsrScalarI64_2 = extern "C" fn(i64, i64, *mut f64) -> f64;
pub type JitFnOsrScalarI64_4 = extern "C" fn(i64, i64, i64, i64, *mut f64) -> f64;

pub type JitFnOsrScalarReturn2 = extern "C" fn(f64, f64) -> f64;
pub type JitFnOsrScalarReturn3 = extern "C" fn(f64, f64, f64) -> f64;
pub type JitFnOsrScalarReturn4 = extern "C" fn(f64, f64, f64, f64) -> f64;
pub type JitFnOsrScalarReturn9 = extern "C" fn(f64, f64, f64, f64, f64, f64, f64, f64, f64) -> f64;
pub type JitFnOsrTypedArrayMetaReturn9 =
    extern "C" fn(f64, f64, f64, f64, f64, f64, f64, f64, f64, i64, i64, i64) -> f64;
pub type JitFnOsrTypedArrayMetaMixedReturn9 =
    extern "C" fn(f64, i64, f64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> f64;
pub type JitFnOsrScalarI64Return2 = extern "C" fn(i64, i64) -> f64;
pub type JitFnOsrScalarI64Return3 = extern "C" fn(i64, i64, i64) -> f64;
pub type JitFnOsrScalarI64Return4 = extern "C" fn(i64, i64, i64, i64) -> f64;
pub type JitFnOsrScalarI64PackedMetaReturn3 = extern "C" fn(i64, i64, i64, i64, i64) -> f64;
pub type JitFnOsrScalarI64PackedMetaReturn4 = extern "C" fn(i64, i64, i64, i64, i64, i64) -> f64;

pub enum JitFn {

    Arity0(JitFn0),
    Arity1(JitFn1),
    Arity2(JitFn2),
    Arity2ObjectSecond(JitFn2ObjectSecond),
    Arity2ObjectFirst(JitFn2ObjectFirst),
    Arity2ObjectPair(JitFn2ObjectPair),

    SpectralRowStorePairPayload(JitFnSpectralRowStorePairPayload),
    Arity3(JitFn3),
    Arity4(JitFn4),

    ArityThis0(JitFnThis0),
    ArityThis1(JitFnThis1),
    ArityThis2(JitFnThis2),
    ArityThis3(JitFnThis3),
    ArityThis4(JitFnThis4),

    ArityOsr(JitFnOsr),
    ArityOsrTaggedRuntimePayload(JitFnOsrTaggedRuntimePayload),

    ArityOsrThis(JitFnOsrThis),
    ArityOsrScalar1(JitFnOsrScalar1),
    ArityOsrScalar2(JitFnOsrScalar2),
    ArityOsrScalar3(JitFnOsrScalar3),
    ArityOsrScalar4(JitFnOsrScalar4),
    ArityOsrScalar5(JitFnOsrScalar5),
    ArityOsrScalar6(JitFnOsrScalar6),
    ArityOsrScalar7(JitFnOsrScalar7),
    ArityOsrScalar8(JitFnOsrScalar8),
    ArityOsrScalar9(JitFnOsrScalar9),
    ArityOsrScalar10(JitFnOsrScalar10),
    ArityOsrScalar11(JitFnOsrScalar11),
    ArityOsrScalar12(JitFnOsrScalar12),
    ArityOsrScalar13(JitFnOsrScalar13),
    ArityOsrScalar15(JitFnOsrScalar15),
    ArityOsrScalar16(JitFnOsrScalar16),
    ArityOsrScalar17(JitFnOsrScalar17),
    ArityOsrScalarMixedI64Storeback2ObjectHead(JitFnOsrScalarMixedI64Storeback2ObjectHead),
    ArityOsrScalarMixedI64Storeback2StringHead(JitFnOsrScalarMixedI64Storeback2StringHead),
    ArityOsrScalarMixedI64Storeback3(JitFnOsrScalarMixedI64Storeback3),
    ArityOsrScalarMixedI64Storeback3StringHead(JitFnOsrScalarMixedI64Storeback3StringHead),
    ArityOsrScalarMixedI64Storeback3StringObjectHead(
        JitFnOsrScalarMixedI64Storeback3StringObjectHead,
    ),
    ArityOsrScalarMixedI64Storeback3ObjectMiddle(JitFnOsrScalarMixedI64Storeback3ObjectMiddle),
    ArityOsrScalarMixedI64Storeback3StringTail(JitFnOsrScalarMixedI64Storeback3StringTail),
    ArityOsrScalarMixedI64Storeback4(JitFnOsrScalarMixedI64Storeback4),
    ArityOsrScalarMixedI64Storeback4ObjectSecond(JitFnOsrScalarMixedI64Storeback4ObjectSecond),
    ArityOsrScalarMixedI64Storeback4ObjectPairHead(JitFnOsrScalarMixedI64Storeback4ObjectPairHead),
    ArityOsrScalarMixedI64Storeback4ObjectSeparated(
        JitFnOsrScalarMixedI64Storeback4ObjectSeparated,
    ),
    ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(
        JitFnOsrScalarMixedI64Storeback4ObjectHeadStringTail,
    ),
    ArityOsrScalarMixedI64Storeback5(JitFnOsrScalarMixedI64Storeback5),
    ArityOsrScalarMixedI64Storeback5StringHead(JitFnOsrScalarMixedI64Storeback5StringHead),
    ArityOsrScalarMixedI64Storeback5ObjectHead(JitFnOsrScalarMixedI64Storeback5ObjectHead),
    ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(
        JitFnOsrScalarMixedI64Storeback5ObjectSecondNoStoreback,
    ),
    ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(
        JitFnOsrScalarMixedI64Storeback5ObjectStringMiddle,
    ),
    ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(
        JitFnOsrScalarMixedI64Storeback5ObjectHeadStringSecond,
    ),
    ArityOsrScalarMixedI64Storeback5MapStringKey(JitFnOsrScalarMixedI64Storeback5MapStringKey),
    ArityOsrScalarMixedI64Storeback5StringPairObjectPair(
        JitFnOsrScalarMixedI64Storeback5StringPairObjectPair,
    ),
    ArityOsrScalarMixedI64Storeback6(JitFnOsrScalarMixedI64Storeback6),
    ArityOsrScalarMixedI64Storeback6IdentifierKeyword(
        JitFnOsrScalarMixedI64Storeback6IdentifierKeyword,
    ),
    ArityOsrScalarMixedI64Storeback7(JitFnOsrScalarMixedI64Storeback7),
    ArityOsrScalarMixedI64Storeback8(JitFnOsrScalarMixedI64Storeback8),
    ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(
        JitFnOsrScalarMixedI64Storeback8ObjectTripleMiddle,
    ),
    ArityOsrScalarMixedI64Storeback8ObjectPair(JitFnOsrScalarMixedI64Storeback8ObjectPair),
    ArityOsrScalarMixedI64Storeback8F64Tail(JitFnOsrScalarMixedI64Storeback8F64Tail),
    ArityOsrScalarMixedI64Storeback9(JitFnOsrScalarMixedI64Storeback9),
    ArityOsrScalarMixedI64Storeback12(JitFnOsrScalarMixedI64Storeback12),
    ArityOsrScalarMixedI64Storeback12StringObjectHead(
        JitFnOsrScalarMixedI64Storeback12StringObjectHead,
    ),
    ArityOsrScalarMixedI64Storeback13(JitFnOsrScalarMixedI64Storeback13),
    ArityOsrScalarMixedI64Storeback18(JitFnOsrScalarMixedI64Storeback18),
    ArityOsrScalarMixedI64Storeback22(JitFnOsrScalarMixedI64Storeback22),
    ArityOsrScalarMixedI64Storeback23(JitFnOsrScalarMixedI64Storeback23),
    ArityOsrScalarMixedI64Storeback24(JitFnOsrScalarMixedI64Storeback24),
    ArityOsrScalarI64_2(JitFnOsrScalarI64_2),
    ArityOsrScalarI64_4(JitFnOsrScalarI64_4),
    ArityOsrScalarReturn2(JitFnOsrScalarReturn2),
    ArityOsrScalarReturn3(JitFnOsrScalarReturn3),
    ArityOsrScalarReturn4(JitFnOsrScalarReturn4),
    ArityOsrScalarReturn9(JitFnOsrScalarReturn9),
    ArityOsrTypedArrayMetaReturn9(JitFnOsrTypedArrayMetaReturn9),
    ArityOsrTypedArrayMetaMixedReturn9(JitFnOsrTypedArrayMetaMixedReturn9),
    ArityOsrScalarI64Return2(JitFnOsrScalarI64Return2),
    ArityOsrScalarI64Return3(JitFnOsrScalarI64Return3),
    ArityOsrScalarI64Return4(JitFnOsrScalarI64Return4),
    ArityOsrScalarI64PackedMetaReturn3(JitFnOsrScalarI64PackedMetaReturn3),
    ArityOsrScalarI64PackedMetaReturn4(JitFnOsrScalarI64PackedMetaReturn4),
}

impl JitFn {
    pub fn call0(&self) -> f64 {
        match self {
            JitFn::Arity0(f) => f(),
            JitFn::Arity1(f) => f(0.0),
            JitFn::Arity2(f) => f(0.0, 0.0),
            JitFn::Arity2ObjectSecond(f) => f(0.0, 0),
            JitFn::Arity2ObjectFirst(f) => f(0, 0.0),
            JitFn::Arity2ObjectPair(_) | JitFn::SpectralRowStorePairPayload(_) => f64::NAN,
            JitFn::Arity3(f) => f(0.0, 0.0, 0.0),
            JitFn::Arity4(f) => f(0.0, 0.0, 0.0, 0.0),
            JitFn::ArityThis0(f) => f(0),
            JitFn::ArityThis1(f) => f(0, 0.0),
            JitFn::ArityThis2(f) => f(0, 0.0, 0.0),
            JitFn::ArityThis3(f) => f(0, 0.0, 0.0, 0.0),
            JitFn::ArityThis4(f) => f(0, 0.0, 0.0, 0.0, 0.0),
            JitFn::ArityOsr(f) => f(std::ptr::null_mut()),
            JitFn::ArityOsrTaggedRuntimePayload(_) => f64::NAN,
            JitFn::ArityOsrThis(f) => f(0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar1(f) => f(0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar2(f) => f(0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(f) => f(0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(f) => f(0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback3StringHead(f) => {
                f(0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(f) => {
                f(0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(f) => {
                f(0.0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringTail(f) => {
                f(0.0, 0.0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(f) => {
                f(0, 0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(f) => {
                f(0, 0.0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(f) => {
                f(0, 0.0, 0.0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalar3(f) => f(0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar4(f) => f(0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar5(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar6(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar7(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar8(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalar9(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar10(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar11(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar12(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(f) => f(
                0,
                0,
                0,
                0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar13(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar15(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar16(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar17(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarI64_2(f) => f(0, 0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarI64_4(f) => f(0, 0, 0, 0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarReturn2(f) => f(0.0, 0.0),
            JitFn::ArityOsrScalarReturn3(f) => f(0.0, 0.0, 0.0),
            JitFn::ArityOsrScalarReturn4(f) => f(0.0, 0.0, 0.0, 0.0),
            JitFn::ArityOsrScalarReturn9(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            JitFn::ArityOsrTypedArrayMetaReturn9(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0)
            }
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(f) => {
                f(0.0, 0, 0.0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
            }
            JitFn::ArityOsrScalarI64Return2(f) => f(0, 0),
            JitFn::ArityOsrScalarI64Return3(f) => f(0, 0, 0),
            JitFn::ArityOsrScalarI64Return4(f) => f(0, 0, 0, 0),
            JitFn::ArityOsrScalarI64PackedMetaReturn3(f) => f(0, 0, 0, 0, 0),
            JitFn::ArityOsrScalarI64PackedMetaReturn4(f) => f(0, 0, 0, 0, 0, 0),
            JitFn::ArityOsrScalarMixedI64Storeback3(f) => f(0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback4(f) => f(0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(f) => {
                f(0.0, 0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5(f) => {
                f(0.0, 0.0, 0.0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(f) => {
                f(0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(f) => {
                f(0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(f) => {
                f(0.0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(f) => {
                f(0, 0.0, 0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(f) => {
                f(0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(f) => {
                f(0.0, 0, 0.0, 0.0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(f) => {
                f(0, 0, 0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback6(f) => {
                f(0.0, 0, 0.0, 0.0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(f) => {
                f(0, 0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback7(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(f) => {
                f(0.0, 0.0, 0, 0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(f) => {
                f(0, 0.0, 0, 0.0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback9(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback12(f) => f(
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback13(f) => f(
                0.0,
                0,
                0.0,
                0.0,
                0,
                0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback18(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback22(f) => f(
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback23(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback24(f) => f(
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
        }
    }
    pub fn call1(&self, a: f64) -> f64 {
        match self {
            JitFn::Arity0(f) => f(),
            JitFn::Arity1(f) => f(a),
            JitFn::Arity2(f) => f(a, 0.0),
            JitFn::Arity2ObjectSecond(f) => f(a, 0),
            JitFn::Arity2ObjectFirst(f) => f(0, a),
            JitFn::Arity2ObjectPair(_) | JitFn::SpectralRowStorePairPayload(_) => f64::NAN,
            JitFn::Arity3(f) => f(a, 0.0, 0.0),
            JitFn::Arity4(f) => f(a, 0.0, 0.0, 0.0),
            JitFn::ArityThis0(f) => f(0),
            JitFn::ArityThis1(f) => f(0, a),
            JitFn::ArityThis2(f) => f(0, a, 0.0),
            JitFn::ArityThis3(f) => f(0, a, 0.0, 0.0),
            JitFn::ArityThis4(f) => f(0, a, 0.0, 0.0, 0.0),
            JitFn::ArityOsr(f) => f(std::ptr::null_mut()),
            JitFn::ArityOsrTaggedRuntimePayload(_) => f64::NAN,
            JitFn::ArityOsrThis(f) => f(0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar1(f) => f(a, std::ptr::null_mut()),
            JitFn::ArityOsrScalar2(f) => f(a, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(f) => f(0, a, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(f) => f(0, a, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback3StringHead(f) => {
                f(0, a, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(f) => {
                f(0, 0, a, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(f) => {
                f(a, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalar3(f) => f(a, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar4(f) => f(a, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar5(f) => f(a, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar6(f) => f(a, 0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar7(f) => f(a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar8(f) => {
                f(a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalar9(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar10(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar11(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar12(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(f) => f(
                0,
                0,
                0,
                0,
                0,
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar13(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar15(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar16(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar17(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarI64_2(f) => f(a as i64, 0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarI64_4(f) => f(a as i64, 0, 0, 0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarReturn2(f) => f(a, 0.0),
            JitFn::ArityOsrScalarReturn3(f) => f(a, 0.0, 0.0),
            JitFn::ArityOsrScalarReturn4(f) => f(a, 0.0, 0.0, 0.0),
            JitFn::ArityOsrScalarReturn9(f) => f(a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            JitFn::ArityOsrTypedArrayMetaReturn9(f) => {
                f(a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0)
            }
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(f) => f(a, 0, 0.0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            JitFn::ArityOsrScalarI64Return2(f) => f(a as i64, 0),
            JitFn::ArityOsrScalarI64Return3(f) => f(a as i64, 0, 0),
            JitFn::ArityOsrScalarI64Return4(f) => f(a as i64, 0, 0, 0),
            JitFn::ArityOsrScalarI64PackedMetaReturn3(f) => f(a as i64, 0, 0, 0, 0),
            JitFn::ArityOsrScalarI64PackedMetaReturn4(f) => f(a as i64, 0, 0, 0, 0, 0),
            JitFn::ArityOsrScalarMixedI64Storeback3(f) => {
                f(a as i64, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringTail(f) => {
                f(a, 0.0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4(f) => {
                f(a as i64, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(f) => {
                f(a, 0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(f) => {
                f(a as i64, 0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(f) => {
                f(0, a, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(f) => {
                f(a as i64, 0.0, 0.0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5(f) => {
                f(a, 0.0, 0.0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(f) => {
                f(a as i64, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(f) => {
                f(a as i64, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(f) => {
                f(a, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(f) => {
                f(a as i64, 0.0, 0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(f) => {
                f(a as i64, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(f) => {
                f(a, 0, 0.0, 0.0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(f) => {
                f(a as i64, 0, 0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback6(f) => {
                f(a, 0, 0.0, 0.0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(f) => {
                f(a as i64, 0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback7(f) => {
                f(a, 0.0, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8(f) => {
                f(a, 0.0, 0.0, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(f) => {
                f(a, 0.0, 0, 0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(f) => f(
                a as i64,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(f) => {
                f(a, 0.0, 0.0, 0.0, 0.0, 0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback9(f) => {
                f(a, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback12(f) => f(
                a,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback13(f) => f(
                a,
                0,
                0.0,
                0.0,
                0,
                0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback18(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback22(f) => f(
                a as i64,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback23(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback24(f) => f(
                a,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
        }
    }
    pub fn call_this1(&self, this_payload: i64, a: f64) -> f64 {
        match self {
            JitFn::ArityThis1(f) => f(this_payload, a),
            _ => self.call1(a),
        }
    }
    pub fn call_this0(&self, this_payload: i64) -> Option<f64> {
        match self {
            JitFn::ArityThis0(f) => Some(f(this_payload)),
            _ => None,
        }
    }
    pub fn call_this2(&self, this_payload: i64, a: f64, b: f64) -> Option<f64> {
        match self {
            JitFn::ArityThis2(f) => Some(f(this_payload, a, b)),
            _ => None,
        }
    }
    pub fn call_this3(&self, this_payload: i64, a: f64, b: f64, c: f64) -> Option<f64> {
        match self {
            JitFn::ArityThis3(f) => Some(f(this_payload, a, b, c)),
            _ => None,
        }
    }
    pub fn call_this4(&self, this_payload: i64, a: f64, b: f64, c: f64, d: f64) -> Option<f64> {
        match self {
            JitFn::ArityThis4(f) => Some(f(this_payload, a, b, c, d)),
            _ => None,
        }
    }

    pub fn call2_object_pair(
        &self,
        first_object_payload: i64,
        second_object_payload: i64,
    ) -> Option<f64> {
        match self {
            JitFn::Arity2ObjectPair(f) => Some(f(first_object_payload, second_object_payload)),
            _ => None,
        }
    }

    pub fn call_spectral_row_store_pair_payload(
        &self,
        read_object_payload: i64,
        write_object_payload: i64,
        read_data: i64,
        write_data: i64,
        common_length: i64,
    ) -> Option<f64> {
        match self {
            JitFn::SpectralRowStorePairPayload(f) => Some(f(
                read_object_payload,
                write_object_payload,
                read_data,
                write_data,
                common_length,
            )),
            _ => None,
        }
    }

    pub fn call2(&self, a: f64, b: f64) -> f64 {
        match self {
            JitFn::Arity0(f) => f(),
            JitFn::Arity1(f) => f(a),
            JitFn::Arity2(f) => f(a, b),
            JitFn::Arity2ObjectSecond(f) => f(a, 0),
            JitFn::Arity2ObjectFirst(f) => f(0, b),
            JitFn::Arity2ObjectPair(_) | JitFn::SpectralRowStorePairPayload(_) => f64::NAN,
            JitFn::Arity3(f) => f(a, b, 0.0),
            JitFn::Arity4(f) => f(a, b, 0.0, 0.0),
            JitFn::ArityThis0(f) => f(0),
            JitFn::ArityThis1(f) => f(0, a),
            JitFn::ArityThis2(f) => f(0, a, b),
            JitFn::ArityThis3(f) => f(0, a, b, 0.0),
            JitFn::ArityThis4(f) => f(0, a, b, 0.0, 0.0),
            JitFn::ArityOsr(f) => f(std::ptr::null_mut()),
            JitFn::ArityOsrTaggedRuntimePayload(_) => f64::NAN,
            JitFn::ArityOsrThis(f) => f(0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar1(f) => f(a, std::ptr::null_mut()),
            JitFn::ArityOsrScalar2(f) => f(a, b, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(f) => {
                f(a as i64, b, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(f) => {
                f(a as i64, b, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringHead(f) => {
                f(a as i64, b, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(f) => {
                f(a as i64, b as i64, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(f) => {
                f(a, b as i64, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringTail(f) => {
                f(a, b, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalar3(f) => f(a, b, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar4(f) => f(a, b, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar5(f) => f(a, b, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar6(f) => f(a, b, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar7(f) => f(a, b, 0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalar8(f) => {
                f(a, b, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalar9(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar10(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar11(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar12(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(f) => f(
                0,
                0,
                0,
                0,
                0,
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar13(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar15(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar16(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalar17(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarI64_2(f) => f(a as i64, b as i64, std::ptr::null_mut()),
            JitFn::ArityOsrScalarI64_4(f) => f(a as i64, b as i64, 0, 0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarReturn2(f) => f(a, b),
            JitFn::ArityOsrScalarReturn3(f) => f(a, b, 0.0),
            JitFn::ArityOsrScalarReturn4(f) => f(a, b, 0.0, 0.0),
            JitFn::ArityOsrScalarReturn9(f) => f(a, b, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            JitFn::ArityOsrTypedArrayMetaReturn9(f) => {
                f(a, b, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0)
            }
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(f) => {
                f(a, b as i64, 0.0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
            }
            JitFn::ArityOsrScalarI64Return2(f) => f(a as i64, b as i64),
            JitFn::ArityOsrScalarI64Return3(f) => f(a as i64, b as i64, 0),
            JitFn::ArityOsrScalarI64Return4(f) => f(a as i64, b as i64, 0, 0),
            JitFn::ArityOsrScalarI64PackedMetaReturn3(f) => f(a as i64, b as i64, 0, 0, 0),
            JitFn::ArityOsrScalarI64PackedMetaReturn4(f) => f(a as i64, b as i64, 0, 0, 0, 0),
            JitFn::ArityOsrScalarMixedI64Storeback3(f) => f(a as i64, b, 0.0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback4(f) => {
                f(a as i64, b, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(f) => {
                f(a, b as i64, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(f) => {
                f(a as i64, b as i64, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(f) => {
                f(a as i64, b, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(f) => {
                f(a as i64, b, 0.0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5(f) => f(a, b, 0.0, 0, 0, std::ptr::null_mut()),
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(f) => {
                f(a as i64, b, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(f) => {
                f(a as i64, b, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(f) => {
                f(a, b as i64, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(f) => {
                f(a as i64, b, 0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(f) => {
                f(a as i64, b as i64, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(f) => {
                f(a, b as i64, 0.0, 0.0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(f) => {
                f(a as i64, b as i64, 0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback6(f) => {
                f(a, b as i64, 0.0, 0.0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(f) => {
                f(a as i64, b as i64, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback7(f) => {
                f(a, b, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8(f) => {
                f(a, b, 0.0, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(f) => {
                f(a, b, 0, 0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(f) => {
                f(a as i64, b, 0, 0.0, 0, 0.0, 0.0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(f) => {
                f(a, b, 0.0, 0.0, 0.0, 0, 0, 0.0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback9(f) => {
                f(a, b, 0.0, 0.0, 0.0, 0.0, 0, 0, 0, std::ptr::null_mut())
            }
            JitFn::ArityOsrScalarMixedI64Storeback12(f) => f(
                a,
                b as i64,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback13(f) => f(
                a,
                b as i64,
                0.0,
                0.0,
                0,
                0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback18(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback22(f) => f(
                a as i64,
                b,
                0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback23(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
            JitFn::ArityOsrScalarMixedI64Storeback24(f) => f(
                a,
                b,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                std::ptr::null_mut(),
            ),
        }
    }

    pub fn call3(&self, a: f64, b: f64, c: f64) -> f64 {
        match self {
            JitFn::Arity0(f) => f(),
            JitFn::Arity1(f) => f(a),
            JitFn::Arity2(f) => f(a, b),
            JitFn::Arity2ObjectSecond(f) => f(a, 0),
            JitFn::Arity2ObjectFirst(f) => f(0, b),
            JitFn::Arity2ObjectPair(_) | JitFn::SpectralRowStorePairPayload(_) => f64::NAN,
            JitFn::Arity3(f) => f(a, b, c),
            JitFn::Arity4(f) => f(a, b, c, 0.0),
            JitFn::ArityThis0(f) => f(0),
            JitFn::ArityThis1(f) => f(0, a),
            JitFn::ArityThis2(f) => f(0, a, b),
            JitFn::ArityThis3(f) => f(0, a, b, c),
            JitFn::ArityThis4(f) => f(0, a, b, c, 0.0),
            JitFn::ArityOsrScalar3(f) => f(a, b, c, std::ptr::null_mut()),
            _ => self.call2(a, b),
        }
    }

    pub fn call4(&self, a: f64, b: f64, c: f64, d: f64) -> f64 {
        match self {
            JitFn::Arity0(f) => f(),
            JitFn::Arity1(f) => f(a),
            JitFn::Arity2(f) => f(a, b),
            JitFn::Arity2ObjectSecond(f) => f(a, 0),
            JitFn::Arity2ObjectFirst(f) => f(0, b),
            JitFn::Arity2ObjectPair(_) | JitFn::SpectralRowStorePairPayload(_) => f64::NAN,
            JitFn::Arity3(f) => f(a, b, c),
            JitFn::Arity4(f) => f(a, b, c, d),
            JitFn::ArityThis0(f) => f(0),
            JitFn::ArityThis1(f) => f(0, a),
            JitFn::ArityThis2(f) => f(0, a, b),
            JitFn::ArityThis3(f) => f(0, a, b, c),
            JitFn::ArityThis4(f) => f(0, a, b, c, d),
            JitFn::ArityOsrScalar4(f) => f(a, b, c, d, std::ptr::null_mut()),
            _ => self.call3(a, b, c),
        }
    }

    pub fn call_osr(&self, arr_ptr: *mut f64) -> f64 {
        match self {
            JitFn::ArityOsrTaggedRuntimePayload(_) => f64::NAN,
            JitFn::Arity0(f) => f(),
            JitFn::Arity1(f) => f(0.0),
            JitFn::Arity2(f) => f(0.0, 0.0),
            JitFn::Arity2ObjectSecond(f) => f(0.0, 0),
            JitFn::Arity2ObjectFirst(f) => f(0, 0.0),
            JitFn::Arity2ObjectPair(_) | JitFn::SpectralRowStorePairPayload(_) => f64::NAN,
            JitFn::Arity3(f) => f(0.0, 0.0, 0.0),
            JitFn::Arity4(f) => f(0.0, 0.0, 0.0, 0.0),
            JitFn::ArityThis0(f) => f(0),
            JitFn::ArityThis1(f) => f(0, 0.0),
            JitFn::ArityThis2(f) => f(0, 0.0, 0.0),
            JitFn::ArityThis3(f) => f(0, 0.0, 0.0, 0.0),
            JitFn::ArityThis4(f) => f(0, 0.0, 0.0, 0.0, 0.0),
            JitFn::ArityOsr(f) => f(arr_ptr),
            JitFn::ArityOsrThis(f) => f(0, arr_ptr),
            JitFn::ArityOsrScalar1(f) => f(0.0, arr_ptr),
            JitFn::ArityOsrScalar2(f) => f(0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(f) => f(0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(f) => f(0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback3StringHead(f) => f(0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(f) => f(0, 0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(f) => f(0.0, 0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback3StringTail(f) => f(0.0, 0.0, 0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(f) => f(0, 0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(f) => f(0, 0.0, 0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(f) => {
                f(0, 0.0, 0.0, 0, arr_ptr)
            }
            JitFn::ArityOsrScalar3(f) => f(0.0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalar4(f) => f(0.0, 0.0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalar5(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalar6(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalar7(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalar8(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalar9(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalar10(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalar11(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalar12(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(f) => {
                f(0, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalar13(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalar15(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalar16(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                arr_ptr,
            ),
            JitFn::ArityOsrScalar17(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalarI64_2(f) => f(0, 0, arr_ptr),
            JitFn::ArityOsrScalarI64_4(f) => f(0, 0, 0, 0, arr_ptr),
            JitFn::ArityOsrScalarReturn2(f) => f(0.0, 0.0),
            JitFn::ArityOsrScalarReturn3(f) => f(0.0, 0.0, 0.0),
            JitFn::ArityOsrScalarReturn4(f) => f(0.0, 0.0, 0.0, 0.0),
            JitFn::ArityOsrScalarReturn9(f) => f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            JitFn::ArityOsrTypedArrayMetaReturn9(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0)
            }
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(f) => {
                f(0.0, 0, 0.0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
            }
            JitFn::ArityOsrScalarI64Return2(f) => f(0, 0),
            JitFn::ArityOsrScalarI64Return3(f) => f(0, 0, 0),
            JitFn::ArityOsrScalarI64Return4(f) => f(0, 0, 0, 0),
            JitFn::ArityOsrScalarI64PackedMetaReturn3(f) => f(0, 0, 0, 0, 0),
            JitFn::ArityOsrScalarI64PackedMetaReturn4(f) => f(0, 0, 0, 0, 0, 0),
            JitFn::ArityOsrScalarMixedI64Storeback3(f) => f(0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback4(f) => f(0, 0.0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(f) => f(0.0, 0, 0.0, 0.0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback5(f) => f(0.0, 0.0, 0.0, 0, 0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(f) => {
                f(0, 0.0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(f) => {
                f(0, 0.0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(f) => {
                f(0.0, 0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(f) => {
                f(0, 0.0, 0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(f) => {
                f(0, 0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(f) => {
                f(0.0, 0, 0.0, 0.0, 0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(f) => {
                f(0, 0, 0, 0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback6(f) => f(0.0, 0, 0.0, 0.0, 0, 0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(f) => {
                f(0, 0, 0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback7(f) => f(0.0, 0.0, 0.0, 0.0, 0, 0, 0, arr_ptr),
            JitFn::ArityOsrScalarMixedI64Storeback8(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(f) => {
                f(0.0, 0.0, 0, 0, 0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(f) => {
                f(0, 0.0, 0, 0.0, 0, 0.0, 0.0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0.0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback9(f) => {
                f(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0, 0, arr_ptr)
            }
            JitFn::ArityOsrScalarMixedI64Storeback12(f) => f(
                0.0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalarMixedI64Storeback13(f) => f(
                0.0, 0, 0.0, 0.0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, arr_ptr,
            ),
            JitFn::ArityOsrScalarMixedI64Storeback18(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalarMixedI64Storeback22(f) => f(
                0, 0.0, 0, 0.0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0.0, 0, 0.0, 0, 0.0, 0, 0.0, 0, 0.0,
                0, 0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalarMixedI64Storeback23(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr,
            ),
            JitFn::ArityOsrScalarMixedI64Storeback24(f) => f(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, arr_ptr,
            ),
        }
    }

    pub fn call_osr_this(&self, this_payload: i64, arr_ptr: *mut f64) -> f64 {
        match self {
            JitFn::ArityOsrTaggedRuntimePayload(_) => f64::NAN,
            JitFn::ArityOsrThis(f) => f(this_payload, arr_ptr),
            _ => self.call_osr(arr_ptr),
        }
    }

    pub fn call_osr_tagged_runtime_payload(
        &self,
        f64_payload: &[f64],
        i64_payload: &[i64],
        out_ptr: *mut f64,
    ) -> Option<f64> {
        match self {
            JitFn::ArityOsrTaggedRuntimePayload(f) if f64_payload.len() == i64_payload.len() => {
                Some(f(
                    f64_payload.as_ptr(),
                    i64_payload.as_ptr(),
                    i64::try_from(f64_payload.len()).ok()?,
                    out_ptr,
                ))
            }
            _ => None,
        }
    }

    pub fn call_osr_scalar(&self, payload: &[f64], out_ptr: *mut f64) -> Option<f64> {
        match self {
            JitFn::ArityOsrScalar1(f) if payload.len() == 1 => Some(f(payload[0], out_ptr)),
            JitFn::ArityOsrScalar2(f) if payload.len() == 2 => {
                Some(f(payload[0], payload[1], out_ptr))
            }
            JitFn::ArityOsrScalar3(f) if payload.len() == 3 => {
                Some(f(payload[0], payload[1], payload[2], out_ptr))
            }
            JitFn::ArityOsrScalar4(f) if payload.len() == 4 => {
                Some(f(payload[0], payload[1], payload[2], payload[3], out_ptr))
            }
            JitFn::ArityOsrScalar5(f) if payload.len() == 5 => Some(f(
                payload[0], payload[1], payload[2], payload[3], payload[4], out_ptr,
            )),
            JitFn::ArityOsrScalar6(f) if payload.len() == 6 => Some(f(
                payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], out_ptr,
            )),
            JitFn::ArityOsrScalar7(f) if payload.len() == 7 => Some(f(
                payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
                out_ptr,
            )),
            JitFn::ArityOsrScalar8(f) if payload.len() == 8 => Some(f(
                payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
                payload[7], out_ptr,
            )),
            JitFn::ArityOsrScalar9(f) if payload.len() == 9 => Some(f(
                payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
                payload[7], payload[8], out_ptr,
            )),
            JitFn::ArityOsrScalar10(f) if payload.len() == 10 => Some(f(
                payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
                payload[7], payload[8], payload[9], out_ptr,
            )),
            JitFn::ArityOsrScalar11(f) if payload.len() == 11 => Some(f(
                payload[0],
                payload[1],
                payload[2],
                payload[3],
                payload[4],
                payload[5],
                payload[6],
                payload[7],
                payload[8],
                payload[9],
                payload[10],
                out_ptr,
            )),
            JitFn::ArityOsrScalar12(f) if payload.len() == 12 => Some(f(
                payload[0],
                payload[1],
                payload[2],
                payload[3],
                payload[4],
                payload[5],
                payload[6],
                payload[7],
                payload[8],
                payload[9],
                payload[10],
                payload[11],
                out_ptr,
            )),
            JitFn::ArityOsrScalar13(f) if payload.len() == 13 => Some(f(
                payload[0],
                payload[1],
                payload[2],
                payload[3],
                payload[4],
                payload[5],
                payload[6],
                payload[7],
                payload[8],
                payload[9],
                payload[10],
                payload[11],
                payload[12],
                out_ptr,
            )),
            JitFn::ArityOsrScalar15(f) if payload.len() == 15 => Some(f(
                payload[0],
                payload[1],
                payload[2],
                payload[3],
                payload[4],
                payload[5],
                payload[6],
                payload[7],
                payload[8],
                payload[9],
                payload[10],
                payload[11],
                payload[12],
                payload[13],
                payload[14],
                out_ptr,
            )),
            JitFn::ArityOsrScalar16(f) if payload.len() == 16 => Some(f(
                payload[0],
                payload[1],
                payload[2],
                payload[3],
                payload[4],
                payload[5],
                payload[6],
                payload[7],
                payload[8],
                payload[9],
                payload[10],
                payload[11],
                payload[12],
                payload[13],
                payload[14],
                payload[15],
                out_ptr,
            )),
            JitFn::ArityOsrScalar17(f) if payload.len() == 17 => Some(f(
                payload[0],
                payload[1],
                payload[2],
                payload[3],
                payload[4],
                payload[5],
                payload[6],
                payload[7],
                payload[8],
                payload[9],
                payload[10],
                payload[11],
                payload[12],
                payload[13],
                payload[14],
                payload[15],
                payload[16],
                out_ptr,
            )),
            _ => None,
        }
    }

    pub fn call_osr_scalar_return(&self, payload: &[f64]) -> Option<f64> {
        match self {
            JitFn::ArityOsrScalarReturn2(f) if payload.len() == 2 => {
                Some(f(payload[0], payload[1]))
            }
            JitFn::ArityOsrScalarReturn3(f) if payload.len() == 3 => {
                Some(f(payload[0], payload[1], payload[2]))
            }
            JitFn::ArityOsrScalarReturn4(f) if payload.len() == 4 => {
                Some(f(payload[0], payload[1], payload[2], payload[3]))
            }
            JitFn::ArityOsrScalarReturn9(f) if payload.len() == 9 => Some(f(
                payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
                payload[7], payload[8],
            )),
            _ => None,
        }
    }

    pub fn call_osr_typed_array_meta_return(
        &self,
        payload: &[f64],
        meta: (i64, i64, i64),
    ) -> Option<f64> {
        match self {
            JitFn::ArityOsrTypedArrayMetaReturn9(f) if payload.len() == 9 => Some(f(
                payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
                payload[7], payload[8], meta.0, meta.1, meta.2,
            )),
            _ => None,
        }
    }

    pub fn call_osr_typed_array_meta_mixed_return(
        &self,
        payload: &[f64],
        i64_payload: &[i64],
        meta: (i64, i64, i64),
    ) -> Option<f64> {
        match self {
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(f)
                if payload.len() == 9 && i64_payload.len() == 9 =>
            {
                Some(f(
                    payload[0],
                    i64_payload[1],
                    payload[2],
                    i64_payload[3],
                    i64_payload[4],
                    i64_payload[5],
                    i64_payload[6],
                    i64_payload[7],
                    i64_payload[8],
                    meta.0,
                    meta.1,
                    meta.2,
                ))
            }
            _ => None,
        }
    }

    pub fn call_osr_scalar_i64_return(&self, payload: &[i64]) -> Option<f64> {
        match self {
            JitFn::ArityOsrScalarI64Return2(f) if payload.len() == 2 => {
                Some(f(payload[0], payload[1]))
            }
            JitFn::ArityOsrScalarI64Return3(f) if payload.len() == 3 => {
                Some(f(payload[0], payload[1], payload[2]))
            }
            JitFn::ArityOsrScalarI64Return4(f) if payload.len() == 4 => {
                Some(f(payload[0], payload[1], payload[2], payload[3]))
            }
            _ => None,
        }
    }

    pub fn call_osr_scalar_i64_packed_meta_return(
        &self,
        payload: &[i64],
        meta: (i64, i64),
    ) -> Option<f64> {
        match self {
            JitFn::ArityOsrScalarI64PackedMetaReturn3(f) if payload.len() == 3 => {
                Some(f(payload[0], payload[1], payload[2], meta.0, meta.1))
            }
            JitFn::ArityOsrScalarI64PackedMetaReturn4(f) if payload.len() == 4 => Some(f(
                payload[0], payload[1], payload[2], payload[3], meta.0, meta.1,
            )),
            _ => None,
        }
    }

    pub fn call_osr_scalar_i64(&self, payload: &[i64], out_ptr: *mut f64) -> Option<f64> {
        match self {
            JitFn::ArityOsrScalarI64_2(f) if payload.len() == 2 => {
                Some(f(payload[0], payload[1], out_ptr))
            }
            JitFn::ArityOsrScalarI64_4(f) if payload.len() == 4 => {
                Some(f(payload[0], payload[1], payload[2], payload[3], out_ptr))
            }
            _ => None,
        }
    }

    pub fn call_osr_scalar_mixed_i64_storeback(
        &self,
        payload: &[f64],
        i64_payload: &[i64],
        out_ptr: *mut f64,
    ) -> Option<f64> {
        match self {
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(f)
                if payload.len() == 2 && i64_payload.len() == 2 =>
            {
                Some(f(i64_payload[0], payload[1], out_ptr))
            }
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(f)
                if payload.len() == 2 && i64_payload.len() == 2 =>
            {
                Some(f(i64_payload[0], payload[1], out_ptr))
            }
            JitFn::ArityOsrScalarMixedI64Storeback3(f)
            | JitFn::ArityOsrScalarMixedI64Storeback3StringHead(f)
                if payload.len() == 3 && i64_payload.len() == 3 =>
            {
                Some(f(i64_payload[0], payload[1], payload[2], out_ptr))
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(f)
                if payload.len() == 3 && i64_payload.len() == 3 =>
            {
                Some(f(i64_payload[0], i64_payload[1], payload[2], out_ptr))
            }
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(f)
                if payload.len() == 3 && i64_payload.len() == 3 =>
            {
                Some(f(payload[0], i64_payload[1], payload[2], out_ptr))
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringTail(f)
                if payload.len() == 3 && i64_payload.len() == 3 =>
            {
                Some(f(payload[0], payload[1], i64_payload[2], out_ptr))
            }
            JitFn::ArityOsrScalarMixedI64Storeback4(f)
                if payload.len() == 4 && i64_payload.len() == 4 =>
            {
                Some(f(
                    i64_payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(f)
                if payload.len() == 4 && i64_payload.len() == 4 =>
            {
                Some(f(
                    payload[0],
                    i64_payload[1],
                    payload[2],
                    payload[3],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(f)
                if payload.len() == 4 && i64_payload.len() == 4 =>
            {
                Some(f(
                    i64_payload[0],
                    i64_payload[1],
                    payload[2],
                    payload[3],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(f)
                if payload.len() == 4 && i64_payload.len() == 4 =>
            {
                Some(f(
                    i64_payload[0],
                    payload[1],
                    i64_payload[2],
                    payload[3],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(f)
                if payload.len() == 4 && i64_payload.len() == 4 =>
            {
                Some(f(
                    i64_payload[0],
                    payload[1],
                    payload[2],
                    i64_payload[3],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback5(f)
                if payload.len() == 5 && i64_payload.len() == 5 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    payload[2],
                    i64_payload[3],
                    i64_payload[4],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(f)
                if payload.len() == 5 && i64_payload.len() == 5 =>
            {
                let progress_probe =
                    env_flag_truthy("CRUFT_LEJIT_SITE538_GENERATED_BODY_PROGRESS_WITNESS");
                if progress_probe {
                    eprintln!(
                        "[site538-generated-body-progress] phase=jitfn-precall variant=ArityOsrScalarMixedI64Storeback5StringHead payload={payload:?} i64_payload={i64_payload:?} out_ptr={out_ptr:p} execute=true next=P-LEJIT-ACORN-MICRO-SITE538-GENERATED-BODY-PROGRESS-WITNESS-2026-09-17"
                    );
                }
                let result = f(
                    i64_payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    out_ptr,
                );
                if progress_probe {
                    let out_preview = unsafe {
                        if out_ptr.is_null() {
                            Vec::new()
                        } else {
                            std::slice::from_raw_parts(out_ptr, 1).to_vec()
                        }
                    };
                    eprintln!(
                        "[site538-generated-body-progress] phase=jitfn-postcall variant=ArityOsrScalarMixedI64Storeback5StringHead result={result} out_preview={out_preview:?} execute=true next=P-LEJIT-ACORN-MICRO-SITE538-GENERATED-BODY-PROGRESS-WITNESS-2026-09-17"
                    );
                }
                Some(result)
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(f)
                if payload.len() == 5 && i64_payload.len() == 5 =>
            {
                Some(f(
                    i64_payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(f)
                if payload.len() == 5 && i64_payload.len() == 5 =>
            {
                Some(f(
                    payload[0],
                    i64_payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(f)
                if payload.len() == 5 && i64_payload.len() == 5 =>
            {
                Some(f(
                    i64_payload[0],
                    payload[1],
                    i64_payload[2],
                    payload[3],
                    payload[4],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(f)
                if payload.len() == 5 && i64_payload.len() == 5 =>
            {
                Some(f(
                    i64_payload[0],
                    i64_payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(f)
                if payload.len() == 5 && i64_payload.len() == 5 =>
            {
                Some(f(
                    payload[0],
                    i64_payload[1],
                    payload[2],
                    payload[3],
                    i64_payload[4],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(f)
                if payload.len() == 5 && i64_payload.len() == 5 =>
            {
                Some(f(
                    i64_payload[0],
                    i64_payload[1],
                    i64_payload[2],
                    i64_payload[3],
                    payload[4],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback6(f)
                if payload.len() == 6 && i64_payload.len() == 6 =>
            {
                Some(f(
                    payload[0],
                    i64_payload[1],
                    payload[2],
                    payload[3],
                    i64_payload[4],
                    i64_payload[5],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(f)
                if payload.len() == 6 && i64_payload.len() == 6 =>
            {
                Some(f(
                    i64_payload[0],
                    i64_payload[1],
                    i64_payload[2],
                    payload[3],
                    payload[4],
                    payload[5],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback7(f)
                if payload.len() == 7 && i64_payload.len() == 7 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    i64_payload[4],
                    i64_payload[5],
                    i64_payload[6],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback8(f)
                if payload.len() == 8 && i64_payload.len() == 8 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    i64_payload[5],
                    i64_payload[6],
                    i64_payload[7],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(f)
                if payload.len() == 8 && i64_payload.len() == 8 =>
            {
                Some(f(
                    i64_payload[0],
                    payload[1],
                    i64_payload[2],
                    payload[3],
                    i64_payload[4],
                    payload[5],
                    payload[6],
                    payload[7],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(f)
                if payload.len() == 8 && i64_payload.len() == 8 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    i64_payload[2],
                    i64_payload[3],
                    i64_payload[4],
                    payload[5],
                    payload[6],
                    payload[7],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(f)
                if payload.len() == 8 && i64_payload.len() == 8 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    i64_payload[5],
                    i64_payload[6],
                    payload[7],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback9(f)
                if payload.len() == 9 && i64_payload.len() == 9 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    payload[5],
                    i64_payload[6],
                    i64_payload[7],
                    i64_payload[8],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback12(f)
                if payload.len() == 12 && i64_payload.len() == 12 =>
            {
                Some(f(
                    payload[0],
                    i64_payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    payload[5],
                    payload[6],
                    payload[7],
                    payload[8],
                    payload[9],
                    payload[10],
                    payload[11],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(f)
                if payload.len() == 12 && i64_payload.len() == 12 =>
            {
                Some(f(
                    i64_payload[0],
                    i64_payload[1],
                    i64_payload[2],
                    i64_payload[3],
                    i64_payload[4],
                    payload[5],
                    payload[6],
                    payload[7],
                    payload[8],
                    payload[9],
                    payload[10],
                    payload[11],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback13(f)
                if payload.len() == 13 && i64_payload.len() == 13 =>
            {
                Some(f(
                    payload[0],
                    i64_payload[1],
                    payload[2],
                    payload[3],
                    i64_payload[4],
                    i64_payload[5],
                    i64_payload[6],
                    payload[7],
                    payload[8],
                    payload[9],
                    payload[10],
                    payload[11],
                    i64_payload[12],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback18(f)
                if payload.len() == 18 && i64_payload.len() == 18 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    payload[5],
                    payload[6],
                    payload[7],
                    i64_payload[8],
                    payload[9],
                    payload[10],
                    payload[11],
                    payload[12],
                    payload[13],
                    payload[14],
                    payload[15],
                    payload[16],
                    payload[17],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback22(f)
                if payload.len() == 22 && i64_payload.len() == 22 =>
            {
                Some(f(
                    i64_payload[0],
                    payload[1],
                    i64_payload[2],
                    payload[3],
                    i64_payload[4],
                    payload[5],
                    payload[6],
                    payload[7],
                    payload[8],
                    payload[9],
                    i64_payload[10],
                    payload[11],
                    i64_payload[12],
                    payload[13],
                    i64_payload[14],
                    payload[15],
                    i64_payload[16],
                    payload[17],
                    i64_payload[18],
                    payload[19],
                    i64_payload[20],
                    payload[21],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback23(f)
                if payload.len() == 23 && i64_payload.len() == 23 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    payload[5],
                    payload[6],
                    payload[7],
                    payload[8],
                    i64_payload[9],
                    payload[10],
                    payload[11],
                    payload[12],
                    payload[13],
                    payload[14],
                    payload[15],
                    payload[16],
                    payload[17],
                    payload[18],
                    payload[19],
                    payload[20],
                    payload[21],
                    payload[22],
                    out_ptr,
                ))
            }
            JitFn::ArityOsrScalarMixedI64Storeback24(f)
                if payload.len() == 24 && i64_payload.len() == 24 =>
            {
                Some(f(
                    payload[0],
                    payload[1],
                    payload[2],
                    payload[3],
                    payload[4],
                    payload[5],
                    payload[6],
                    payload[7],
                    payload[8],
                    payload[9],
                    i64_payload[10],
                    payload[11],
                    payload[12],
                    payload[13],
                    payload[14],
                    payload[15],
                    payload[16],
                    payload[17],
                    payload[18],
                    payload[19],
                    payload[20],
                    payload[21],
                    payload[22],
                    payload[23],
                    out_ptr,
                ))
            }
            _ => None,
        }
    }

    pub fn osr_scalar_arity(&self) -> Option<usize> {
        match self {
            JitFn::ArityOsrScalar1(_) => Some(1),
            JitFn::ArityOsrScalar2(_) => Some(2),
            JitFn::ArityOsrScalar3(_) => Some(3),
            JitFn::ArityOsrScalar4(_) => Some(4),
            JitFn::ArityOsrScalar5(_) => Some(5),
            JitFn::ArityOsrScalar6(_) => Some(6),
            JitFn::ArityOsrScalar7(_) => Some(7),
            JitFn::ArityOsrScalar8(_) => Some(8),
            JitFn::ArityOsrScalar9(_) => Some(9),
            JitFn::ArityOsrScalar10(_) => Some(10),
            JitFn::ArityOsrScalar11(_) => Some(11),
            JitFn::ArityOsrScalar12(_) => Some(12),
            JitFn::ArityOsrScalar13(_) => Some(13),
            JitFn::ArityOsrScalar15(_) => Some(15),
            JitFn::ArityOsrScalar16(_) => Some(16),
            JitFn::ArityOsrScalar17(_) => Some(17),
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(_) => Some(2),
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(_) => Some(2),
            JitFn::ArityOsrScalarMixedI64Storeback3StringHead(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback5(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback6(_) => Some(6),
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(_) => Some(6),
            JitFn::ArityOsrScalarMixedI64Storeback7(_) => Some(7),
            JitFn::ArityOsrScalarMixedI64Storeback8(_) => Some(8),
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(_) => Some(8),
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(_) => Some(8),
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(_) => Some(8),
            JitFn::ArityOsrScalarMixedI64Storeback9(_) => Some(9),
            JitFn::ArityOsrScalarMixedI64Storeback12(_) => Some(12),
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(_) => Some(12),
            JitFn::ArityOsrScalarMixedI64Storeback13(_) => Some(13),
            JitFn::ArityOsrScalarMixedI64Storeback18(_) => Some(18),
            JitFn::ArityOsrScalarMixedI64Storeback22(_) => Some(22),
            JitFn::ArityOsrScalarMixedI64Storeback23(_) => Some(23),
            JitFn::ArityOsrScalarMixedI64Storeback24(_) => Some(24),
            JitFn::ArityOsrScalarMixedI64Storeback3(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback4(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(_) => Some(4),
            JitFn::ArityOsrScalarI64_2(_) => Some(2),
            JitFn::ArityOsrScalarI64_4(_) => Some(4),
            JitFn::ArityOsrScalarReturn2(_) => Some(2),
            JitFn::ArityOsrScalarReturn3(_) => Some(3),
            JitFn::ArityOsrScalarReturn4(_) => Some(4),
            JitFn::ArityOsrScalarReturn9(_) => Some(9),
            JitFn::ArityOsrTypedArrayMetaReturn9(_) => Some(9),
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(_) => Some(9),
            JitFn::ArityOsrScalarI64Return2(_) => Some(2),
            JitFn::ArityOsrScalarI64Return3(_) => Some(3),
            JitFn::ArityOsrScalarI64Return4(_) => Some(4),
            JitFn::ArityOsrScalarI64PackedMetaReturn3(_) => Some(3),
            JitFn::ArityOsrScalarI64PackedMetaReturn4(_) => Some(4),
            _ => None,
        }
    }

    pub fn osr_scalar_mixed_i64_arity(&self) -> Option<usize> {
        match self {
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(_) => Some(2),
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(_) => Some(2),
            JitFn::ArityOsrScalarMixedI64Storeback3(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback3StringHead(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback3StringTail(_) => Some(3),
            JitFn::ArityOsrScalarMixedI64Storeback4(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(_) => Some(4),
            JitFn::ArityOsrScalarMixedI64Storeback5(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(_) => Some(5),
            JitFn::ArityOsrScalarMixedI64Storeback6(_) => Some(6),
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(_) => Some(6),
            JitFn::ArityOsrScalarMixedI64Storeback7(_) => Some(7),
            JitFn::ArityOsrScalarMixedI64Storeback8(_) => Some(8),
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(_) => Some(8),
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(_) => Some(8),
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(_) => Some(8),
            JitFn::ArityOsrScalarMixedI64Storeback9(_) => Some(9),
            JitFn::ArityOsrScalarMixedI64Storeback12(_) => Some(12),
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(_) => Some(12),
            JitFn::ArityOsrScalarMixedI64Storeback13(_) => Some(13),
            JitFn::ArityOsrScalarMixedI64Storeback18(_) => Some(18),
            JitFn::ArityOsrScalarMixedI64Storeback22(_) => Some(22),
            JitFn::ArityOsrScalarMixedI64Storeback23(_) => Some(23),
            JitFn::ArityOsrScalarMixedI64Storeback24(_) => Some(24),
            _ => None,
        }
    }

    pub fn is_osr_scalar_mixed_i64_storeback5_map_string_key(&self) -> bool {
        matches!(self, JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(_))
    }

    pub fn osr_scalar_i64_arity(&self) -> Option<usize> {
        match self {
            JitFn::ArityOsrScalarI64_2(_) => Some(2),
            JitFn::ArityOsrScalarI64_4(_) => Some(4),
            JitFn::ArityOsrScalarI64Return2(_) => Some(2),
            JitFn::ArityOsrScalarI64Return3(_) => Some(3),
            JitFn::ArityOsrScalarI64Return4(_) => Some(4),
            JitFn::ArityOsrScalarI64PackedMetaReturn3(_) => Some(3),
            JitFn::ArityOsrScalarI64PackedMetaReturn4(_) => Some(4),
            _ => None,
        }
    }

    pub fn osr_scalar_single_return_arity(&self) -> Option<usize> {
        match self {
            JitFn::ArityOsrScalarReturn2(_) => Some(2),
            JitFn::ArityOsrScalarReturn3(_) => Some(3),
            JitFn::ArityOsrScalarReturn4(_) => Some(4),
            JitFn::ArityOsrScalarReturn9(_) => Some(9),
            JitFn::ArityOsrTypedArrayMetaReturn9(_) => Some(9),
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(_) => Some(9),
            JitFn::ArityOsrScalarI64Return2(_) => Some(2),
            JitFn::ArityOsrScalarI64Return3(_) => Some(3),
            JitFn::ArityOsrScalarI64Return4(_) => Some(4),
            JitFn::ArityOsrScalarI64PackedMetaReturn3(_) => Some(3),
            JitFn::ArityOsrScalarI64PackedMetaReturn4(_) => Some(4),
            _ => None,
        }
    }
}

impl std::fmt::Debug for JitFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JitFn::Arity0(p) => write!(f, "JitFn::Arity0(0x{:x})", *p as usize),
            JitFn::Arity1(p) => write!(f, "JitFn::Arity1(0x{:x})", *p as usize),
            JitFn::Arity2(p) => write!(f, "JitFn::Arity2(0x{:x})", *p as usize),
            JitFn::Arity2ObjectSecond(p) => {
                write!(f, "JitFn::Arity2ObjectSecond(0x{:x})", *p as usize)
            }
            JitFn::Arity2ObjectFirst(p) => {
                write!(f, "JitFn::Arity2ObjectFirst(0x{:x})", *p as usize)
            }
            JitFn::Arity2ObjectPair(p) => {
                write!(f, "JitFn::Arity2ObjectPair(0x{:x})", *p as usize)
            }
            JitFn::SpectralRowStorePairPayload(p) => {
                write!(f, "JitFn::SpectralRowStorePairPayload(0x{:x})", *p as usize)
            }
            JitFn::Arity3(p) => write!(f, "JitFn::Arity3(0x{:x})", *p as usize),
            JitFn::Arity4(p) => write!(f, "JitFn::Arity4(0x{:x})", *p as usize),
            JitFn::ArityThis0(p) => write!(f, "JitFn::ArityThis0(0x{:x})", *p as usize),
            JitFn::ArityThis1(p) => write!(f, "JitFn::ArityThis1(0x{:x})", *p as usize),
            JitFn::ArityThis2(p) => write!(f, "JitFn::ArityThis2(0x{:x})", *p as usize),
            JitFn::ArityThis3(p) => write!(f, "JitFn::ArityThis3(0x{:x})", *p as usize),
            JitFn::ArityThis4(p) => write!(f, "JitFn::ArityThis4(0x{:x})", *p as usize),
            JitFn::ArityOsrTaggedRuntimePayload(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrTaggedRuntimePayload(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsr(p) => write!(f, "JitFn::ArityOsr(0x{:x})", *p as usize),
            JitFn::ArityOsrThis(p) => write!(f, "JitFn::ArityOsrThis(0x{:x})", *p as usize),
            JitFn::ArityOsrScalar1(p) => {
                write!(f, "JitFn::ArityOsrScalar1(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar2(p) => {
                write!(f, "JitFn::ArityOsrScalar2(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar3(p) => {
                write!(f, "JitFn::ArityOsrScalar3(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar4(p) => {
                write!(f, "JitFn::ArityOsrScalar4(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar5(p) => {
                write!(f, "JitFn::ArityOsrScalar5(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar6(p) => {
                write!(f, "JitFn::ArityOsrScalar6(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar7(p) => {
                write!(f, "JitFn::ArityOsrScalar7(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar8(p) => {
                write!(f, "JitFn::ArityOsrScalar8(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar9(p) => {
                write!(f, "JitFn::ArityOsrScalar9(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar10(p) => {
                write!(f, "JitFn::ArityOsrScalar10(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar11(p) => {
                write!(f, "JitFn::ArityOsrScalar11(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar12(p) => {
                write!(f, "JitFn::ArityOsrScalar12(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar13(p) => {
                write!(f, "JitFn::ArityOsrScalar13(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar15(p) => {
                write!(f, "JitFn::ArityOsrScalar15(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar16(p) => {
                write!(f, "JitFn::ArityOsrScalar16(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalar17(p) => {
                write!(f, "JitFn::ArityOsrScalar17(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback2StringHead(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback3(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback3(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringHead(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback3StringHead(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback4(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback4(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback3StringTail(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback3StringTail(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback5(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback5(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback5StringHead(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback6(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback6(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback7(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback7(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback8(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback8(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback9(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback9(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback12(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback12(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback13(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback13(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback18(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback18(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback22(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback22(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback23(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback23(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarMixedI64Storeback24(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarMixedI64Storeback24(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarI64_2(p) => {
                write!(f, "JitFn::ArityOsrScalarI64_2(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarI64_4(p) => {
                write!(f, "JitFn::ArityOsrScalarI64_4(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarReturn2(p) => {
                write!(f, "JitFn::ArityOsrScalarReturn2(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarReturn3(p) => {
                write!(f, "JitFn::ArityOsrScalarReturn3(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarReturn4(p) => {
                write!(f, "JitFn::ArityOsrScalarReturn4(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarReturn9(p) => {
                write!(f, "JitFn::ArityOsrScalarReturn9(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrTypedArrayMetaReturn9(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrTypedArrayMetaReturn9(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrTypedArrayMetaMixedReturn9(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarI64Return2(p) => {
                write!(f, "JitFn::ArityOsrScalarI64Return2(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarI64Return3(p) => {
                write!(f, "JitFn::ArityOsrScalarI64Return3(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarI64Return4(p) => {
                write!(f, "JitFn::ArityOsrScalarI64Return4(0x{:x})", *p as usize)
            }
            JitFn::ArityOsrScalarI64PackedMetaReturn3(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarI64PackedMetaReturn3(0x{:x})",
                    *p as usize
                )
            }
            JitFn::ArityOsrScalarI64PackedMetaReturn4(p) => {
                write!(
                    f,
                    "JitFn::ArityOsrScalarI64PackedMetaReturn4(0x{:x})",
                    *p as usize
                )
            }
        }
    }
}

#[cfg(test)]
mod tagged_callable_entry_tests {
    use super::*;

    extern "C" fn object_pair_entry(first: i64, second: i64) -> f64 {
        (first + second) as f64
    }

    extern "C" fn spectral_pair_payload_entry(
        read_object: i64,
        write_object: i64,
        read_data: i64,
        write_data: i64,
        length: i64,
    ) -> f64 {
        (read_object + write_object + read_data + write_data + length) as f64
    }

    unsafe extern "C" fn normal_entry(
        _inputs: *const *const u8,
        _input_count: i64,
        output: *mut u8,
    ) -> i32 {

        unsafe { *output = 0x5a };
        TaggedCallableEntryStatus::Normal as i32
    }

    #[test]
    fn opaque_tagged_entry_keeps_completion_states_disjoint() {
        let entry: JitFnTaggedCallableEntry = normal_entry;
        let mut output = 0u8;

        let raw = unsafe { entry(std::ptr::null(), 0, &mut output) };
        assert_eq!(
            TaggedCallableEntryStatus::from_raw(raw),
            Some(TaggedCallableEntryStatus::Normal)
        );
        assert_eq!(output, 0x5a);
        assert_eq!(
            TaggedCallableEntryStatus::from_raw(1),
            Some(TaggedCallableEntryStatus::DeoptBeforeEffect)
        );
        assert_eq!(
            TaggedCallableEntryStatus::from_raw(2),
            Some(TaggedCallableEntryStatus::Abrupt)
        );
        assert_eq!(TaggedCallableEntryStatus::from_raw(3), None);
    }

    #[test]
    fn object_pair_entry_requires_the_typed_dispatcher() {
        let entry = JitFn::Arity2ObjectPair(object_pair_entry);

        assert_eq!(entry.call2_object_pair(7, 11), Some(18.0));
        assert!(entry.call2(7.0, 11.0).is_nan());
        assert!(entry.call0().is_nan());
    }

    #[test]
    fn spectral_pair_payload_abi_carries_scoped_dense_facts_separately() {
        let raw: JitFnSpectralRowStorePairPayload = spectral_pair_payload_entry;
        let entry = JitFn::SpectralRowStorePairPayload(raw);

        assert_eq!(
            entry.call_spectral_row_store_pair_payload(7, 11, 13, 17, 19),
            Some(67.0)
        );
        assert!(entry.call2(7.0, 11.0).is_nan());
        assert!(entry.call2_object_pair(7, 11).is_none());
    }

    #[test]
    fn object_pair_entry_signature_uses_two_integer_payloads() {
        let mut signature = Signature::new(cranelift_codegen::isa::CallConv::SystemV);
        populate_cranelift_entry_signature(
            &mut signature,
            CraneliftEntrySignatureInputs {
                proto_params: 2,
                osr_mode: false,
                osr_scalar_payload_slots: &[],
                osr_scalar_i64_payload: false,
                tagged_runtime_payload_entry_abi: None,
                scalar_return_contract: None,
                scalar_storeback_contract: None,
                mixed_local_domains: None,
                typed_array_metadata_abi_slot: None,
                packed_array_metadata_abi_slot: None,
                osr_scalar_single_return_slot: None,
                entry_this_object_payload: false,
                entry_object_param_slots: &[0, 1],
                spectral_row_store_pair_entry: false,
            },
        );

        assert_eq!(signature.params.len(), 2);
        assert_eq!(signature.params[0].value_type, I64);
        assert_eq!(signature.params[1].value_type, I64);
        assert_eq!(signature.returns[0].value_type, F64);
    }

    #[test]
    fn spectral_row_store_entry_signature_uses_only_the_scoped_five_lane_abi() {
        let mut signature = Signature::new(cranelift_codegen::isa::CallConv::SystemV);
        populate_cranelift_entry_signature(
            &mut signature,
            CraneliftEntrySignatureInputs {
                proto_params: 2,
                osr_mode: false,
                osr_scalar_payload_slots: &[],
                osr_scalar_i64_payload: false,
                tagged_runtime_payload_entry_abi: None,
                scalar_return_contract: None,
                scalar_storeback_contract: None,
                mixed_local_domains: None,
                typed_array_metadata_abi_slot: None,
                packed_array_metadata_abi_slot: None,
                osr_scalar_single_return_slot: None,
                entry_this_object_payload: false,
                entry_object_param_slots: &[0, 1],
                spectral_row_store_pair_entry: true,
            },
        );

        assert_eq!(signature.params.len(), 5);
        assert!(signature.params.iter().all(|param| param.value_type == I64));
        assert_eq!(signature.returns[0].value_type, F64);
    }
}
