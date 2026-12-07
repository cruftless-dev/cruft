
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F64, I32, I64, I8};
use cranelift_codegen::ir::AbiParam;
use cranelift_codegen::ir::{FuncRef, InstBuilder, MemFlags, Type, Value as ClValue};
use cranelift_codegen::settings;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};

use super::active_emitters::{
    emit_inline_array_pop_packed, emit_inline_array_pop_packed_from_meta,
    emit_inline_array_push1_packed, emit_inline_array_push1_packed_from_meta,
    emit_object_payload_from_bits,
};
use super::direct_call_facts::{OsrScalarReturnContract, OsrScalarStorebackContract};
use super::domain::LocalDomain;
use crate::ic_table::IcEntryKind;

pub(super) fn domain_value_to_f64(
    builder: &mut FunctionBuilder,
    value: ClValue,
    domain: LocalDomain,
) -> ClValue {
    match domain {
        LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
            builder.ins().bitcast(F64, MemFlags::new(), value)
        }
        LocalDomain::Null | LocalDomain::Undefined => builder.ins().f64const(0.0),
        LocalDomain::SafeI64 | LocalDomain::BooleanI64 => {
            if builder.func.dfg.value_type(value) == F64 {
                value
            } else {
                builder.ins().fcvt_from_sint(F64, value)
            }
        }
        LocalDomain::OwnedStringResult => {
            if builder.func.dfg.value_type(value) == I64 {
                builder.ins().bitcast(F64, MemFlags::new(), value)
            } else {
                value
            }
        }
        LocalDomain::NumberF64 => {
            if builder.func.dfg.value_type(value) == I64 {
                builder.ins().fcvt_from_sint(F64, value)
            } else {
                value
            }
        }
        LocalDomain::RawF64 => value,
    }
}

pub(super) fn domain_value_to_i64(
    builder: &mut FunctionBuilder,
    value: ClValue,
    domain: LocalDomain,
) -> ClValue {
    match domain {
        LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
            if builder.func.dfg.value_type(value) == I64 {
                value
            } else {
                builder.ins().bitcast(I64, MemFlags::new(), value)
            }
        }
        LocalDomain::Null | LocalDomain::Undefined | LocalDomain::SafeI64 => value,
        LocalDomain::BooleanI64 => {
            if builder.func.dfg.value_type(value) == I64 {
                value
            } else {
                let one = builder.ins().iconst(I64, 1);
                let zero = builder.ins().iconst(I64, 0);
                builder.ins().select(value, one, zero)
            }
        }
        LocalDomain::OwnedStringResult => {
            if builder.func.dfg.value_type(value) == I64 {
                value
            } else {
                builder.ins().bitcast(I64, MemFlags::new(), value)
            }
        }
        LocalDomain::NumberF64 | LocalDomain::RawF64 => builder.ins().fcvt_to_sint_sat(I64, value),
    }
}

pub(super) fn domain_value_to_tagged_host_payload(
    builder: &mut FunctionBuilder,
    value: ClValue,
    domain: LocalDomain,
) -> (ClValue, ClValue) {
    let tag = |builder: &mut FunctionBuilder, value| builder.ins().iconst(I64, value);
    match domain {
        LocalDomain::NumberF64 | LocalDomain::RawF64 => (
            builder.ins().bitcast(I64, MemFlags::new(), value),
            tag(builder, 0),
        ),
        LocalDomain::SafeI64 => {
            let number = builder.ins().fcvt_from_sint(F64, value);
            (
                builder.ins().bitcast(I64, MemFlags::new(), number),
                tag(builder, 0),
            )
        }
        LocalDomain::BooleanI64 => (domain_value_to_i64(builder, value, domain), tag(builder, 1)),
        LocalDomain::Null => (builder.ins().iconst(I64, 0), tag(builder, 2)),
        LocalDomain::Undefined => (builder.ins().iconst(I64, 0), tag(builder, 3)),
        LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
            (domain_value_to_i64(builder, value, domain), tag(builder, 4))
        }
        LocalDomain::OwnedStringResult => {
            (domain_value_to_i64(builder, value, domain), tag(builder, 5))
        }
    }
}

pub(super) fn non_null_callee_payload_i64(
    builder: &mut FunctionBuilder,
    value: ClValue,
    domain: LocalDomain,
) -> Option<ClValue> {
    match domain {
        LocalDomain::ObjectBits | LocalDomain::SafeI64 | LocalDomain::BooleanI64 => Some(value),
        LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::OwnedStringResult => {
            Some(builder.ins().bitcast(I64, MemFlags::new(), value))
        }
        LocalDomain::Null | LocalDomain::Undefined | LocalDomain::ObjectOrNullBits => None,
    }
}

pub(super) fn store_init_local_value(
    builder: &mut FunctionBuilder,
    value: ClValue,
    value_domain: Option<LocalDomain>,
    target_domain: Option<LocalDomain>,
    slot: usize,
    local_ty: Option<Type>,
    scalar_i64_payload: bool,
) -> Result<ClValue, String> {
    if let Some(target_domain) = target_domain {
        let value_domain =
            value_domain.ok_or("StoreLocal/InitLocal: stack-domain underflow".to_string())?;
        let stored = match target_domain {
            LocalDomain::ObjectBits
            | LocalDomain::ObjectOrNullBits
            | LocalDomain::SafeI64
            | LocalDomain::BooleanI64 => domain_value_to_i64(builder, value, value_domain),
            LocalDomain::Null | LocalDomain::Undefined => {
                return Err(format!(
                    "StoreLocal/InitLocal cannot store null/undefined-domain value into slot {slot}"
                ));
            }
            LocalDomain::NumberF64 | LocalDomain::RawF64 => {
                domain_value_to_f64(builder, value, value_domain)
            }
            LocalDomain::OwnedStringResult => {
                if local_ty.is_some_and(|local_ty| local_ty == I64) {
                    domain_value_to_i64(builder, value, value_domain)
                } else {
                    domain_value_to_f64(builder, value, value_domain)
                }
            }
        };
        return Ok(stored);
    }
    if scalar_i64_payload {
        let value_domain =
            value_domain.ok_or("StoreLocal/InitLocal: stack-domain underflow".to_string())?;
        return Ok(domain_value_to_i64(builder, value, value_domain));
    }
    Ok(value)
}

pub(super) fn store_script_global_values(
    builder: &mut FunctionBuilder,
    value: ClValue,
    value_domain: LocalDomain,
    stored_domain: LocalDomain,
    mixed_domains_active: bool,
    slot: usize,
) -> Result<(ClValue, ClValue), String> {
    let stored = if mixed_domains_active {
        match stored_domain {
            LocalDomain::ObjectBits
            | LocalDomain::ObjectOrNullBits
            | LocalDomain::SafeI64
            | LocalDomain::BooleanI64 => domain_value_to_i64(builder, value, value_domain),
            LocalDomain::Null | LocalDomain::Undefined => {
                return Err(format!(
                    "StoreScriptGlobalVar cannot mirror null/undefined-domain value into slot {slot}"
                ));
            }
            LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::OwnedStringResult => {
                domain_value_to_f64(builder, value, value_domain)
            }
        }
    } else {
        value
    };
    let mirror_value = domain_value_to_f64(builder, stored, stored_domain);
    Ok((stored, mirror_value))
}

pub(super) fn publish_object_bits_result(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    object_bits: ClValue,
    mixed_domains_active: bool,
) {
    if mixed_domains_active {
        stack.push(object_bits);
        stack_domains.push(LocalDomain::ObjectBits);
    } else {
        let object_f64 = builder.ins().bitcast(F64, MemFlags::new(), object_bits);
        stack.push(object_f64);
        stack_domains.push(LocalDomain::RawF64);
    }
}

pub(super) fn publish_value_domain(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    value: ClValue,
    domain: LocalDomain,
) {
    stack.push(value);
    stack_domains.push(domain);
}

pub(super) fn publish_optional_domain(
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    value: ClValue,
    domain: Option<LocalDomain>,
) {
    stack.push(value);
    if let Some(domain) = domain {
        stack_domains.push(domain);
    }
}

pub(super) fn generic_ic_mixed_domain_update(
    stack_domains: &mut Vec<LocalDomain>,
    kind: IcEntryKind,
    key: &str,
) -> Result<(), String> {
    match kind {
        IcEntryKind::PropertyGet => {
            stack_domains
                .pop()
                .ok_or("IC property-get domain stack underflow")?;
            stack_domains.push(LocalDomain::NumberF64);
        }
        IcEntryKind::MethodCall { arity } => {
            for _ in 0..(usize::from(arity) + 2) {
                stack_domains
                    .pop()
                    .ok_or("IC method-call domain stack underflow")?;
            }
            stack_domains.push(if matches!(key, "join" | "repeat") {
                LocalDomain::OwnedStringResult
            } else {
                LocalDomain::NumberF64
            });
        }
    }
    Ok(())
}

pub(super) fn ic_method_resolve_mixed_domain_update(
    stack_domains: &mut Vec<LocalDomain>,
) -> Result<(), String> {
    stack_domains
        .pop()
        .ok_or("IC method-resolve domain stack underflow")?;
    stack_domains.push(LocalDomain::RawF64);
    Ok(())
}

pub(super) fn dead_method_placeholder_value(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    mixed_domains_active: bool,
) -> Result<ClValue, String> {
    stack
        .pop()
        .ok_or("DeadMethodPlaceholder: stack underflow (receiver)")?;
    if mixed_domains_active {
        stack_domains
            .pop()
            .ok_or("DeadMethodPlaceholder: stack-domain underflow")?;
        stack_domains.push(LocalDomain::RawF64);
    }
    Ok(builder.ins().f64const(0.0))
}

pub(super) fn publish_raw_f64_zero_sentinel(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
) {
    let sentinel = builder.ins().f64const(0.0);
    stack.push(sentinel);
    stack_domains.push(LocalDomain::RawF64);
}

pub(super) fn publish_receiver_method_raw_f64_zero_sentinel(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    receiver_stack_underflow: &'static str,
    receiver_domain_underflow: &'static str,
) -> Result<(), String> {
    stack.pop().ok_or(receiver_stack_underflow)?;
    stack_domains.pop().ok_or(receiver_domain_underflow)?;
    publish_raw_f64_zero_sentinel(builder, stack, stack_domains);
    Ok(())
}

pub(super) fn call_one_arg_string_helper_result(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    call_ref: FuncRef,
    arg_stack_underflow: &'static str,
    arg_domain_underflow: &'static str,
    callee_stack_underflow: &'static str,
    callee_domain_underflow: &'static str,
) -> Result<(), String> {
    let arg0 = stack.pop().ok_or(arg_stack_underflow)?;
    let arg0_domain = stack_domains.pop().ok_or(arg_domain_underflow)?;
    stack.pop().ok_or(callee_stack_underflow)?;
    stack_domains.pop().ok_or(callee_domain_underflow)?;
    let arg0_f64 = domain_value_to_f64(builder, arg0, arg0_domain);
    let call_inst = builder.ins().call(call_ref, &[arg0_f64]);
    let result = builder.inst_results(call_inst)[0];
    stack.push(result);
    stack_domains.push(LocalDomain::OwnedStringResult);
    Ok(())
}

pub(super) fn call_one_arg_string_method_helper_result(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    call_ref: FuncRef,
    arg_stack_underflow: &'static str,
    arg_domain_underflow: &'static str,
    callee_stack_underflow: &'static str,
    callee_domain_underflow: &'static str,
    receiver_stack_underflow: &'static str,
    receiver_domain_underflow: &'static str,
) -> Result<(), String> {
    let arg0 = stack.pop().ok_or(arg_stack_underflow)?;
    let arg0_domain = stack_domains.pop().ok_or(arg_domain_underflow)?;
    stack.pop().ok_or(callee_stack_underflow)?;
    stack_domains.pop().ok_or(callee_domain_underflow)?;
    stack.pop().ok_or(receiver_stack_underflow)?;
    stack_domains.pop().ok_or(receiver_domain_underflow)?;
    let arg0_f64 = domain_value_to_f64(builder, arg0, arg0_domain);
    let call_inst = builder.ins().call(call_ref, &[arg0_f64]);
    let result = builder.inst_results(call_inst)[0];
    stack.push(result);
    stack_domains.push(LocalDomain::OwnedStringResult);
    Ok(())
}

pub(super) fn primitive_number_to_radix_string_result(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    call_ref: FuncRef,
    pc: usize,
) -> Result<(), String> {
    let radix = stack
        .pop()
        .ok_or("PrimitiveNumberToRadixString: radix stack underflow")?;
    let radix_domain = stack_domains
        .pop()
        .ok_or("PrimitiveNumberToRadixString: radix domain stack underflow")?;
    stack
        .pop()
        .ok_or("PrimitiveNumberToRadixString: method stack underflow")?;
    stack_domains
        .pop()
        .ok_or("PrimitiveNumberToRadixString: method domain stack underflow")?;
    let receiver = stack
        .pop()
        .ok_or("PrimitiveNumberToRadixString: receiver stack underflow")?;
    let receiver_domain = stack_domains
        .pop()
        .ok_or("PrimitiveNumberToRadixString: receiver domain stack underflow")?;
    if !primitive_numeric_domain(receiver_domain) {
        return Err(format!(
            "PrimitiveNumberToRadixString at pc={pc}: receiver domain {receiver_domain:?} is not primitive numeric"
        ));
    }
    if !primitive_numeric_domain(radix_domain) {
        return Err(format!(
            "PrimitiveNumberToRadixString at pc={pc}: radix domain {radix_domain:?} is not primitive numeric"
        ));
    }
    let receiver_f64 = domain_value_to_f64(builder, receiver, receiver_domain);
    let radix_f64 = domain_value_to_f64(builder, radix, radix_domain);
    let call_inst = builder.ins().call(call_ref, &[receiver_f64, radix_f64]);
    let result = builder.inst_results(call_inst)[0];
    stack.push(result);
    stack_domains.push(LocalDomain::OwnedStringResult);
    Ok(())
}

pub(super) fn string_concat_owned_result(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    call_ref: FuncRef,
    pc: usize,
    left_slot: u16,
) -> Result<(), String> {
    let right = stack
        .pop()
        .ok_or("StringConcatOwnedResult: rhs stack underflow")?;
    let right_domain = stack_domains
        .pop()
        .ok_or("StringConcatOwnedResult: rhs domain stack underflow")?;
    if right_domain != LocalDomain::OwnedStringResult {
        return Err(format!(
            "StringConcatOwnedResult at pc={pc}: rhs domain {right_domain:?} is not owned string result"
        ));
    }
    let left = stack
        .pop()
        .ok_or("StringConcatOwnedResult: lhs stack underflow")?;
    let left_domain = stack_domains
        .pop()
        .ok_or("StringConcatOwnedResult: lhs domain stack underflow")?;
    if matches!(left_domain, LocalDomain::SafeI64 | LocalDomain::ObjectBits) {
        return Err(format!(
            "StringConcatOwnedResult at pc={pc}: lhs slot {left_slot} domain {left_domain:?} is not string-compatible"
        ));
    }
    let left_f64 = domain_value_to_f64(builder, left, left_domain);
    let call_inst = builder.ins().call(call_ref, &[left_f64, right]);
    let result = builder.inst_results(call_inst)[0];
    stack.push(result);
    stack_domains.push(LocalDomain::OwnedStringResult);
    Ok(())
}

pub(super) fn string_concat_local_value(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    call_ref: FuncRef,
    pc: usize,
    left_slot: u16,
    mixed_domains_active: bool,
) -> Result<(), String> {
    let right = stack
        .pop()
        .ok_or("StringConcatLocalValue: rhs stack underflow")?;
    let right_domain = stack_domains
        .pop()
        .ok_or("StringConcatLocalValue: rhs domain stack underflow")?;
    let left = stack
        .pop()
        .ok_or("StringConcatLocalValue: lhs stack underflow")?;
    let left_domain = stack_domains
        .pop()
        .ok_or("StringConcatLocalValue: lhs domain stack underflow")?;
    if matches!(left_domain, LocalDomain::SafeI64 | LocalDomain::ObjectBits) {
        return Err(format!(
            "StringConcatLocalValue at pc={pc}: lhs slot {left_slot} domain {left_domain:?} is not string-compatible"
        ));
    }
    let left_handle = domain_value_to_f64(builder, left, left_domain);
    let right_f64 = if mixed_domains_active {
        if matches!(right_domain, LocalDomain::ObjectBits) {
            return Err(format!(
                "StringConcatLocalValue at pc={pc}: rhs domain {right_domain:?} is not string-concat-compatible"
            ));
        }
        domain_value_to_f64(builder, right, right_domain)
    } else {
        right
    };
    let call_inst = builder.ins().call(call_ref, &[left_handle, right_f64]);
    let result = builder.inst_results(call_inst)[0];
    stack.push(result);
    stack_domains.push(LocalDomain::OwnedStringResult);
    Ok(())
}

pub(super) fn string_concat_local_value_preserve_right(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    call_ref: FuncRef,
    pc: usize,
    left_slot: u16,
    mixed_domains_active: bool,
) -> Result<(), String> {
    let right = stack
        .pop()
        .ok_or("StringConcatLocalValuePreserveRight: rhs stack underflow")?;
    let right_domain = stack_domains
        .pop()
        .ok_or("StringConcatLocalValuePreserveRight: rhs domain stack underflow")?;
    let left = stack
        .pop()
        .ok_or("StringConcatLocalValuePreserveRight: lhs stack underflow")?;
    let left_domain = stack_domains
        .pop()
        .ok_or("StringConcatLocalValuePreserveRight: lhs domain stack underflow")?;
    if matches!(left_domain, LocalDomain::SafeI64 | LocalDomain::ObjectBits) {
        return Err(format!(
            "StringConcatLocalValuePreserveRight at pc={pc}: lhs slot {left_slot} domain {left_domain:?} is not string-compatible"
        ));
    }
    let left_handle = domain_value_to_f64(builder, left, left_domain);
    let right_f64 = if mixed_domains_active {
        if matches!(right_domain, LocalDomain::ObjectBits) {
            return Err(format!(
                "StringConcatLocalValuePreserveRight at pc={pc}: rhs domain {right_domain:?} is not string-concat-compatible"
            ));
        }
        domain_value_to_f64(builder, right, right_domain)
    } else {
        right
    };
    let call_inst = builder.ins().call(call_ref, &[left_handle, right_f64]);
    let result = builder.inst_results(call_inst)[0];
    stack.push(result);
    stack_domains.push(LocalDomain::OwnedStringResult);
    Ok(())
}

pub(super) fn string_append_primitive_code_unit_ingress(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    pc: usize,
    left_slot: u16,
) -> Result<(ClValue, ClValue, ClValue), String> {
    let index_value = stack
        .pop()
        .ok_or("StringAppendPrimitiveCodeUnit: index stack underflow")?;
    let index_domain = stack_domains
        .pop()
        .ok_or("StringAppendPrimitiveCodeUnit: index domain underflow")?;
    let receiver_value = stack
        .pop()
        .ok_or("StringAppendPrimitiveCodeUnit: receiver stack underflow")?;
    let receiver_domain = stack_domains
        .pop()
        .ok_or("StringAppendPrimitiveCodeUnit: receiver domain underflow")?;
    let left = stack
        .pop()
        .ok_or("StringAppendPrimitiveCodeUnit: left stack underflow")?;
    let left_domain = stack_domains
        .pop()
        .ok_or("StringAppendPrimitiveCodeUnit: left domain underflow")?;
    if matches!(left_domain, LocalDomain::SafeI64 | LocalDomain::ObjectBits) {
        return Err(format!(
            "StringAppendPrimitiveCodeUnit at pc={pc}: lhs slot {left_slot} domain {left_domain:?} is not string-compatible"
        ));
    }
    let left_handle = domain_value_to_f64(builder, left, left_domain);
    let index_i64 = domain_value_to_i64(builder, index_value, index_domain);
    let receiver_bits = domain_value_to_i64(builder, receiver_value, receiver_domain);
    Ok((left_handle, index_i64, receiver_bits))
}

pub(super) fn string_append_primitive_run_ingress(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    pc: usize,
    left_slot: u16,
    op_name: &'static str,
) -> Result<(ClValue, ClValue, ClValue), String> {
    let index_value = stack
        .pop()
        .ok_or_else(|| format!("{op_name}: index stack underflow"))?;
    let index_domain = stack_domains
        .pop()
        .ok_or_else(|| format!("{op_name}: index domain underflow"))?;
    let receiver_value = stack
        .pop()
        .ok_or_else(|| format!("{op_name}: receiver stack underflow"))?;
    let receiver_domain = stack_domains
        .pop()
        .ok_or_else(|| format!("{op_name}: receiver domain underflow"))?;
    let left = stack
        .pop()
        .ok_or_else(|| format!("{op_name}: left stack underflow"))?;
    let left_domain = stack_domains
        .pop()
        .ok_or_else(|| format!("{op_name}: left domain underflow"))?;
    if matches!(left_domain, LocalDomain::SafeI64 | LocalDomain::ObjectBits) {
        return Err(format!(
            "{op_name} at pc={pc}: lhs slot {left_slot} domain {left_domain:?} is not string-compatible"
        ));
    }
    let left_handle = domain_value_to_f64(builder, left, left_domain);
    let index_i64 = domain_value_to_i64(builder, index_value, index_domain);
    let receiver_bits = domain_value_to_i64(builder, receiver_value, receiver_domain);
    Ok((left_handle, index_i64, receiver_bits))
}

pub(super) fn string_direct_payload_bits(
    builder: &mut FunctionBuilder,
    receiver_bits: ClValue,
    direct_meta: Option<(ClValue, ClValue, ClValue, ClValue)>,
) -> ClValue {
    direct_meta
        .map(|(payload, _, _, _)| payload)
        .unwrap_or_else(|| {
            let payload_mask = builder.ins().iconst(I64, 0x0000_FFFF_FFFF_FFFF_u64 as i64);
            builder.ins().band(receiver_bits, payload_mask)
        })
}

pub(super) fn string_append_primitive_code_unit_emit(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    left_handle: ClValue,
    index_i64: ClValue,
    payload_bits: ClValue,
    direct_meta: Option<(ClValue, ClValue, ClValue, ClValue)>,
    direct_ascii_enabled: bool,
    direct_ascii_ref: Option<FuncRef>,
    fallback_ref: Option<FuncRef>,
) {
    let call_inst = if direct_ascii_enabled {
        if let Some((payload, kind, data_ptr, len)) = direct_meta {
            let call_ref = direct_ascii_ref.expect(
                "string_append_primitive_direct_ascii_code_unit_ref must be set for StringAppendPrimitiveCodeUnit",
            );
            builder.ins().call(
                call_ref,
                &[left_handle, payload, kind, data_ptr, len, index_i64],
            )
        } else {
            let call_ref = fallback_ref.expect(
                "string_append_primitive_code_unit_ref must be set for StringAppendPrimitiveCodeUnit",
            );
            builder
                .ins()
                .call(call_ref, &[left_handle, payload_bits, index_i64])
        }
    } else {
        let call_ref = fallback_ref.expect(
            "string_append_primitive_code_unit_ref must be set for StringAppendPrimitiveCodeUnit",
        );
        builder
            .ins()
            .call(call_ref, &[left_handle, payload_bits, index_i64])
    };
    let result = builder.inst_results(call_inst)[0];
    stack.push(result);
    stack_domains.push(LocalDomain::OwnedStringResult);
}

fn primitive_numeric_domain(domain: LocalDomain) -> bool {
    matches!(
        domain,
        LocalDomain::NumberF64
            | LocalDomain::RawF64
            | LocalDomain::SafeI64
            | LocalDomain::BooleanI64
    )
}

pub(super) fn entry_this_receiver_payload(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    receiver_domain: Option<LocalDomain>,
) -> ClValue {
    if let Some(receiver_domain) = receiver_domain {
        domain_value_to_i64(builder, receiver, receiver_domain)
    } else {
        builder.ins().bitcast(I64, MemFlags::new(), receiver)
    }
}

pub(super) fn buffer_write_integer_bridge_operands(
    builder: &mut FunctionBuilder,
    value: ClValue,
    value_domain: LocalDomain,
    value_const: Option<f64>,
    offset: ClValue,
    offset_domain: LocalDomain,
    offset_const: Option<f64>,
) -> (Option<ClValue>, Option<ClValue>) {
    let value_i64 = match value_domain {
        LocalDomain::SafeI64 | LocalDomain::BooleanI64 => Some(value),
        LocalDomain::NumberF64 | LocalDomain::RawF64 => value_const
            .and_then(super::u32_const_i64)
            .map(|n| builder.ins().iconst(I64, n)),
        _ => None,
    };
    let offset_i64 = match offset_domain {
        LocalDomain::SafeI64 | LocalDomain::BooleanI64 => Some(offset),
        LocalDomain::NumberF64 | LocalDomain::RawF64 => offset_const
            .and_then(super::nonnegative_i64_const)
            .map(|n| builder.ins().iconst(I64, n)),
        _ => None,
    };
    (value_i64, offset_i64)
}

pub(super) fn buffer_read_integer_bridge_offset(
    builder: &mut FunctionBuilder,
    offset: ClValue,
    offset_domain: LocalDomain,
    offset_const: Option<f64>,
) -> Option<ClValue> {
    match offset_domain {
        LocalDomain::SafeI64 | LocalDomain::BooleanI64 => Some(offset),
        LocalDomain::NumberF64 | LocalDomain::RawF64 => offset_const
            .and_then(super::nonnegative_i64_const)
            .map(|n| builder.ins().iconst(I64, n)),
        _ => None,
    }
}

pub(super) fn owned_string_length_direct_meta(
    receiver_slot: Option<u16>,
    string_direct_meta_cache: &std::collections::HashMap<u16, (ClValue, ClValue, ClValue, ClValue)>,
) -> Option<(ClValue, ClValue)> {
    receiver_slot.and_then(|slot| {
        string_direct_meta_cache
            .get(&slot)
            .map(|(_payload, _kind, data_ptr, len)| (*data_ptr, *len))
    })
}

pub(super) fn string_ic_length_direct_meta(
    receiver_slot: u16,
    string_direct_meta_cache: &std::collections::HashMap<u16, (ClValue, ClValue, ClValue, ClValue)>,
) -> (ClValue, ClValue) {
    let (payload, _kind, _data_ptr, len) = *string_direct_meta_cache
        .get(&receiver_slot)
        .expect("checked string direct metadata");
    (payload, len)
}

pub(super) fn string_ic_length_payload_present(
    builder: &mut FunctionBuilder,
    payload: ClValue,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    builder.ins().icmp(IntCC::NotEqual, payload, zero)
}

pub(super) fn string_ic_length_len_f64(builder: &mut FunctionBuilder, len: ClValue) -> ClValue {
    builder.ins().fcvt_from_sint(F64, len)
}

pub(super) fn string_ic_length_slow_fallback_value(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    lower: fn(&mut FunctionBuilder, &mut Vec<ClValue>, FuncRef) -> Result<(), String>,
    extern_ref: FuncRef,
) -> Result<ClValue, String> {
    lower(builder, stack, extern_ref)?;
    stack
        .pop()
        .ok_or("string IC length direct: fallback produced no value".to_string())
}

pub(super) fn string_charcode_direct_arg_i64(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    mixed_domains_active: bool,
) -> Result<ClValue, String> {
    let arg_value = stack
        .pop()
        .ok_or("string charCodeAt direct: stack underflow (arg)")?;
    let _sentinel = stack
        .pop()
        .ok_or("string charCodeAt direct: stack underflow (sentinel)")?;
    let _receiver = stack
        .pop()
        .ok_or("string charCodeAt direct: stack underflow (receiver)")?;
    if mixed_domains_active {
        let arg_domain = stack_domains
            .pop()
            .ok_or("string charCodeAt direct: arg domain underflow")?;
        stack_domains
            .pop()
            .ok_or("string charCodeAt direct: sentinel domain underflow")?;
        stack_domains
            .pop()
            .ok_or("string charCodeAt direct: receiver domain underflow")?;
        Ok(domain_value_to_i64(builder, arg_value, arg_domain))
    } else {
        Ok(builder.ins().fcvt_to_sint_sat(I64, arg_value))
    }
}

pub(super) fn string_charcode_direct_byte_unit(
    builder: &mut FunctionBuilder,
    data_ptr: ClValue,
    arg_i64: ClValue,
    trace_ref: Option<FuncRef>,
    pc: usize,
) -> ClValue {
    let elem_addr = builder.ins().iadd(data_ptr, arg_i64);
    let byte = builder.ins().load(I8, MemFlags::trusted(), elem_addr, 0);
    let wide = builder.ins().uextend(I64, byte);
    if let Some(trace_ref) = trace_ref {
        let pc_value = builder.ins().iconst(I64, pc as i64);
        builder.ins().call(trace_ref, &[pc_value, arg_i64, wide]);
    }
    wide
}

pub(super) fn string_charcode_direct_guard(
    builder: &mut FunctionBuilder,
    kind: ClValue,
    data_ptr: ClValue,
    arg_i64: ClValue,
    len: ClValue,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    let ascii_kind = builder.ins().iconst(I64, 1);
    let is_ascii = builder.ins().icmp(IntCC::Equal, kind, ascii_kind);
    let has_data = builder.ins().icmp(IntCC::NotEqual, data_ptr, zero);
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, arg_i64, len);
    let meta_ok = builder.ins().band(is_ascii, has_data);
    builder.ins().band(meta_ok, in_bounds)
}

pub(super) fn string_charcode_direct_payload_present(
    builder: &mut FunctionBuilder,
    payload: ClValue,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    builder.ins().icmp(IntCC::NotEqual, payload, zero)
}

pub(super) fn string_charcode_direct_fallback_value(
    builder: &mut FunctionBuilder,
    payload: ClValue,
    arg_i64: ClValue,
    extern_ref: FuncRef,
    trace_ref: Option<FuncRef>,
    pc: usize,
) -> ClValue {
    let call_inst = builder.ins().call(extern_ref, &[payload, arg_i64]);
    let fallback = builder.inst_results(call_inst)[0];
    if let Some(trace_ref) = trace_ref {
        let pc_value = builder.ins().iconst(I64, pc as i64);
        let fallback_unit = builder.ins().fcvt_to_uint_sat(I64, fallback);
        builder
            .ins()
            .call(trace_ref, &[pc_value, arg_i64, fallback_unit]);
    }
    fallback
}

pub(super) fn assigned_string_charcode_direct_ingress(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    mixed_domains_active: bool,
) -> Result<(ClValue, ClValue, ClValue, LocalDomain), String> {
    let arg_value = stack
        .pop()
        .ok_or("assigned string charCodeAt direct: stack underflow (arg)")?;
    let _sentinel = stack
        .pop()
        .ok_or("assigned string charCodeAt direct: stack underflow (sentinel)")?;
    let receiver_value = stack
        .pop()
        .ok_or("assigned string charCodeAt direct: stack underflow (receiver)")?;

    if mixed_domains_active {
        let arg_domain = stack_domains
            .pop()
            .ok_or("assigned string charCodeAt direct: arg domain underflow")?;
        stack_domains
            .pop()
            .ok_or("assigned string charCodeAt direct: sentinel domain underflow")?;
        let receiver_domain = stack_domains
            .pop()
            .ok_or("assigned string charCodeAt direct: receiver domain underflow")?;
        let arg_i64 = domain_value_to_i64(builder, arg_value, arg_domain);
        let receiver_bits = domain_value_to_i64(builder, receiver_value, receiver_domain);
        return Ok((arg_i64, receiver_value, receiver_bits, receiver_domain));
    }

    let receiver_bits =
        builder
            .ins()
            .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), receiver_value);
    let arg_i64 = builder.ins().fcvt_to_sint_sat(I64, arg_value);
    Ok((
        arg_i64,
        receiver_value,
        receiver_bits,
        LocalDomain::NumberF64,
    ))
}

pub(super) fn owned_string_charcode_data_guard(
    builder: &mut FunctionBuilder,
    data_ptr: ClValue,
    arg_i64: ClValue,
    len: ClValue,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    let has_data = builder.ins().icmp(IntCC::NotEqual, data_ptr, zero);
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, arg_i64, len);
    builder.ins().band(has_data, in_bounds)
}

pub(super) fn owned_string_charcode_direct_data_meta(
    builder: &mut FunctionBuilder,
    receiver_f64: ClValue,
    data_ref: Option<FuncRef>,
    len_ref: Option<FuncRef>,
) -> (ClValue, ClValue) {
    let data_ref = data_ref.expect(
        "owned_string_result_direct_data_ptr_ref must be declared when owned string charCodeAt direct-data is present",
    );
    let len_ref = len_ref.expect(
        "owned_string_result_direct_len_ref must be declared when owned string charCodeAt direct-data is present",
    );
    let data_call = builder.ins().call(data_ref, &[receiver_f64]);
    let data_ptr = builder.inst_results(data_call)[0];
    let len_call = builder.ins().call(len_ref, &[receiver_f64]);
    let len = builder.inst_results(len_call)[0];
    (data_ptr, len)
}

pub(super) fn owned_string_charcode_helper_result(
    builder: &mut FunctionBuilder,
    receiver_f64: ClValue,
    arg_i64: ClValue,
    owned_ref: FuncRef,
    direct_i64_result: bool,
) -> ClValue {
    let call_inst = builder.ins().call(owned_ref, &[receiver_f64, arg_i64]);
    let value = builder.inst_results(call_inst)[0];
    if direct_i64_result {
        builder.ins().fcvt_to_sint_sat(I64, value)
    } else {
        value
    }
}

pub(super) fn owned_string_charcode_fast_result(
    builder: &mut FunctionBuilder,
    wide: ClValue,
    direct_i64_result: bool,
) -> ClValue {
    if direct_i64_result {
        wide
    } else {
        builder.ins().fcvt_from_uint(F64, wide)
    }
}

pub(super) fn nonowned_string_charcode_meta(
    builder: &mut FunctionBuilder,
    receiver_bits: ClValue,
    string_direct_kind_elision: bool,
    kind_ref: Option<FuncRef>,
    data_ref: Option<FuncRef>,
    len_ref: Option<FuncRef>,
) -> (ClValue, ClValue, ClValue, ClValue) {
    let hi_mask = builder.ins().iconst(I64, 0xFFFF_0000_0000_0000_u64 as i64);
    let string_tag = builder.ins().iconst(I64, 0xFFF2_0000_0000_0000_u64 as i64);
    let payload_mask = builder.ins().iconst(I64, 0x0000_FFFF_FFFF_FFFF_u64 as i64);
    let zero = builder.ins().iconst(I64, 0);
    let hi = builder.ins().band(receiver_bits, hi_mask);
    let is_string = builder.ins().icmp(IntCC::Equal, hi, string_tag);
    let payload_bits = builder.ins().band(receiver_bits, payload_mask);
    let payload = builder.ins().select(is_string, payload_bits, zero);
    let kind = if string_direct_kind_elision {
        builder.ins().iconst(I64, 1)
    } else {
        let kind_ref = kind_ref
            .expect("string_direct_kind_ref must be declared when charCodeAt IC is present");
        let kind_call = builder.ins().call(kind_ref, &[payload]);
        builder.inst_results(kind_call)[0]
    };
    let data_ref = data_ref
        .expect("string_direct_data_ptr_ref must be declared when charCodeAt IC is present");
    let len_ref =
        len_ref.expect("string_direct_len_ref must be declared when charCodeAt IC is present");
    let data_call = builder.ins().call(data_ref, &[payload]);
    let data_ptr = builder.inst_results(data_call)[0];
    let len_call = builder.ins().call(len_ref, &[payload]);
    let len = builder.inst_results(len_call)[0];
    (payload, kind, data_ptr, len)
}

pub(super) fn site135_length_fact_receiver_is_admitted(
    slot: u16,
    packed_leaf_fact_vars: &std::collections::HashMap<u16, (Variable, Variable)>,
    frame_array_packed_metadata_receiver_slots: &[u16],
) -> bool {
    packed_leaf_fact_vars.contains_key(&slot)
        && frame_array_packed_metadata_receiver_slots.contains(&slot)
}

pub(super) fn site135_length_fact_len_f64(
    builder: &mut FunctionBuilder,
    receiver_slot: u16,
    packed_leaf_fact_vars: &std::collections::HashMap<u16, (Variable, Variable)>,
) -> ClValue {
    let (_data_var, len_var) = packed_leaf_fact_vars
        .get(&receiver_slot)
        .copied()
        .expect("site135 length fact vars must exist");
    let len = builder.use_var(len_var);
    builder.ins().fcvt_from_uint(F64, len)
}

pub(super) fn virtual_array_length_carry_receiver_is_admitted(
    slot: u16,
    carry_vars: &std::collections::HashMap<u16, Variable>,
    active_slots: &std::collections::HashSet<u16>,
) -> bool {
    carry_vars.contains_key(&slot) && active_slots.contains(&slot)
}

pub(super) fn virtual_array_length_carry_len_f64(
    builder: &mut FunctionBuilder,
    receiver_slot: u16,
    carry_vars: &std::collections::HashMap<u16, Variable>,
) -> ClValue {
    let carry_var = carry_vars
        .get(&receiver_slot)
        .copied()
        .expect("checked virtual length carry var");
    let len = builder.use_var(carry_var);
    builder.ins().fcvt_from_uint(F64, len)
}

pub(super) fn array_direct_length_receiver_bits(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    receiver_domain: Option<LocalDomain>,
    pc: usize,
) -> Result<ClValue, String> {
    if let Some(domain) = receiver_domain {
        return match domain {
            LocalDomain::ObjectBits | LocalDomain::SafeI64 | LocalDomain::BooleanI64 => {
                Ok(receiver)
            }
            LocalDomain::Null | LocalDomain::Undefined | LocalDomain::ObjectOrNullBits => Err(
                format!("array direct length at pc={pc}: receiver is null-domain"),
            ),
            LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::OwnedStringResult => {
                Ok(builder
                    .ins()
                    .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), receiver))
            }
        };
    }

    Ok(builder
        .ins()
        .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), receiver))
}

pub(super) fn array_direct_length_dense_present(
    builder: &mut FunctionBuilder,
    obj_addr: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let dense_flag = builder.ins().load(
        I8,
        MemFlags::trusted(),
        obj_addr,
        layout.object_array_dense_off,
    );
    let dense_flag64 = builder.ins().uextend(I64, dense_flag);
    let zero = builder.ins().iconst(I64, 0);
    builder.ins().icmp(IntCC::NotEqual, dense_flag64, zero)
}

pub(super) fn array_direct_length_packed_present(
    builder: &mut FunctionBuilder,
    obj_addr: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let packed_flag = builder.ins().load(
        I8,
        MemFlags::trusted(),
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    let zero = builder.ins().iconst(I64, 0);
    builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero)
}

pub(super) fn array_direct_length_packed_len_f64(
    builder: &mut FunctionBuilder,
    obj_addr: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let packed_len = builder.ins().load(
        I64,
        MemFlags::trusted(),
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    builder.ins().fcvt_from_uint(F64, packed_len)
}

pub(super) fn array_direct_length_dense_len_f64(
    builder: &mut FunctionBuilder,
    obj_addr: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let dense_len = builder.ins().load(
        I64,
        MemFlags::trusted(),
        obj_addr,
        layout.object_dense_elements_off + layout.vec_len_off,
    );
    builder.ins().fcvt_from_uint(F64, dense_len)
}

pub(super) fn array_direct_length_slow_fallback_value(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    lower: fn(&mut FunctionBuilder, &mut Vec<ClValue>, FuncRef) -> Result<(), String>,
    extern_ref: FuncRef,
) -> Result<ClValue, String> {
    lower(builder, stack, extern_ref)?;
    stack
        .pop()
        .ok_or("array direct length: fallback produced no value".to_string())
}

pub(super) fn buffer_write_direct_meta_via_helpers(
    builder: &mut FunctionBuilder,
    receiver_i64: ClValue,
    data_ref: Option<FuncRef>,
    len_ref: Option<FuncRef>,
    kind_ref: Option<FuncRef>,
) -> (ClValue, ClValue, ClValue) {
    let data_ref =
        data_ref.expect("typed_array_data_ptr_ref must be declared for Buffer write direct");
    let len_ref = len_ref.expect("typed_array_len_ref must be declared for Buffer write direct");
    let kind_ref = kind_ref.expect("typed_array_kind_ref must be declared for Buffer write direct");
    let data_call = builder.ins().call(data_ref, &[receiver_i64]);
    let data_ptr = builder.inst_results(data_call)[0];
    let len_call = builder.ins().call(len_ref, &[receiver_i64]);
    let len = builder.inst_results(len_call)[0];
    let kind_call = builder.ins().call(kind_ref, &[receiver_i64]);
    let kind = builder.inst_results(kind_call)[0];
    (data_ptr, len, kind)
}

pub(super) fn emit_buffer_write_u32be_direct_store(
    builder: &mut FunctionBuilder,
    data_ptr: ClValue,
    offset_i64: ClValue,
    offset_end: ClValue,
    value_i64: ClValue,
) -> ClValue {
    let m = MemFlags::trusted();
    let data_at_offset = builder.ins().iadd(data_ptr, offset_i64);
    let value_u32 = builder.ins().ireduce(I32, value_i64);
    let shift24 = builder.ins().ushr_imm(value_u32, 24);
    let shift16 = builder.ins().ushr_imm(value_u32, 16);
    let shift8 = builder.ins().ushr_imm(value_u32, 8);
    let b0 = builder.ins().ireduce(I8, shift24);
    let b1 = builder.ins().ireduce(I8, shift16);
    let b2 = builder.ins().ireduce(I8, shift8);
    let b3 = builder.ins().ireduce(I8, value_u32);
    builder.ins().store(m, b0, data_at_offset, 0);
    builder.ins().store(m, b1, data_at_offset, 1);
    builder.ins().store(m, b2, data_at_offset, 2);
    builder.ins().store(m, b3, data_at_offset, 3);
    builder.ins().fcvt_from_sint(F64, offset_end)
}

pub(super) fn buffer_write_u32be_f64_direct_guard(
    builder: &mut FunctionBuilder,
    data_ptr: ClValue,
    len: ClValue,
    kind: ClValue,
    value_f64: ClValue,
    offset_f64: ClValue,
) -> (ClValue, ClValue, ClValue, ClValue) {
    let zero = builder.ins().iconst(I64, 0);
    let has_data = builder.ins().icmp(IntCC::NotEqual, data_ptr, zero);
    let four = builder.ins().iconst(I64, 4);
    let offset_i64 = builder.ins().fcvt_to_sint_sat(I64, offset_f64);
    let offset_roundtrip = builder.ins().fcvt_from_sint(F64, offset_i64);
    let offset_is_int = builder
        .ins()
        .fcmp(FloatCC::Equal, offset_roundtrip, offset_f64);
    let offset_nonnegative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, offset_i64, zero);
    let offset_end = builder.ins().iadd(offset_i64, four);
    let offset_in_bounds = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, offset_end, len);
    let offset_domain = builder.ins().band(offset_is_int, offset_nonnegative);
    let offset_guard = builder.ins().band(offset_domain, offset_in_bounds);
    let value_i64 = builder.ins().fcvt_to_sint_sat(I64, value_f64);
    let value_roundtrip = builder.ins().fcvt_from_sint(F64, value_i64);
    let value_is_int = builder
        .ins()
        .fcmp(FloatCC::Equal, value_roundtrip, value_f64);
    let value_nonnegative = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, value_i64, zero);
    let max_u32 = builder.ins().iconst(I64, u32::MAX as i64);
    let value_in_range = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, value_i64, max_u32);
    let value_domain = builder.ins().band(value_is_int, value_nonnegative);
    let value_guard = builder.ins().band(value_domain, value_in_range);
    let kind_u8 = builder.ins().iconst(I64, 6);
    let is_u8 = builder.ins().icmp(IntCC::Equal, kind, kind_u8);
    let meta_guard = builder.ins().band(has_data, is_u8);
    let domain_guard = builder.ins().band(offset_guard, value_guard);
    let guard = builder.ins().band(meta_guard, domain_guard);
    (guard, offset_i64, offset_end, value_i64)
}

pub(super) fn init_prop_static_object_lanes(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    receiver_domain: LocalDomain,
    value: ClValue,
    value_domain: LocalDomain,
) -> Result<(ClValue, ClValue, ClValue), String> {
    let receiver_bits = domain_value_to_i64(builder, receiver, receiver_domain);
    let value_tag = call_direct4_lane_tag(builder, value_domain)?;
    let value_lane = domain_value_to_f64(builder, value, value_domain);
    Ok((receiver_bits, value_tag, value_lane))
}

pub(super) fn init_index_lanes(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    receiver_domain: LocalDomain,
    value: ClValue,
    value_domain: LocalDomain,
) -> Result<Option<(ClValue, ClValue, ClValue)>, String> {
    let receiver_i64 = match receiver_domain {
        LocalDomain::ObjectBits | LocalDomain::SafeI64 | LocalDomain::BooleanI64 => receiver,
        LocalDomain::Null | LocalDomain::Undefined | LocalDomain::ObjectOrNullBits => {
            return Ok(None);
        }
        LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::OwnedStringResult => {
            builder.ins().bitcast(I64, MemFlags::new(), receiver)
        }
    };
    let value_tag = call_direct4_lane_tag(builder, value_domain)?;
    let value_f64 = domain_value_to_f64(builder, value, value_domain);
    Ok(Some((receiver_i64, value_tag, value_f64)))
}

pub(super) fn f64_handle_value(builder: &mut FunctionBuilder, value: ClValue) -> ClValue {
    if builder.func.dfg.value_type(value) == F64 {
        value
    } else {
        builder.ins().bitcast(F64, MemFlags::new(), value)
    }
}

pub(super) fn osr_single_return_value(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    slot: usize,
    mixed_local_domains: Option<&[LocalDomain]>,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
) -> ClValue {
    let lv = builder.use_var(local_vars[slot]);
    if let Some(domains) = mixed_local_domains {
        domain_value_to_f64(builder, lv, domains[slot])
    } else if scalar_return_contract
        .is_some_and(|contract| contract.i64_payload_slots.contains(&slot))
    {
        builder.ins().fcvt_from_sint(F64, lv)
    } else {
        lv
    }
}

pub(super) fn osr_scalar_payload_entry_value(
    builder: &mut FunctionBuilder,
    entry_param: ClValue,
    slot: usize,
    mixed_local_domains: Option<&[LocalDomain]>,
    scalar_return_contract: Option<&OsrScalarReturnContract>,
    scalar_storeback_contract: Option<&OsrScalarStorebackContract>,
    typed_array_multi_receiver_f64_bitcast_slots: &[u16],
    osr_scalar_i64_payload_pre: bool,
) -> Result<ClValue, String> {
    let Some(domains) = mixed_local_domains else {
        return Ok(entry_param);
    };
    let Some(domain) = domains.get(slot).copied() else {
        return Err(format!(
            "scalar payload slot {slot} outside mixed-domain table len {}",
            domains.len()
        ));
    };
    let slot_u16 = u16::try_from(slot).ok();
    let contract_i64_payload = (scalar_return_contract
        .is_some_and(|contract| contract.i64_payload_slots.contains(&slot))
        || scalar_storeback_contract.is_some_and(|contract| {
            contract.i64_payload_slots.contains(&slot)
                || contract.string_payload_slots.contains(&slot)
        }))
        && !slot_u16
            .is_some_and(|slot| typed_array_multi_receiver_f64_bitcast_slots.contains(&slot));
    let value = match domain {
        LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
            builder.ins().bitcast(I64, MemFlags::new(), entry_param)
        }
        LocalDomain::SafeI64 | LocalDomain::BooleanI64 if contract_i64_payload => entry_param,
        LocalDomain::SafeI64 if osr_scalar_i64_payload_pre => entry_param,
        LocalDomain::SafeI64 | LocalDomain::BooleanI64 => {
            builder.ins().fcvt_to_sint_sat(I64, entry_param)
        }
        LocalDomain::Null | LocalDomain::Undefined => {
            return Err("null/undefined are stack-only, never scalar payload domains".to_string());
        }
        LocalDomain::NumberF64 | LocalDomain::RawF64 => entry_param,
        LocalDomain::OwnedStringResult => {
            if builder.func.dfg.value_type(entry_param) == I64 {
                entry_param
            } else {
                builder.ins().bitcast(I64, MemFlags::new(), entry_param)
            }
        }
    };
    Ok(value)
}

pub(super) fn osr_snapshot_loaded_value(
    builder: &mut FunctionBuilder,
    loaded_f64: ClValue,
    slot: usize,
    typed_i64_unread: bool,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Result<ClValue, String> {
    if typed_i64_unread {
        return Ok(builder.ins().bitcast(I64, MemFlags::new(), loaded_f64));
    }
    let Some(domains) = mixed_local_domains else {
        return Ok(loaded_f64);
    };
    let Some(domain) = domains.get(slot).copied() else {
        return Err(format!(
            "OSR snapshot slot {slot} outside mixed-domain table len {}",
            domains.len()
        ));
    };
    let value = match domain {
        LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
            builder.ins().bitcast(I64, MemFlags::new(), loaded_f64)
        }
        LocalDomain::SafeI64 | LocalDomain::BooleanI64 => {
            builder.ins().fcvt_to_sint_sat(I64, loaded_f64)
        }
        LocalDomain::Null | LocalDomain::Undefined => {
            return Err("null/undefined are stack-only, never local domains".to_string());
        }
        LocalDomain::NumberF64 | LocalDomain::RawF64 => loaded_f64,
        LocalDomain::OwnedStringResult => builder.ins().bitcast(I64, MemFlags::new(), loaded_f64),
    };
    Ok(value)
}

pub(super) fn entry_arg_loaded_value(
    builder: &mut FunctionBuilder,
    entry_arg: ClValue,
    slot: usize,
    vti_payload: bool,
    value_number_payload_offset: i32,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Result<ClValue, String> {
    if vti_payload {
        let ptr_as_i64 = builder.ins().bitcast(I64, MemFlags::new(), entry_arg);
        return Ok(builder.ins().load(
            F64,
            MemFlags::trusted(),
            ptr_as_i64,
            value_number_payload_offset,
        ));
    }
    let Some(domains) = mixed_local_domains else {
        return Ok(entry_arg);
    };
    let Some(domain) = domains.get(slot).copied() else {
        return Err(format!(
            "entry arg slot {slot} outside mixed-domain table len {}",
            domains.len()
        ));
    };
    let value = match domain {
        LocalDomain::ObjectBits | LocalDomain::ObjectOrNullBits => {
            if builder.func.dfg.value_type(entry_arg) == I64 {
                entry_arg
            } else {
                builder.ins().bitcast(I64, MemFlags::new(), entry_arg)
            }
        }
        LocalDomain::SafeI64 | LocalDomain::BooleanI64 => {
            builder.ins().fcvt_to_sint_sat(I64, entry_arg)
        }
        LocalDomain::Null | LocalDomain::Undefined => {
            return Err("null/undefined are stack-only, never argument domains".to_string());
        }
        LocalDomain::NumberF64 | LocalDomain::RawF64 => entry_arg,

        LocalDomain::OwnedStringResult => {
            if builder.func.dfg.value_type(entry_arg) == I64 {
                entry_arg
            } else {
                builder.ins().bitcast(I64, MemFlags::new(), entry_arg)
            }
        }
    };
    Ok(value)
}

pub(super) fn stable_preload_value(
    builder: &mut FunctionBuilder,
    payload: i64,
    slot: u16,
    typed_i64: bool,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> ClValue {
    let payload = builder.ins().iconst(I64, payload);
    if typed_i64
        || mixed_local_domains.is_some_and(|domains| {
            matches!(
                domains[usize::from(slot)],
                LocalDomain::ObjectBits
                    | LocalDomain::SafeI64
                    | LocalDomain::BooleanI64
                    | LocalDomain::OwnedStringResult
            )
        })
    {
        payload
    } else {
        builder.ins().bitcast(F64, MemFlags::new(), payload)
    }
}

pub(super) fn define_checked_local(
    builder: &mut FunctionBuilder<'_>,
    local_vars: &[Variable],
    local_var_types: &[Type],
    slot: u16,
    value: ClValue,
    kind: &str,
) -> Result<(), String> {
    let slot_usize = usize::from(slot);
    let Some(var) = local_vars.get(slot_usize).copied() else {
        return Ok(());
    };
    let Some(&local_ty) = local_var_types.get(slot_usize) else {
        return Err(format!("{kind} preload local type table miss slot={slot}"));
    };
    let value_ty = builder.func.dfg.value_type(value);
    if local_ty != value_ty {
        return Err(format!(
            "{kind} preload local type mismatch slot={slot}: local_ty={local_ty:?} value_ty={value_ty:?}"
        ));
    }
    builder.def_var(var, value);
    Ok(())
}

pub(super) fn string_direct_published_meta_load(
    builder: &mut FunctionBuilder,
    slot: u16,
    data_ref: FuncRef,
    len_ref: FuncRef,
) -> (ClValue, ClValue) {
    let slot_value = builder.ins().iconst(I64, i64::from(slot));
    let data_call = builder.ins().call(data_ref, &[slot_value]);
    let data = builder.inst_results(data_call)[0];
    let len_call = builder.ins().call(len_ref, &[slot_value]);
    let len = builder.inst_results(len_call)[0];
    (data, len)
}

pub(super) fn typed_array_published_meta_load(
    builder: &mut FunctionBuilder,
    slot: u16,
) -> (ClValue, ClValue, ClValue) {
    let m = MemFlags::trusted();
    let slot_off = (slot as usize) * 8;
    let ptr_addr = builder.ins().iconst(
        I64,
        (crate::deopt::typed_array_direct_data_ptr_base_addr() + slot_off) as i64,
    );
    let len_addr = builder.ins().iconst(
        I64,
        (crate::deopt::typed_array_direct_len_base_addr() + slot_off) as i64,
    );
    let kind_addr = builder.ins().iconst(
        I64,
        (crate::deopt::typed_array_direct_kind_base_addr() + slot_off) as i64,
    );
    let data_ptr = builder.ins().load(I64, m, ptr_addr, 0);
    let len = builder.ins().load(I64, m, len_addr, 0);
    let kind = builder.ins().load(I64, m, kind_addr, 0);
    (data_ptr, len, kind)
}

pub(super) fn typed_array_ic_length_receiver_bits(
    builder: &mut FunctionBuilder,
    receiver: ClValue,
    receiver_domain: Option<LocalDomain>,
) -> ClValue {
    if let Some(domain) = receiver_domain {
        domain_value_to_i64(builder, receiver, domain)
    } else {
        builder
            .ins()
            .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), receiver)
    }
}

pub(super) fn typed_array_ic_length_meta_cache_entry(
    builder: &mut FunctionBuilder,
    typed_array_meta_cache: &mut std::collections::HashMap<u16, (ClValue, ClValue, ClValue)>,
    slot: u16,
    receiver: ClValue,
    data_ref: Option<FuncRef>,
    len_ref: Option<FuncRef>,
    kind_ref: Option<FuncRef>,
) -> (ClValue, ClValue, ClValue) {
    if let Some(v) = typed_array_meta_cache.get(&slot) {
        return *v;
    }
    let data_ref =
        data_ref.expect("typed_array_data_ptr_ref must be declared when typed-array direct is on");
    let len_ref =
        len_ref.expect("typed_array_len_ref must be declared when typed-array direct is on");
    let kind_ref =
        kind_ref.expect("typed_array_kind_ref must be declared when typed-array direct is on");
    let data_call = builder.ins().call(data_ref, &[receiver]);
    let data_ptr = builder.inst_results(data_call)[0];
    let len_call = builder.ins().call(len_ref, &[receiver]);
    let len = builder.inst_results(len_call)[0];
    let kind_call = builder.ins().call(kind_ref, &[receiver]);
    let kind = builder.inst_results(kind_call)[0];
    let v = (data_ptr, len, kind);
    typed_array_meta_cache.insert(slot, v);
    v
}

pub(super) fn typed_array_ic_length_guard(
    builder: &mut FunctionBuilder,
    data_ptr: ClValue,
    len: ClValue,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    let has_data = builder.ins().icmp(IntCC::NotEqual, data_ptr, zero);
    let len_supported = builder
        .ins()
        .icmp(IntCC::SignedGreaterThanOrEqual, len, zero);
    builder.ins().band(has_data, len_supported)
}

pub(super) fn typed_array_ic_length_len_f64(
    builder: &mut FunctionBuilder,
    len: ClValue,
) -> ClValue {
    builder.ins().fcvt_from_sint(F64, len)
}

pub(super) fn typed_array_ic_length_slow_fallback_value(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    lower: fn(&mut FunctionBuilder, &mut Vec<ClValue>, FuncRef) -> Result<(), String>,
    extern_ref: FuncRef,
) -> Result<ClValue, String> {
    lower(builder, stack, extern_ref)?;
    stack
        .pop()
        .ok_or("typed-array IC length: fallback produced no value".to_string())
}

pub(super) fn packed_array_entry_meta_cache(
    packed_array_metadata_abi_slot: Option<u16>,
    osr_scalar_payload_slot_count: usize,
    typed_array_metadata_abi: bool,
    entry_params: &[ClValue],
) -> std::collections::HashMap<u16, (ClValue, ClValue)> {
    let mut out = std::collections::HashMap::new();
    let Some(meta_slot) = packed_array_metadata_abi_slot else {
        return out;
    };
    let mut base = osr_scalar_payload_slot_count;
    if typed_array_metadata_abi {
        base += 3;
    }
    let packed_len = entry_params[base];
    let packed_data = entry_params[base + 1];
    out.insert(meta_slot, (packed_len, packed_data));
    out
}

pub(super) fn array_mutator_scaled_off_cache(
    builder: &mut FunctionBuilder,
    slots: Vec<u16>,
    local_vars: &[Variable],
    layout: &crate::deopt::InlineIcLayout,
) -> std::collections::HashMap<u16, ClValue> {
    let mut out = std::collections::HashMap::new();
    for slot in slots {
        let Some(var) = local_vars.get(slot as usize).copied() else {
            continue;
        };
        let receiver_f64 = builder.use_var(var);
        let receiver =
            builder
                .ins()
                .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), receiver_f64);
        let scaled_off =
            crate::stub_aarch64::emit_array_object_scaled_off(builder, receiver, layout);
        out.insert(slot, scaled_off);
    }
    out
}

pub(super) fn array_mutator_length_packed_present(
    builder: &mut FunctionBuilder,
    obj_addr: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let zero = builder.ins().iconst(I64, 0);
    let packed_flag = builder.ins().load(
        I8,
        MemFlags::trusted(),
        obj_addr,
        layout.object_array_packed_off,
    );
    let packed_flag64 = builder.ins().uextend(I64, packed_flag);
    builder.ins().icmp(IntCC::NotEqual, packed_flag64, zero)
}

pub(super) fn array_mutator_length_packed_len_f64(
    builder: &mut FunctionBuilder,
    obj_addr: ClValue,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let len = builder.ins().load(
        I64,
        MemFlags::trusted(),
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    builder.ins().fcvt_from_uint(F64, len)
}

pub(super) fn array_mutator_length_slow_fallback_value(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    lower: fn(&mut FunctionBuilder, &mut Vec<ClValue>, FuncRef) -> Result<(), String>,
    extern_ref: FuncRef,
) -> Result<ClValue, String> {
    lower(builder, stack, extern_ref)?;
    stack
        .pop()
        .ok_or("array IC length: fallback produced no value".to_string())
}

pub(super) struct ArrayPushDirectStackPrefix {
    pub(super) receiver_bits: ClValue,
    pub(super) receiver_domain: Option<LocalDomain>,
    pub(super) method_sentinel: ClValue,
    pub(super) method_sentinel_domain: Option<LocalDomain>,
}

pub(super) fn take_array_push_direct_stack_prefix(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    mixed_domains_active: bool,
) -> Result<ArrayPushDirectStackPrefix, String> {
    let method_sentinel = stack
        .pop()
        .ok_or("array push direct: stack underflow (sentinel)")?;
    let method_sentinel_domain = if mixed_domains_active {
        Some(
            stack_domains
                .pop()
                .ok_or("array push direct: sentinel domain underflow")?,
        )
    } else {
        None
    };
    let recv_f64 = stack
        .pop()
        .ok_or("array push direct: stack underflow (receiver)")?;
    let recv_domain = if mixed_domains_active {
        Some(
            stack_domains
                .pop()
                .ok_or("array push direct: receiver domain underflow")?,
        )
    } else {
        None
    };
    let recv_bits = if recv_domain == Some(LocalDomain::ObjectBits) {
        recv_f64
    } else {
        builder.ins().bitcast(I64, MemFlags::new(), recv_f64)
    };
    Ok(ArrayPushDirectStackPrefix {
        receiver_bits: recv_bits,
        receiver_domain: recv_domain,
        method_sentinel,
        method_sentinel_domain,
    })
}

pub(super) fn array_push_direct_receiver_bits(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    mixed_domains_active: bool,
) -> Result<(ClValue, Option<LocalDomain>), String> {
    let prefix =
        take_array_push_direct_stack_prefix(builder, stack, stack_domains, mixed_domains_active)?;
    Ok((prefix.receiver_bits, prefix.receiver_domain))
}

pub(super) fn array_pop_direct_receiver_bits(
    builder: &mut FunctionBuilder,
    stack: &mut Vec<ClValue>,
    stack_domains: &mut Vec<LocalDomain>,
    mixed_domains_active: bool,
) -> Result<(ClValue, Option<LocalDomain>), String> {
    stack
        .pop()
        .ok_or("array pop direct: stack underflow (sentinel)")?;
    if mixed_domains_active {
        stack_domains
            .pop()
            .ok_or("array pop direct: sentinel domain underflow")?;
    }
    let recv_f64 = stack
        .pop()
        .ok_or("array pop direct: stack underflow (receiver)")?;
    let recv_domain = if mixed_domains_active {
        Some(
            stack_domains
                .pop()
                .ok_or("array pop direct: receiver domain underflow")?,
        )
    } else {
        None
    };
    let recv_bits = if recv_domain == Some(LocalDomain::ObjectBits) {
        recv_f64
    } else {
        builder.ins().bitcast(I64, MemFlags::new(), recv_f64)
    };
    Ok((recv_bits, recv_domain))
}

pub(super) fn array_push_object_helper_result(
    builder: &mut FunctionBuilder,
    recv_bits: ClValue,
    value: ClValue,
    call_ref: FuncRef,
) -> ClValue {
    let recv_payload = emit_object_payload_from_bits(builder, recv_bits);
    let value_bits = if builder.func.dfg.value_type(value) == I64 {
        value
    } else {
        builder.ins().bitcast(I64, MemFlags::new(), value)
    };
    let value_payload = emit_object_payload_from_bits(builder, value_bits);
    let call_inst = builder.ins().call(call_ref, &[recv_payload, value_payload]);
    builder.inst_results(call_inst)[0]
}

pub(super) fn array_push_numeric_helper_result(
    builder: &mut FunctionBuilder,
    recv_bits: ClValue,
    value: ClValue,
    value_domain: Option<LocalDomain>,
    bitwise_i64_value: bool,
    scaled_off: Option<ClValue>,
    extern_ref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    let value_f64 = match value_domain {
        Some(LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::OwnedStringResult)
            if bitwise_i64_value =>
        {
            if builder.func.dfg.value_type(value) == I64 {
                builder.ins().fcvt_from_sint(F64, value)
            } else {
                value
            }
        }
        Some(domain) => domain_value_to_f64(builder, value, domain),
        None => value,
    };
    if let Some(scaled_off) = scaled_off {
        emit_inline_array_push1_packed_from_meta(
            builder, recv_bits, value_f64, scaled_off, extern_ref, layout,
        )
    } else {
        emit_inline_array_push1_packed(builder, recv_bits, value_f64, extern_ref, layout)
    }
}

pub(super) fn array_pop_numeric_helper_result(
    builder: &mut FunctionBuilder,
    recv_bits: ClValue,
    scaled_off: Option<ClValue>,
    extern_ref: FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> ClValue {
    if let Some(scaled_off) = scaled_off {
        emit_inline_array_pop_packed_from_meta(builder, recv_bits, scaled_off, extern_ref, layout)
    } else {
        emit_inline_array_pop_packed(builder, recv_bits, extern_ref, layout)
    }
}

pub(super) fn array_pop_object_helper_payload_and_failure(
    builder: &mut FunctionBuilder,
    recv_bits: ClValue,
    call_ref: FuncRef,
) -> (ClValue, ClValue) {
    let recv_payload = emit_object_payload_from_bits(builder, recv_bits);
    let call_inst = builder.ins().call(call_ref, &[recv_payload]);
    let object_payload = builder.inst_results(call_inst)[0];
    let sentinel = builder.ins().iconst(I64, -1);
    let failed = builder.ins().icmp(IntCC::Equal, object_payload, sentinel);
    (object_payload, failed)
}

pub(super) fn packed_read_scaled_off_cache(
    builder: &mut FunctionBuilder,
    slots: Vec<u16>,
    local_vars: &[Variable],
    mixed_local_domains: Option<&[LocalDomain]>,
    layout: &crate::deopt::InlineIcLayout,
) -> std::collections::HashMap<u16, ClValue> {
    let mut out = std::collections::HashMap::new();
    for slot in slots {
        let Some(var) = local_vars.get(slot as usize).copied() else {
            continue;
        };
        let receiver_value = builder.use_var(var);
        let receiver_bits = match mixed_local_domains
            .and_then(|domains| domains.get(slot as usize).copied())
        {
            Some(LocalDomain::ObjectBits)
            | Some(LocalDomain::ObjectOrNullBits)
            | Some(LocalDomain::SafeI64) => receiver_value,
            _ => builder
                .ins()
                .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), receiver_value),
        };
        let scaled_off =
            crate::stub_aarch64::emit_array_object_scaled_off(builder, receiver_bits, layout);
        out.insert(slot, scaled_off);
    }
    out
}

pub(super) fn call_direct4_lane_tag(
    builder: &mut FunctionBuilder,
    domain: LocalDomain,
) -> Result<ClValue, String> {
    let tag = match domain {
        LocalDomain::Undefined => 0,
        LocalDomain::NumberF64 | LocalDomain::RawF64 | LocalDomain::SafeI64 => 1,
        LocalDomain::ObjectBits => 2,
        LocalDomain::OwnedStringResult => 3,
        LocalDomain::Null => 4,
        LocalDomain::BooleanI64 => 5,
        LocalDomain::ObjectOrNullBits => {
            return Err(format!(
                "CallDirect4 lane cannot materialize domain {domain:?}"
            ));
        }
    };
    Ok(builder.ins().iconst(I64, tag))
}

pub(super) fn call_direct3_diag_mixed_context_tag(
    builder: &mut FunctionBuilder,
    domain: LocalDomain,
) -> Result<ClValue, String> {
    let tag = match domain {
        LocalDomain::NumberF64
        | LocalDomain::RawF64
        | LocalDomain::SafeI64
        | LocalDomain::BooleanI64 => 1,
        LocalDomain::ObjectBits => 2,
        LocalDomain::ObjectOrNullBits
        | LocalDomain::Null
        | LocalDomain::Undefined
        | LocalDomain::OwnedStringResult => {
            return Err(format!(
                "CallDirect3 diagnostic mixed context cannot materialize domain {domain:?}"
            ));
        }
    };
    Ok(builder.ins().iconst(I64, tag))
}

pub(super) fn emit_osr_storeback(
    builder: &mut FunctionBuilder,
    ap: ClValue,
    local_vars: &[Variable],
    slots: &[usize],
    typed_i64: bool,
    read_slots: &std::collections::HashSet<u16>,
    mixed_local_domains: Option<&[LocalDomain]>,
) {
    for &i in slots {
        let lv = builder.use_var(local_vars[i]);
        let offset = (i * 8) as i32;

        let out = if typed_i64 {
            if read_slots.contains(&(i as u16)) {
                builder.ins().fcvt_from_sint(F64, lv)
            } else {
                builder
                    .ins()
                    .bitcast(F64, cranelift_codegen::ir::MemFlags::new(), lv)
            }
        } else if let Some(domains) = mixed_local_domains {
            domain_value_to_f64(builder, lv, domains[i])
        } else {
            lv
        };
        builder.ins().store(MemFlags::trusted(), out, ap, offset);
    }
}

pub(super) fn emit_virtual_length_carry_writebacks(
    builder: &mut FunctionBuilder,
    writeback_ref: Option<cranelift_codegen::ir::FuncRef>,
    carry_vars: &std::collections::HashMap<u16, Variable>,
    active_slots: &std::collections::HashSet<u16>,
    local_vars: &[Variable],
    mixed_local_domains: Option<&[LocalDomain]>,
    emit_count: &mut usize,
) {
    let Some(writeback_ref) = writeback_ref else {
        return;
    };
    for (&receiver_slot, &carry_var) in carry_vars {
        if !active_slots.contains(&receiver_slot) {
            continue;
        }
        let Some(local_var) = local_vars.get(receiver_slot as usize).copied() else {
            continue;
        };
        let receiver_value = builder.use_var(local_var);
        let receiver_domain =
            mixed_local_domains.and_then(|domains| domains.get(receiver_slot as usize).copied());
        let receiver_bits = if receiver_domain == Some(LocalDomain::ObjectBits) {
            receiver_value
        } else {
            builder
                .ins()
                .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), receiver_value)
        };
        let receiver_payload = emit_object_payload_from_bits(builder, receiver_bits);
        let len = builder.use_var(carry_var);
        builder.ins().call(writeback_ref, &[receiver_payload, len]);
        *emit_count += 1;
    }
}

pub(super) fn virtual_length_carry_entry_args(
    builder: &mut FunctionBuilder,
    read_ref: FuncRef,
    carry_slots: &[u16],
    local_vars: &[Variable],
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Vec<ClValue> {
    let mut carry_entry_args = Vec::with_capacity(carry_slots.len());
    for &receiver_slot in carry_slots {
        let Some(local_var) = local_vars.get(receiver_slot as usize).copied() else {
            continue;
        };
        let local_value = builder.use_var(local_var);
        let receiver_domain =
            mixed_local_domains.and_then(|domains| domains.get(receiver_slot as usize).copied());
        let receiver_bits = if receiver_domain == Some(LocalDomain::ObjectBits) {
            local_value
        } else {
            builder
                .ins()
                .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), local_value)
        };
        let receiver_payload = emit_object_payload_from_bits(builder, receiver_bits);
        let call_inst = builder.ins().call(read_ref, &[receiver_payload]);
        carry_entry_args.push(builder.inst_results(call_inst)[0]);
    }
    carry_entry_args
}

pub(super) fn define_fresh_array_virtual_length_carry_vars(
    builder: &mut FunctionBuilder,
    local_vars: &[Variable],
    real_entry_params: &[ClValue],
    carry_slots: &[u16],
    candidate_counts: &std::collections::HashMap<u16, usize>,
    seed_probe: bool,
    read_ref: Option<FuncRef>,
    mixed_local_domains: Option<&[LocalDomain]>,
) -> Result<std::collections::HashMap<u16, Variable>, String> {
    let mut carry_vars = std::collections::HashMap::new();
    if !carry_slots.is_empty() {
        for (idx, &receiver_slot) in carry_slots.iter().enumerate() {
            let carry_var = Variable::from_u32((local_vars.len() + 1 + idx) as u32);
            builder.declare_var(carry_var, I64);
            builder.def_var(carry_var, real_entry_params[idx]);
            carry_vars.insert(receiver_slot, carry_var);
        }
        return Ok(carry_vars);
    }

    if !seed_probe {
        return Ok(carry_vars);
    }
    let read_ref =
        read_ref.ok_or("virtual length carry seed probe requires array_virtual_length_read_ref")?;
    for receiver_slot in candidate_counts.keys().copied() {
        let Some(local_var) = local_vars.get(receiver_slot as usize).copied() else {
            continue;
        };
        let local_value = builder.use_var(local_var);
        let receiver_domain =
            mixed_local_domains.and_then(|domains| domains.get(receiver_slot as usize).copied());
        let receiver_bits = if receiver_domain == Some(LocalDomain::ObjectBits) {
            local_value
        } else {
            builder
                .ins()
                .bitcast(I64, cranelift_codegen::ir::MemFlags::new(), local_value)
        };
        let receiver_payload = emit_object_payload_from_bits(builder, receiver_bits);
        let call_inst = builder.ins().call(read_ref, &[receiver_payload]);
        let seed = builder.inst_results(call_inst)[0];
        let carry_var = Variable::from_u32((local_vars.len() + 1 + carry_vars.len()) as u32);
        builder.declare_var(carry_var, I64);
        builder.def_var(carry_var, seed);
        carry_vars.insert(receiver_slot, carry_var);
    }
    Ok(carry_vars)
}

pub(super) fn verify_minimal_osr_storeback_direct_body() -> Result<(), String> {
    let mut func = cranelift_codegen::ir::Function::new();
    func.signature.params.push(AbiParam::new(I64));
    func.signature.returns.push(AbiParam::new(F64));

    let mut fb_ctx = FunctionBuilderContext::new();
    let mut builder = FunctionBuilder::new(&mut func, &mut fb_ctx);
    let entry = builder.create_block();
    builder.append_block_params_for_function_params(entry);
    builder.switch_to_block(entry);
    builder.seal_block(entry);

    let out_ptr = builder.block_params(entry)[0];
    let local_vars = [Variable::from_u32(0), Variable::from_u32(1)];
    builder.declare_var(local_vars[0], F64);
    builder.declare_var(local_vars[1], F64);
    let local0 = builder.ins().f64const(12.0);
    let local1 = builder.ins().f64const(34.0);
    builder.def_var(local_vars[0], local0);
    builder.def_var(local_vars[1], local1);

    emit_osr_storeback(
        &mut builder,
        out_ptr,
        &local_vars,
        &[0, 1],
        false,
        &std::collections::HashSet::new(),
        None,
    );
    let zero = builder.ins().f64const(0.0);
    builder.ins().return_(&[zero]);
    builder.finalize();

    let flags = settings::Flags::new(settings::builder());
    cranelift_codegen::verify_function(&func, &flags).map_err(|errors| {
        let pretty = cranelift_codegen::print_errors::pretty_verifier_error(&func, None, errors);
        format!("minimal OSR storeback direct body failed verifier:\n{pretty}")
    })
}

pub(super) fn emit_osr_storeback_dense(
    builder: &mut FunctionBuilder,
    ap: ClValue,
    local_vars: &[Variable],
    slots: &[usize],
    mixed_local_domains: Option<&[LocalDomain]>,
) {
    for (dense_index, &i) in slots.iter().enumerate() {
        let lv = builder.use_var(local_vars[i]);
        let out = if let Some(domains) = mixed_local_domains {
            domain_value_to_f64(builder, lv, domains[i])
        } else {
            lv
        };
        let offset = (dense_index * 8) as i32;
        builder.ins().store(MemFlags::trusted(), out, ap, offset);
    }
}

pub(super) fn emit_osr_storeback_dense_with_suffix_literals(
    builder: &mut FunctionBuilder,
    ap: ClValue,
    local_vars: &[Variable],
    slots: &[usize],
    mixed_local_domains: Option<&[LocalDomain]>,
    suffix_values: &[f64],
) {
    emit_osr_storeback_dense(builder, ap, local_vars, slots, mixed_local_domains);
    for (suffix_index, value) in suffix_values.iter().enumerate() {
        let out = builder.ins().f64const(*value);
        let dense_index = slots.len() + suffix_index;
        let offset = (dense_index * 8) as i32;
        builder.ins().store(MemFlags::trusted(), out, ap, offset);
    }
}
