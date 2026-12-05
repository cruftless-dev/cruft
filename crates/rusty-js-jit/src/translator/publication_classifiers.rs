use super::admission_sim::{simulate_block_stack, simulate_current_block_stack_suffix};
use super::admission_types::{Origin, ParsedOp};
use super::direct_call_facts::{OsrScalarStorebackContract, OsrTaggedRuntimePayloadEntryAbi};
use super::policy::entry_this_object_payload_policy_enabled;
use super::{
    JitFn, JitFn0, JitFn1, JitFn2, JitFn2ObjectFirst, JitFn2ObjectPair, JitFn2ObjectSecond, JitFn3,
    JitFn4, JitFnSpectralRowStorePairPayload, JitFnThis0, JitFnThis1, JitFnThis2,
};
use super::{
    JitFnOsr, JitFnOsrScalar1, JitFnOsrScalar10, JitFnOsrScalar11, JitFnOsrScalar12,
    JitFnOsrScalar13, JitFnOsrScalar15, JitFnOsrScalar16, JitFnOsrScalar17, JitFnOsrScalar2,
    JitFnOsrScalar3, JitFnOsrScalar4, JitFnOsrScalar5, JitFnOsrScalar6, JitFnOsrScalar7,
    JitFnOsrScalar8, JitFnOsrScalar9, JitFnOsrScalarI64PackedMetaReturn3,
    JitFnOsrScalarI64PackedMetaReturn4, JitFnOsrScalarI64Return2, JitFnOsrScalarI64Return3,
    JitFnOsrScalarI64Return4, JitFnOsrScalarI64_2, JitFnOsrScalarI64_4,
    JitFnOsrTaggedRuntimePayload, JitFnOsrThis,
};
use super::{
    JitFnOsrScalarMixedI64Storeback12, JitFnOsrScalarMixedI64Storeback12StringObjectHead,
    JitFnOsrScalarMixedI64Storeback13, JitFnOsrScalarMixedI64Storeback18,
    JitFnOsrScalarMixedI64Storeback22, JitFnOsrScalarMixedI64Storeback23,
    JitFnOsrScalarMixedI64Storeback24, JitFnOsrScalarMixedI64Storeback2ObjectHead,
    JitFnOsrScalarMixedI64Storeback2StringHead, JitFnOsrScalarMixedI64Storeback3,
    JitFnOsrScalarMixedI64Storeback3ObjectMiddle, JitFnOsrScalarMixedI64Storeback3StringHead,
    JitFnOsrScalarMixedI64Storeback3StringObjectHead, JitFnOsrScalarMixedI64Storeback3StringTail,
    JitFnOsrScalarMixedI64Storeback4, JitFnOsrScalarMixedI64Storeback4ObjectHeadStringTail,
    JitFnOsrScalarMixedI64Storeback4ObjectPairHead, JitFnOsrScalarMixedI64Storeback4ObjectSecond,
    JitFnOsrScalarMixedI64Storeback4ObjectSeparated, JitFnOsrScalarMixedI64Storeback5,
    JitFnOsrScalarMixedI64Storeback5MapStringKey, JitFnOsrScalarMixedI64Storeback5ObjectHead,
    JitFnOsrScalarMixedI64Storeback5ObjectHeadStringSecond,
    JitFnOsrScalarMixedI64Storeback5ObjectSecondNoStoreback,
    JitFnOsrScalarMixedI64Storeback5ObjectStringMiddle, JitFnOsrScalarMixedI64Storeback5StringHead,
    JitFnOsrScalarMixedI64Storeback5StringPairObjectPair, JitFnOsrScalarMixedI64Storeback6,
    JitFnOsrScalarMixedI64Storeback6IdentifierKeyword, JitFnOsrScalarMixedI64Storeback7,
    JitFnOsrScalarMixedI64Storeback8, JitFnOsrScalarMixedI64Storeback8F64Tail,
    JitFnOsrScalarMixedI64Storeback8ObjectPair, JitFnOsrScalarMixedI64Storeback8ObjectTripleMiddle,
    JitFnOsrScalarMixedI64Storeback9,
};
use super::{
    JitFnOsrScalarReturn2, JitFnOsrScalarReturn3, JitFnOsrScalarReturn4, JitFnOsrScalarReturn9,
    JitFnOsrTypedArrayMetaMixedReturn9, JitFnOsrTypedArrayMetaReturn9,
};
use super::{JitFnThis3, JitFnThis4};
use cranelift_jit::JITModule;
use cranelift_module::{FuncId, Linkage, Module};
use rusty_js_bytecode::compiler::FunctionProto;

pub(super) struct JitFunctionDeclarationFacts {
    pub(super) name: String,
    pub(super) id: FuncId,
    pub(super) ir_dump: String,
}

pub(super) fn jit_function_declaration_facts_for_publication(
    proto: &FunctionProto,
    module: &mut JITModule,
    ctx: &cranelift_codegen::Context,
) -> Result<JitFunctionDeclarationFacts, String> {
    let name = if proto.display_name.is_empty() {
        "anon".to_string()
    } else {
        proto.display_name.clone()
    };
    let id = module
        .declare_function(
            &format!("jit_{}", name),
            Linkage::Export,
            &ctx.func.signature,
        )
        .map_err(|e| format!("declare_function: {e}"))?;
    let ir_dump = format!("{}", ctx.func.display());
    Ok(JitFunctionDeclarationFacts { name, id, ir_dump })
}

pub(super) fn tiny_baseline_metadata_for_publication(
    code_ptr: *const u8,
    params: u16,
    bytecode_len: usize,
) -> Option<crate::tiny_baseline::TinyBaselineMetadata> {
    crate::tiny_baseline::lejit_tb_enabled().then(|| {
        let jit_fn_ptr = code_ptr as usize;
        crate::tiny_baseline::TinyBaselineMetadata::build(jit_fn_ptr, params, bytecode_len)
    })
}

pub(super) fn leaked_module_and_tiny_baseline_metadata_for_publication(
    module: JITModule,
    code_ptr: *const u8,
    params: u16,
    bytecode_len: usize,
) -> (
    &'static mut JITModule,
    Option<crate::tiny_baseline::TinyBaselineMetadata>,
) {
    let leaked = Box::leak(Box::new(module));
    let tb_metadata = tiny_baseline_metadata_for_publication(code_ptr, params, bytecode_len);
    (leaked, tb_metadata)
}

pub(super) fn finalized_code_ptr_for_publication(
    module: &mut JITModule,
    ctx: &mut cranelift_codegen::Context,
    id: FuncId,
    ir_dump: &str,
) -> Result<*const u8, String> {
    if std::env::var_os("CRUFT_JIT_VERIFY_DETAIL").is_some() {
        if let Err(errors) = cranelift_codegen::verify_function(&ctx.func, module.isa().flags()) {
            let pretty =
                cranelift_codegen::print_errors::pretty_verifier_error(&ctx.func, None, errors);
            return Err(format!(
                "define_function: pre-define verifier rejected publication:\n{pretty}\nIR:\n{ir_dump}"
            ));
        }
    }
    module
        .define_function(id, ctx)
        .map_err(|e| format!("define_function: {e}\nIR:\n{ir_dump}"))?;
    module.clear_context(ctx);
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    Ok(module.get_finalized_function(id))
}

pub(super) struct JitFunctionPublicationBundle {
    pub(super) func: JitFn,
    pub(super) leaked_module: &'static mut JITModule,
    pub(super) tb_metadata: Option<crate::tiny_baseline::TinyBaselineMetadata>,
}

pub(super) unsafe fn non_osr_jit_fn_for_publication(
    code_ptr: *const u8,
    params: u16,
    entry_object_param_slots: &[u16],
) -> JitFn {
    if entry_this_object_payload_policy_enabled() {
        match params {
            0 => JitFn::ArityThis0(std::mem::transmute::<*const u8, JitFnThis0>(code_ptr)),
            1 => JitFn::ArityThis1(std::mem::transmute::<*const u8, JitFnThis1>(code_ptr)),
            2 => JitFn::ArityThis2(std::mem::transmute::<*const u8, JitFnThis2>(code_ptr)),
            3 => JitFn::ArityThis3(std::mem::transmute::<*const u8, JitFnThis3>(code_ptr)),
            4 => JitFn::ArityThis4(std::mem::transmute::<*const u8, JitFnThis4>(code_ptr)),
            _ => unreachable!(),
        }
    } else if params == 2 && entry_object_param_slots == [0] {
        JitFn::Arity2ObjectFirst(std::mem::transmute::<*const u8, JitFn2ObjectFirst>(
            code_ptr,
        ))
    } else if params == 2 && entry_object_param_slots == [1] {
        JitFn::Arity2ObjectSecond(std::mem::transmute::<*const u8, JitFn2ObjectSecond>(
            code_ptr,
        ))
    } else if params == 2 && entry_object_param_slots == [0, 1] {
        JitFn::Arity2ObjectPair(std::mem::transmute::<*const u8, JitFn2ObjectPair>(code_ptr))
    } else {
        match params {
            0 => JitFn::Arity0(std::mem::transmute::<*const u8, JitFn0>(code_ptr)),
            1 => JitFn::Arity1(std::mem::transmute::<*const u8, JitFn1>(code_ptr)),
            2 => JitFn::Arity2(std::mem::transmute::<*const u8, JitFn2>(code_ptr)),
            3 => JitFn::Arity3(std::mem::transmute::<*const u8, JitFn3>(code_ptr)),
            4 => JitFn::Arity4(std::mem::transmute::<*const u8, JitFn4>(code_ptr)),
            _ => unreachable!(),
        }
    }
}

pub(super) unsafe fn osr_scalar_i64_return_jit_fn_for_publication(
    code_ptr: *const u8,
    payload_len: usize,
    packed_array_metadata_abi: bool,
) -> JitFn {
    match payload_len {
        3 if packed_array_metadata_abi => {
            JitFn::ArityOsrScalarI64PackedMetaReturn3(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarI64PackedMetaReturn3,
            >(code_ptr))
        }
        4 if packed_array_metadata_abi => {
            JitFn::ArityOsrScalarI64PackedMetaReturn4(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarI64PackedMetaReturn4,
            >(code_ptr))
        }
        2 => JitFn::ArityOsrScalarI64Return2(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarI64Return2,
        >(code_ptr)),
        3 => JitFn::ArityOsrScalarI64Return3(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarI64Return3,
        >(code_ptr)),
        4 => JitFn::ArityOsrScalarI64Return4(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarI64Return4,
        >(code_ptr)),
        _ => JitFn::ArityOsr(std::mem::transmute::<*const u8, JitFnOsr>(code_ptr)),
    }
}

pub(super) unsafe fn osr_scalar_f64_return_jit_fn_for_publication(
    code_ptr: *const u8,
    payload_len: usize,
    typed_array_metadata_mixed_abi: bool,
    typed_array_metadata_abi: bool,
) -> JitFn {
    match payload_len {
        2 => JitFn::ArityOsrScalarReturn2(std::mem::transmute::<*const u8, JitFnOsrScalarReturn2>(
            code_ptr,
        )),
        3 => JitFn::ArityOsrScalarReturn3(std::mem::transmute::<*const u8, JitFnOsrScalarReturn3>(
            code_ptr,
        )),
        4 => JitFn::ArityOsrScalarReturn4(std::mem::transmute::<*const u8, JitFnOsrScalarReturn4>(
            code_ptr,
        )),
        9 if typed_array_metadata_mixed_abi => {
            JitFn::ArityOsrTypedArrayMetaMixedReturn9(std::mem::transmute::<
                *const u8,
                JitFnOsrTypedArrayMetaMixedReturn9,
            >(code_ptr))
        }
        9 if typed_array_metadata_abi => {
            JitFn::ArityOsrTypedArrayMetaReturn9(std::mem::transmute::<
                *const u8,
                JitFnOsrTypedArrayMetaReturn9,
            >(code_ptr))
        }
        9 => JitFn::ArityOsrScalarReturn9(std::mem::transmute::<*const u8, JitFnOsrScalarReturn9>(
            code_ptr,
        )),
        _ => JitFn::ArityOsr(std::mem::transmute::<*const u8, JitFnOsr>(code_ptr)),
    }
}

pub(super) unsafe fn osr_scalar_frame_array_jit_fn_for_publication(
    code_ptr: *const u8,
    payload_len: usize,
    osr_scalar_i64_payload: bool,
) -> JitFn {
    if osr_scalar_i64_payload {
        match payload_len {
            2 => JitFn::ArityOsrScalarI64_2(std::mem::transmute::<*const u8, JitFnOsrScalarI64_2>(
                code_ptr,
            )),
            4 => JitFn::ArityOsrScalarI64_4(std::mem::transmute::<*const u8, JitFnOsrScalarI64_4>(
                code_ptr,
            )),
            _ => JitFn::ArityOsr(std::mem::transmute::<*const u8, JitFnOsr>(code_ptr)),
        }
    } else {
        match payload_len {
            0 if entry_this_object_payload_policy_enabled() => {
                JitFn::ArityOsrThis(std::mem::transmute::<*const u8, JitFnOsrThis>(code_ptr))
            }
            1 => {
                JitFn::ArityOsrScalar1(std::mem::transmute::<*const u8, JitFnOsrScalar1>(code_ptr))
            }
            2 => {
                JitFn::ArityOsrScalar2(std::mem::transmute::<*const u8, JitFnOsrScalar2>(code_ptr))
            }
            3 => {
                JitFn::ArityOsrScalar3(std::mem::transmute::<*const u8, JitFnOsrScalar3>(code_ptr))
            }
            4 => {
                JitFn::ArityOsrScalar4(std::mem::transmute::<*const u8, JitFnOsrScalar4>(code_ptr))
            }
            5 => {
                JitFn::ArityOsrScalar5(std::mem::transmute::<*const u8, JitFnOsrScalar5>(code_ptr))
            }
            6 => {
                JitFn::ArityOsrScalar6(std::mem::transmute::<*const u8, JitFnOsrScalar6>(code_ptr))
            }
            7 => {
                JitFn::ArityOsrScalar7(std::mem::transmute::<*const u8, JitFnOsrScalar7>(code_ptr))
            }
            8 => {
                JitFn::ArityOsrScalar8(std::mem::transmute::<*const u8, JitFnOsrScalar8>(code_ptr))
            }
            9 => {
                JitFn::ArityOsrScalar9(std::mem::transmute::<*const u8, JitFnOsrScalar9>(code_ptr))
            }
            10 => JitFn::ArityOsrScalar10(std::mem::transmute::<*const u8, JitFnOsrScalar10>(
                code_ptr,
            )),
            11 => JitFn::ArityOsrScalar11(std::mem::transmute::<*const u8, JitFnOsrScalar11>(
                code_ptr,
            )),
            12 => JitFn::ArityOsrScalar12(std::mem::transmute::<*const u8, JitFnOsrScalar12>(
                code_ptr,
            )),
            13 => JitFn::ArityOsrScalar13(std::mem::transmute::<*const u8, JitFnOsrScalar13>(
                code_ptr,
            )),
            15 => JitFn::ArityOsrScalar15(std::mem::transmute::<*const u8, JitFnOsrScalar15>(
                code_ptr,
            )),
            16 => JitFn::ArityOsrScalar16(std::mem::transmute::<*const u8, JitFnOsrScalar16>(
                code_ptr,
            )),
            17 => JitFn::ArityOsrScalar17(std::mem::transmute::<*const u8, JitFnOsrScalar17>(
                code_ptr,
            )),
            _ => JitFn::ArityOsr(std::mem::transmute::<*const u8, JitFnOsr>(code_ptr)),
        }
    }
}

pub(super) unsafe fn osr_scalar_mixed_width_storeback_jit_fn_for_publication(
    code_ptr: *const u8,
    payload_len: usize,
    dynamic_call_mixed_width_storeback_abi: bool,
    nbody_object_pair_mixed_width_storeback_abi: bool,
    site182_mixed_width_storeback_abi: bool,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
) -> JitFn {
    match payload_len {
        2 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract.object_payload_slots.len() == 1
                    && contract.object_payload_slots[0] == contract.payload_slots[0]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                *slot != contract.payload_slots[0]
                                    && !contract.object_payload_slots.contains(slot)
                            })
                    })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback2ObjectHead(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback2ObjectHead,
            >(code_ptr))
        }
        2 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.object_payload_slots.is_empty()
                    && contract.string_payload_slots.len() == 1
                    && contract.string_payload_slots[0] == contract.payload_slots[0]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.string_payload_slots.contains(slot)
                            })
                    })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback2StringHead(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback2StringHead,
            >(code_ptr))
        }
        3 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.object_payload_slots.is_empty()
                    && contract.string_payload_slots.len() == 1
                    && contract.string_payload_slots[0] == contract.payload_slots[0]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.string_payload_slots.contains(slot)
                            })
                    })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback3StringHead(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback3StringHead,
            >(code_ptr))
        }
        3 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots == [contract.payload_slots[0]]
                    && contract.object_payload_slots == [contract.payload_slots[1]]
                    && contract.storeback_slots.as_deref() == Some(&[contract.payload_slots[2]])
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback3StringObjectHead(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback3StringObjectHead,
            >(code_ptr))
        }
        3 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.object_payload_slots.is_empty()
                    && contract.string_payload_slots.as_slice() == [contract.payload_slots[1]]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.string_payload_slots.contains(slot)
                            })
                    })
            }) =>
        {

            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback3ObjectMiddle,
            >(code_ptr))
        }
        3 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract.object_payload_slots.len() == 1
                    && contract.object_payload_slots[0] == contract.payload_slots[1]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.object_payload_slots.contains(slot)
                            })
                    })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback3ObjectMiddle(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback3ObjectMiddle,
            >(code_ptr))
        }
        3 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.object_payload_slots.is_empty()
                    && contract.string_payload_slots.len() == 1
                    && contract.string_payload_slots[0] == contract.payload_slots[2]
                    && contract.storeback_slots.as_deref() == Some(&[contract.payload_slots[1]])
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback3StringTail(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback3StringTail,
            >(code_ptr))
        }
        3 => JitFn::ArityOsrScalarMixedI64Storeback3(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarMixedI64Storeback3,
        >(code_ptr)),
        4 if dynamic_call_mixed_width_storeback_abi => {
            if scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract.object_payload_slots
                        == [contract.payload_slots[0], contract.payload_slots[2]]
                    && contract.storeback_slots.as_deref().is_none_or(|slots| {
                        slots.is_empty()
                            || slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.object_payload_slots.contains(slot)
                            })
                    })
            }) {
                return JitFn::ArityOsrScalarMixedI64Storeback4ObjectSeparated(
                    std::mem::transmute::<*const u8, JitFnOsrScalarMixedI64Storeback4ObjectSeparated>(
                        code_ptr,
                    ),
                );
            }
            if scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract.object_payload_slots == [contract.payload_slots[1]]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.object_payload_slots.contains(slot)
                            })
                    })
            }) {
                return JitFn::ArityOsrScalarMixedI64Storeback4ObjectSecond(std::mem::transmute::<
                    *const u8,
                    JitFnOsrScalarMixedI64Storeback4ObjectSecond,
                >(
                    code_ptr
                ));
            }
            if scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract.object_payload_slots.len() == 2
                    && contract.object_payload_slots[0] == contract.payload_slots[0]
                    && contract.object_payload_slots[1] == contract.payload_slots[1]
                    && contract.storeback_slots.as_deref().is_none_or(|slots| {
                        slots.is_empty()
                            || slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.object_payload_slots.contains(slot)
                            })
                    })
            }) {
                return JitFn::ArityOsrScalarMixedI64Storeback4ObjectPairHead(
                    std::mem::transmute::<*const u8, JitFnOsrScalarMixedI64Storeback4ObjectPairHead>(
                        code_ptr,
                    ),
                );
            }
            if scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.object_payload_slots.len() == 1
                    && contract.object_payload_slots[0] == contract.payload_slots[0]
                    && contract.string_payload_slots.len() == 1
                    && contract.string_payload_slots[0] == contract.payload_slots[3]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.object_payload_slots.contains(slot)
                                    && !contract.string_payload_slots.contains(slot)
                            })
                    })
            }) {
                return JitFn::ArityOsrScalarMixedI64Storeback4ObjectHeadStringTail(
                    std::mem::transmute::<
                        *const u8,
                        JitFnOsrScalarMixedI64Storeback4ObjectHeadStringTail,
                    >(code_ptr),
                );
            }
            JitFn::ArityOsrScalarMixedI64Storeback4(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback4,
            >(code_ptr))
        }
        5 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.object_payload_slots == [contract.payload_slots[0]]
                    && contract.string_payload_slots == [contract.payload_slots[1]]
                    && contract.storeback_slots.as_deref()
                        == Some(&[
                            contract.payload_slots[2],
                            contract.payload_slots[3],
                            contract.payload_slots[4],
                        ])
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHeadStringSecond(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback5ObjectHeadStringSecond,
            >(code_ptr))
        }
        5 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.len() == 1
                    && contract.string_payload_slots[0] == contract.payload_slots[0]
                    && contract
                        .object_payload_slots
                        .iter()
                        .all(|slot| contract.payload_slots.contains(slot))
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback5StringHead(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback5StringHead,
            >(code_ptr))
        }
        5 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract.object_payload_slots.len() == 1
                    && contract.object_payload_slots[0] == contract.payload_slots[0]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && !slots.contains(&contract.payload_slots[0])
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.object_payload_slots.contains(slot)
                            })
                    })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectHead(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback5ObjectHead,
            >(code_ptr))
        }
        5 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.object_payload_slots.len() == 1
                    && contract.object_payload_slots[0] == contract.payload_slots[0]
                    && contract.string_payload_slots.len() == 1
                    && contract.string_payload_slots[0] == contract.payload_slots[2]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.object_payload_slots.contains(slot)
                                    && !contract.string_payload_slots.contains(slot)
                            })
                    })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectStringMiddle(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback5ObjectStringMiddle,
            >(code_ptr))
        }
        5 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract.object_payload_slots.len() == 1
                    && contract.object_payload_slots[0] == contract.payload_slots[1]
                    && contract
                        .storeback_slots
                        .as_deref()
                        .is_none_or(|slots| slots.is_empty())
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback5ObjectSecondNoStoreback(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback5ObjectSecondNoStoreback,
            >(code_ptr))
        }
        5 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.len() == 1
                    && contract.string_payload_slots[0] == contract.payload_slots[4]
                    && contract.object_payload_slots.len() == 1
                    && contract.object_payload_slots[0] == contract.payload_slots[1]
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        slots == [contract.payload_slots[3]]
                            || slots == [contract.payload_slots[3], contract.payload_slots[4]]
                    })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback5MapStringKey(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback5MapStringKey,
            >(code_ptr))
        }
        5 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.is_empty()
                    && contract.payload_slots.len() == 5
                    && contract.string_payload_slots
                        == [contract.payload_slots[0], contract.payload_slots[1]]
                    && contract.object_payload_slots
                        == [contract.payload_slots[2], contract.payload_slots[3]]
                    && contract
                        .storeback_slots
                        .as_deref()
                        .is_none_or(|slots| slots.is_empty())
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback5StringPairObjectPair(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback5StringPairObjectPair,
            >(code_ptr))
        }
        5 => JitFn::ArityOsrScalarMixedI64Storeback5(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarMixedI64Storeback5,
        >(code_ptr)),

        6 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.payload_slots.len() == 6
                    && contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract.object_payload_slots == contract.payload_slots[..3]
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback6IdentifierKeyword,
            >(code_ptr))
        }
        6 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.i64_payload_slots.len() == 1
                    && contract.object_payload_slots.is_empty()
                    && contract.string_payload_slots.len() == 2
                    && contract.string_payload_slots[0] == contract.payload_slots[0]
                    && contract.string_payload_slots[1] == contract.payload_slots[1]
                    && contract.i64_payload_slots[0] == contract.payload_slots[2]
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback6IdentifierKeyword(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback6IdentifierKeyword,
            >(code_ptr))
        }
        6 => JitFn::ArityOsrScalarMixedI64Storeback6(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarMixedI64Storeback6,
        >(code_ptr)),
        7 => JitFn::ArityOsrScalarMixedI64Storeback7(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarMixedI64Storeback7,
        >(code_ptr)),
        8 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.payload_slots.len() == 8
                    && contract.i64_payload_slots.is_empty()
                    && contract.string_payload_slots.is_empty()
                    && contract
                        .payload_slots
                        .iter()
                        .enumerate()
                        .all(|(index, slot)| {
                            contract.object_payload_slots.contains(slot) == (2..5).contains(&index)
                        })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectTripleMiddle(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback8ObjectTripleMiddle,
            >(code_ptr))
        }
        8 if nbody_object_pair_mixed_width_storeback_abi => {
            JitFn::ArityOsrScalarMixedI64Storeback8ObjectPair(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback8ObjectPair,
            >(code_ptr))
        }
        8 if site182_mixed_width_storeback_abi => {
            JitFn::ArityOsrScalarMixedI64Storeback8F64Tail(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback8F64Tail,
            >(code_ptr))
        }
        8 => JitFn::ArityOsrScalarMixedI64Storeback8(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarMixedI64Storeback8,
        >(code_ptr)),
        9 => JitFn::ArityOsrScalarMixedI64Storeback9(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarMixedI64Storeback9,
        >(code_ptr)),
        12 if dynamic_call_mixed_width_storeback_abi
            && scalar_storeback_contract.is_some_and(|contract| {
                contract.payload_slots.len() == 12
                    && contract.string_payload_slots.len() == 2
                    && contract.string_payload_slots[0] == contract.payload_slots[0]
                    && contract.string_payload_slots[1] == contract.payload_slots[1]
                    && contract.object_payload_slots.len() == 3
                    && contract.object_payload_slots[0] == contract.payload_slots[2]
                    && contract.object_payload_slots[1] == contract.payload_slots[3]
                    && contract.object_payload_slots[2] == contract.payload_slots[4]
                    && contract.i64_payload_slots.is_empty()
                    && contract.storeback_slots.as_deref().is_some_and(|slots| {
                        !slots.is_empty()
                            && slots.iter().all(|slot| {
                                contract.payload_slots.contains(slot)
                                    && !contract.string_payload_slots.contains(slot)
                                    && !contract.object_payload_slots.contains(slot)
                            })
                    })
            }) =>
        {
            JitFn::ArityOsrScalarMixedI64Storeback12StringObjectHead(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback12StringObjectHead,
            >(code_ptr))
        }
        12 => JitFn::ArityOsrScalarMixedI64Storeback12(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarMixedI64Storeback12,
        >(code_ptr)),
        13 => JitFn::ArityOsrScalarMixedI64Storeback13(std::mem::transmute::<
            *const u8,
            JitFnOsrScalarMixedI64Storeback13,
        >(code_ptr)),
        18 if dynamic_call_mixed_width_storeback_abi => {
            JitFn::ArityOsrScalarMixedI64Storeback18(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback18,
            >(code_ptr))
        }
        22 if dynamic_call_mixed_width_storeback_abi => {
            JitFn::ArityOsrScalarMixedI64Storeback22(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback22,
            >(code_ptr))
        }
        23 if dynamic_call_mixed_width_storeback_abi => {
            JitFn::ArityOsrScalarMixedI64Storeback23(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback23,
            >(code_ptr))
        }
        24 if dynamic_call_mixed_width_storeback_abi => {
            JitFn::ArityOsrScalarMixedI64Storeback24(std::mem::transmute::<
                *const u8,
                JitFnOsrScalarMixedI64Storeback24,
            >(code_ptr))
        }
        _ => JitFn::ArityOsr(std::mem::transmute::<*const u8, JitFnOsr>(code_ptr)),
    }
}

pub(super) unsafe fn jit_fn_for_publication(
    code_ptr: *const u8,
    osr_mode: bool,
    osr_scalar_single_return: bool,
    osr_scalar_i64_payload: bool,
    osr_scalar_payload_len: usize,
    packed_array_metadata_abi: bool,
    typed_array_metadata_mixed_abi: bool,
    typed_array_metadata_abi: bool,
    mixed_width_storeback_abi: bool,
    dynamic_call_mixed_width_storeback_abi: bool,
    nbody_object_pair_mixed_width_storeback_abi: bool,
    site182_mixed_width_storeback_abi: bool,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    tagged_runtime_payload_entry_abi: Option<&OsrTaggedRuntimePayloadEntryAbi>,
    spectral_row_store_pair_entry: bool,
    params: u16,
    entry_object_param_slots: &[u16],
) -> JitFn {
    if osr_mode {
        if tagged_runtime_payload_entry_abi.is_some() {
            JitFn::ArityOsrTaggedRuntimePayload(std::mem::transmute::<
                *const u8,
                JitFnOsrTaggedRuntimePayload,
            >(code_ptr))
        } else if osr_scalar_single_return && osr_scalar_i64_payload {
            osr_scalar_i64_return_jit_fn_for_publication(
                code_ptr,
                osr_scalar_payload_len,
                packed_array_metadata_abi,
            )
        } else if osr_scalar_single_return {
            osr_scalar_f64_return_jit_fn_for_publication(
                code_ptr,
                osr_scalar_payload_len,
                typed_array_metadata_mixed_abi,
                typed_array_metadata_abi,
            )
        } else if mixed_width_storeback_abi {
            osr_scalar_mixed_width_storeback_jit_fn_for_publication(
                code_ptr,
                osr_scalar_payload_len,
                dynamic_call_mixed_width_storeback_abi,
                nbody_object_pair_mixed_width_storeback_abi,
                site182_mixed_width_storeback_abi,
                scalar_storeback_contract,
            )
        } else {
            osr_scalar_frame_array_jit_fn_for_publication(
                code_ptr,
                osr_scalar_payload_len,
                osr_scalar_i64_payload,
            )
        }
    } else if spectral_row_store_pair_entry {
        JitFn::SpectralRowStorePairPayload(std::mem::transmute::<
            *const u8,
            JitFnSpectralRowStorePairPayload,
        >(code_ptr))
    } else {
        non_osr_jit_fn_for_publication(code_ptr, params, entry_object_param_slots)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn jit_function_publication_bundle(
    module: JITModule,
    code_ptr: *const u8,
    osr_mode: bool,
    osr_scalar_single_return: bool,
    osr_scalar_i64_payload: bool,
    osr_scalar_payload_len: usize,
    packed_array_metadata_abi: bool,
    typed_array_metadata_mixed_abi: bool,
    typed_array_metadata_abi: bool,
    mixed_width_storeback_abi: bool,
    dynamic_call_mixed_width_storeback_abi: bool,
    nbody_object_pair_mixed_width_storeback_abi: bool,
    site182_mixed_width_storeback_abi: bool,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    tagged_runtime_payload_entry_abi: Option<&OsrTaggedRuntimePayloadEntryAbi>,
    spectral_row_store_pair_entry: bool,
    params: u16,
    entry_object_param_slots: &[u16],
    bytecode_len: usize,
) -> JitFunctionPublicationBundle {
    let func = unsafe {
        jit_fn_for_publication(
            code_ptr,
            osr_mode,
            osr_scalar_single_return,
            osr_scalar_i64_payload,
            osr_scalar_payload_len,
            packed_array_metadata_abi,
            typed_array_metadata_mixed_abi,
            typed_array_metadata_abi,
            mixed_width_storeback_abi,
            dynamic_call_mixed_width_storeback_abi,
            nbody_object_pair_mixed_width_storeback_abi,
            site182_mixed_width_storeback_abi,
            scalar_storeback_contract,
            tagged_runtime_payload_entry_abi,
            spectral_row_store_pair_entry,
            params,
            entry_object_param_slots,
        )
    };
    let (leaked_module, tb_metadata) = leaked_module_and_tiny_baseline_metadata_for_publication(
        module,
        code_ptr,
        params,
        bytecode_len,
    );
    JitFunctionPublicationBundle {
        func,
        leaked_module,
        tb_metadata,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finalized_jit_publication_bundle(
    mut module: JITModule,
    ctx: &mut cranelift_codegen::Context,
    id: FuncId,
    ir_dump: &str,
    osr_mode: bool,
    osr_scalar_single_return: bool,
    osr_scalar_i64_payload: bool,
    osr_scalar_payload_len: usize,
    packed_array_metadata_abi: bool,
    typed_array_metadata_mixed_abi: bool,
    typed_array_metadata_abi: bool,
    mixed_width_storeback_abi: bool,
    dynamic_call_mixed_width_storeback_abi: bool,
    nbody_object_pair_mixed_width_storeback_abi: bool,
    site182_mixed_width_storeback_abi: bool,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    tagged_runtime_payload_entry_abi: Option<&OsrTaggedRuntimePayloadEntryAbi>,
    spectral_row_store_pair_entry: bool,
    params: u16,
    entry_object_param_slots: &[u16],
    bytecode_len: usize,
) -> Result<JitFunctionPublicationBundle, String> {
    let code_ptr = finalized_code_ptr_for_publication(&mut module, ctx, id, ir_dump)?;
    Ok(jit_function_publication_bundle(
        module,
        code_ptr,
        osr_mode,
        osr_scalar_single_return,
        osr_scalar_i64_payload,
        osr_scalar_payload_len,
        packed_array_metadata_abi,
        typed_array_metadata_mixed_abi,
        typed_array_metadata_abi,
        mixed_width_storeback_abi,
        dynamic_call_mixed_width_storeback_abi,
        nbody_object_pair_mixed_width_storeback_abi,
        site182_mixed_width_storeback_abi,
        scalar_storeback_contract,
        tagged_runtime_payload_entry_abi,
        spectral_row_store_pair_entry,
        params,
        entry_object_param_slots,
        bytecode_len,
    ))
}

pub(super) fn sideeffect_setprop_continuation_candidate_sites(
    parsed: &[(usize, ParsedOp)],
) -> Vec<usize> {

    let _ = parsed;
    Vec::new()
}

pub(super) fn sideeffect_setprop_continuation_contract_summary(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> String {
    let mut site_to_prop = Vec::new();
    let mut site_to_resume_pc = Vec::new();
    let mut site_to_next_op = Vec::new();
    let mut receiver_local_slots = Vec::new();
    let mut stable_object_upvalue_receiver_slots = Vec::new();
    let mut value_local_slots = Vec::new();
    let mut value_expression_sites = Vec::new();
    let mut props = Vec::new();

    for (deopt_site_index, site) in deopt_sites.iter().enumerate() {
        let crate::deopt::DeoptReason::SideEffectCallError { call_pc } = site.reason else {
            continue;
        };
        let Some((parsed_idx, (_, ParsedOp::SetPropOnObject(prop_idx)))) =
            parsed.iter().enumerate().find(|(_, (pc, op))| {
                *pc == call_pc as usize && matches!(op, ParsedOp::SetPropOnObject(_))
            })
        else {
            continue;
        };
        super::push_unique_sorted(&mut props, *prop_idx);
        site_to_prop.push((parsed_idx, deopt_site_index, call_pc, *prop_idx));
        site_to_resume_pc.push((parsed_idx, site.resume_pc));
        let next_op = parsed
            .get(parsed_idx + 1)
            .map(|(_, op)| format!("{op:?}"))
            .unwrap_or_else(|| "<end>".to_string());
        site_to_next_op.push((parsed_idx, next_op));

        if let Some(stack) = simulate_current_block_stack_suffix(&parsed[..parsed_idx])
            .or_else(|| simulate_block_stack(&parsed[..parsed_idx]))
        {
            if stack.len() >= 2 {
                if let Origin::Local(slot) = stack[stack.len() - 2] {
                    super::push_unique_sorted(&mut receiver_local_slots, slot);
                    if parsed.iter().any(|(_, op)| {
                        matches!(
                            op,
                            ParsedOp::StableObjectUpvaluePreload { local_slot, .. }
                                if *local_slot == slot
                        )
                    }) {
                        super::push_unique_sorted(&mut stable_object_upvalue_receiver_slots, slot);
                    }
                }
                match stack[stack.len() - 1] {
                    Origin::Local(slot) => super::push_unique_sorted(&mut value_local_slots, slot),
                    Origin::Other
                    | Origin::ThisObjectProperty { .. }
                    | Origin::ObjectProperty { .. }
                    | Origin::IndexedObjectCallee { .. }
                    | Origin::StableConstructedObject => value_expression_sites.push(parsed_idx),
                    _ => {}
                }
            }
        } else if parsed_idx >= 2 {
            if let (
                Some((_, ParsedOp::LoadLocal(receiver_slot))),
                Some((_, ParsedOp::LoadLocal(value_slot))),
            ) = (parsed.get(parsed_idx - 2), parsed.get(parsed_idx - 1))
            {
                super::push_unique_sorted(&mut receiver_local_slots, *receiver_slot);
                super::push_unique_sorted(&mut value_local_slots, *value_slot);
            }
        }
    }

    if site_to_prop.is_empty() {
        return "sideeffect_setprop_continuation_contract=None".to_string();
    }

    let all_next_pop = site_to_next_op.iter().all(|(_, op)| op.as_str() == "Pop");
    let all_resume_after_setprop = site_to_prop.iter().all(|(parsed_idx, _, _, _)| {
        parsed.get(parsed_idx + 1).is_some_and(|(next_pc, _)| {
            site_to_resume_pc.iter().any(|(site_index, resume_pc)| {
                site_index == parsed_idx && *resume_pc == *next_pc as u32
            })
        })
    });
    let single_receiver_slot = (receiver_local_slots.len() == 1).then_some(receiver_local_slots[0]);
    format!(
        "sideeffect_setprop_continuation_contract=Some(first_missing={}, next_pipeline={}, site_count={}, props={:?}, site_to_prop={:?}, site_to_resume_pc={:?}, site_to_next_op={:?}, receiver_local_slots={:?}, stable_object_upvalue_receiver_slots={:?}, value_local_slots={:?}, value_expression_sites={:?}, all_next_pop={}, all_resume_after_setprop={}, single_receiver_slot={:?}, requires_status_consumer=true, requires_postwrite_discard_continuation=true)",
        "sideeffect-setprop-generated-continuation-consumer",
        "P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-SIDEEFFECT-SETPROP-CONTINUATION-CONSUMER-2026-09-15",
        site_to_prop.len(),
        props,
        site_to_prop,
        site_to_resume_pc,
        site_to_next_op,
        receiver_local_slots,
        stable_object_upvalue_receiver_slots,
        value_local_slots,
        value_expression_sites,
        all_next_pop,
        all_resume_after_setprop,
        single_receiver_slot,
    )
}

pub(super) fn sideeffect_setprop_direct_call2_first_arg_string_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let sideeffect_sites = sideeffect_setprop_continuation_candidate_sites(parsed)
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    if sideeffect_sites.is_empty() {
        return Vec::new();
    }

    let mut slots = Vec::new();
    for setprop_idx in sideeffect_sites {
        let Some(stack) = simulate_block_stack(&parsed[..setprop_idx]) else {
            continue;
        };
        let Some(Origin::DirectCallResult {
            arity: 2,
            callee_slot,
        }) = stack.last().copied()
        else {
            continue;
        };
        let Some(call_idx) = (0..setprop_idx).rev().find(|idx| {
            matches!(
                parsed[*idx].1,
                ParsedOp::CallDirect {
                    arity: 2,
                    callee_slot: call_callee_slot,
                } if call_callee_slot == callee_slot
            )
        }) else {
            continue;
        };
        let Some(call_stack) = simulate_block_stack(&parsed[..call_idx]) else {
            continue;
        };
        if call_stack.len() < 3 {
            continue;
        }
        if let Origin::Local(arg0_slot) = call_stack[call_stack.len() - 2] {
            super::push_unique_sorted(&mut slots, arg0_slot);
        }
    }
    slots
}

pub(super) fn sideeffect_setprop_stable_constructor2_first_arg_string_slots(
    parsed: &[(usize, ParsedOp)],
) -> Vec<u16> {
    let sideeffect_sites = sideeffect_setprop_continuation_candidate_sites(parsed)
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    if sideeffect_sites.is_empty() {
        return Vec::new();
    }

    let mut slots = Vec::new();
    for setprop_idx in sideeffect_sites {
        let Some(stack) = simulate_block_stack(&parsed[..setprop_idx]) else {
            continue;
        };
        if !matches!(stack.last(), Some(Origin::StableConstructedObject)) {
            continue;
        }
        let Some(ctor_idx) = (0..setprop_idx).rev().find(|idx| {
            matches!(
                parsed[*idx].1,
                ParsedOp::StableConstructor2NumNumObjRet { .. }
            )
        }) else {
            continue;
        };
        let Some(ctor_stack) = simulate_block_stack(&parsed[..ctor_idx]) else {
            continue;
        };
        if ctor_stack.len() < 3 {
            continue;
        }
        if let Origin::Local(arg0_slot) = ctor_stack[ctor_stack.len() - 2] {
            super::push_unique_sorted(&mut slots, arg0_slot);
        }
    }
    slots
}

pub(super) fn sideeffect_call_direct_loop_storeback_gap_summary(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
    store_count: usize,
) -> String {
    let mut call_sites = Vec::new();
    let mut cold_throw_sites = Vec::new();
    let mut backedge_sites = Vec::new();

    for (index, (pc, op)) in parsed.iter().enumerate() {
        match op {
            ParsedOp::CallDirect { arity, callee_slot } => {
                let not_pc = parsed.get(index + 1).and_then(|(next_pc, next_op)| {
                    matches!(next_op, ParsedOp::Not).then_some(*next_pc)
                });
                let branch_pc = parsed.get(index + 2).and_then(|(next_pc, next_op)| {
                    matches!(next_op, ParsedOp::JumpIfFalse { .. }).then_some(*next_pc)
                });
                call_sites.push((*pc, *arity, *callee_slot, not_pc, branch_pc));
            }
            ParsedOp::ColdThrowDeopt { resume_pc } => {
                cold_throw_sites.push((*pc, *resume_pc));
            }
            ParsedOp::Jump(target) if *target == 0 => {
                backedge_sites.push((*pc, *target));
            }
            _ => {}
        }
    }

    let sideeffect_deopts = deopt_sites
        .iter()
        .enumerate()
        .filter_map(|(index, site)| match site.reason {
            crate::deopt::DeoptReason::SideEffectCallError { call_pc } => Some((
                index,
                call_pc,
                site.resume_pc,
                site.live_locals.len(),
                site.stack_depth,
            )),
            _ => None,
        })
        .collect::<Vec<_>>();

    let all_stackless = !sideeffect_deopts.is_empty()
        && sideeffect_deopts
            .iter()
            .all(|(_, _, _, live_count, stack_depth)| *live_count == 0 && *stack_depth == 0);
    let has_call_to_cold_throw_branch = sideeffect_deopts.iter().any(|(_, call_pc, _, _, _)| {
        cold_throw_sites
            .iter()
            .any(|(pc, _)| *pc as u32 == *call_pc)
    }) && call_sites
        .iter()
        .any(|(_, _, _, not_pc, branch_pc)| not_pc.is_some() && branch_pc.is_some());
    let has_loop_backedge = !backedge_sites.is_empty();
    let storeback_missing = store_count == 0;

    if !(all_stackless && has_call_to_cold_throw_branch && has_loop_backedge && storeback_missing) {
        return "sideeffect_call_direct_loop_storeback_gap=None".to_string();
    }

    format!(
        "sideeffect_call_direct_loop_storeback_gap=Some(first_missing=sideeffect-call-direct-loop-result-or-storeback-publication, next_pipeline=P-LEJIT-ACORN-MICRO-SIDEEFFECT-CALLDIRECT-LOOP-STOREBACK-PUBLICATION-2026-09-17, call_sites={call_sites:?}, cold_throw_sites={cold_throw_sites:?}, backedge_sites={backedge_sites:?}, sideeffect_deopts={sideeffect_deopts:?}, store_count={store_count}, requires_sideeffect_call_result_transport=true, requires_storeback_publication=true)"
    )
}

pub(super) fn skip_comment_method0_void_continuation_contract_summary(
    parsed: &[(usize, ParsedOp)],
    deopt_sites: &[crate::deopt::DeoptSite],
) -> String {
    let mut method_site_to_prop = Vec::new();
    let mut method_site_to_receiver_slot = Vec::new();
    let mut method_site_to_resume = Vec::new();
    let mut helper_deopt_sites = Vec::new();
    let mut sideeffect_deopt_sites = Vec::new();

    for (site_index, (pc, op)) in parsed.iter().enumerate() {
        let ParsedOp::CallObjectMethod0Void { prop_idx } = op else {
            continue;
        };
        let Some(stack) = simulate_current_block_stack_suffix(&parsed[..site_index])
            .or_else(|| simulate_block_stack(&parsed[..site_index]))
        else {
            continue;
        };
        if stack.len() < 2 {
            continue;
        }
        let receiver_slot = match stack[stack.len() - 2] {
            Origin::Local(slot) => Some(slot),
            _ => None,
        };
        let resume_pc = parsed
            .get(site_index + 2)
            .map(|(resume_pc, _)| *resume_pc as u32)
            .unwrap_or_else(|| pc.saturating_add(1) as u32);
        method_site_to_prop.push((site_index, *pc, *prop_idx));
        method_site_to_receiver_slot.push((site_index, receiver_slot));
        method_site_to_resume.push((site_index, resume_pc));

        for (deopt_site_index, deopt_site) in deopt_sites.iter().enumerate() {
            match deopt_site.reason {
                crate::deopt::DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == *prop_idx as u32 =>
                {
                    helper_deopt_sites.push((
                        site_index,
                        deopt_site_index,
                        helper_id,
                        deopt_site.resume_pc,
                        deopt_site.live_locals.len(),
                        deopt_site.stack_depth,
                    ));
                }
                crate::deopt::DeoptReason::SideEffectCallError { call_pc }
                    if call_pc == *pc as u32 =>
                {
                    sideeffect_deopt_sites.push((
                        site_index,
                        deopt_site_index,
                        deopt_site.resume_pc,
                        deopt_site.live_locals.len(),
                        deopt_site.stack_depth,
                    ));
                }
                _ => {}
            }
        }
    }

    if method_site_to_prop.is_empty() {
        return "skip_comment_method0_void_continuation_contract=None".to_string();
    }

    let all_stackless_helper_deopts = !helper_deopt_sites.is_empty()
        && helper_deopt_sites
            .iter()
            .all(|(_, _, _, _, live_count, stack_depth)| {
                *live_count <= crate::deopt::DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY
                    && *stack_depth == 0
            });
    let all_sideeffect_resume_after_pop =
        sideeffect_deopt_sites
            .iter()
            .all(|(site_index, _, resume_pc, _, _)| {
                method_site_to_resume.iter().any(|(resume_site, expected)| {
                    resume_site == site_index && expected == resume_pc
                })
            });

    format!(
        "skip_comment_method0_void_continuation_contract=Some(first_missing=method0-void-helper-status-and-sideeffect-paired-continuation-consumer, next_pipeline=P-LEJIT-V8-WEBTOOLING-ACORN-COMPILED-ENTRY-SKIP-COMMENT-METHOD-CALL-CONTINUATION-CONSUMER-2026-09-15, method_count={}, method_site_to_prop={:?}, method_site_to_receiver_slot={:?}, method_site_to_resume={:?}, helper_deopt_sites={:?}, sideeffect_deopt_sites={:?}, all_stackless_helper_deopts={}, all_sideeffect_resume_after_pop={}, requires_status_consumer=true, requires_sideeffect_deopt_preservation=true)",
        method_site_to_prop.len(),
        method_site_to_prop,
        method_site_to_receiver_slot,
        method_site_to_resume,
        helper_deopt_sites,
        sideeffect_deopt_sites,
        all_stackless_helper_deopts,
        all_sideeffect_resume_after_pop
    )
}

pub(super) fn for_in_key_publication_string_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for i in 0..parsed.len().saturating_sub(9) {
        let Some(key_slot) = (match &parsed[i..i + 10] {
            [(_, ParsedOp::LoadLocal(_keys_slot)), (_, ParsedOp::LoadLocal(_idx_slot)), (_, ParsedOp::GetIndexOnObject | ParsedOp::GetIndexStringOnObject), (_, ParsedOp::Dup), (_, ParsedOp::LoadLocal(_receiver_slot)), (_, ParsedOp::InOwnedStringKeyOnObject), (_, ParsedOp::JumpIfTrue(_)), (_, ParsedOp::Pop), (_, ParsedOp::Jump(_)), (_, ParsedOp::InitLocal(key_slot) | ParsedOp::StoreLocal(key_slot))] => {
                Some(*key_slot)
            }
            _ => None,
        }) else {
            continue;
        };
        super::push_unique_sorted(&mut slots, key_slot);
    }
    slots
}
