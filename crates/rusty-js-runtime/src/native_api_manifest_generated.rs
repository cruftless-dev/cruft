
pub(crate) const fn string_char_code_at_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "charCodeAt",
        display_name: "charCodeAt",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_char_code_at_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_char_code_at_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "charCodeAt",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringCharCodeAt,
        fast_fn: "fast_string_char_code_at",
    })
}

pub(crate) const fn generated_string_char_code_at_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_char_code_at_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_char_code_at_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = string_char_code_at_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_char_code_at_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "charCodeAt",
        receiver: "String",
        kind: "MethodCall",
        arity: Some(1),
        extern_name: "ic_string_char_code_at",
    })
}

pub(crate) const fn string_char_code_at_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    Some(crate::native_api_manifest::GeneratedLejitExpectationSpec {
        key: "charCodeAt",
        receiver: rusty_js_jit::ic_table::ReceiverKind::String,
        kind: rusty_js_jit::ic_table::IcEntryKind::MethodCall { arity: 1 },
        arity: Some(1),
        extern_name: "ic_string_char_code_at",
        arg_domains: &[rusty_js_jit::ic_table::LejitValueDomain::Number],
        return_domain: rusty_js_jit::ic_table::LejitValueDomain::Number,
        override_guard: rusty_js_jit::ic_table::LejitOverrideGuard::MethodIdentityUnchanged,
        deopt_bailouts: &[
            "receiver-not-string",
            "arity-mismatch",
            "argument-not-number-or-undefined",
            "method-overridden",
        ],
    })
}

pub(crate) const fn string_char_code_at_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    Some(GeneratedCruftScriptStdlibSignatureSpec {
        api: "String.prototype.charCodeAt",
        receiver: "String",
        property: "charCodeAt",
        arity: 1,
        args: &["Number"],
        returns: &["Number"],
        nullish_receiver_rejects: true,
        boundary_safe: true,
    })
}

pub(crate) const fn string_to_lower_case_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toLowerCase",
        display_name: "toLowerCase",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_to_lower_case_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_to_lower_case_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "toLowerCase",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(0),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringToLowerCase,
        fast_fn: "fast_string_to_lower_case",
    })
}

pub(crate) const fn generated_string_to_lower_case_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_to_lower_case_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_to_lower_case_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = string_to_lower_case_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn string_to_lower_case_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_to_lower_case_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_to_lower_case_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_to_upper_case_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toUpperCase",
        display_name: "toUpperCase",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_to_upper_case_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_to_upper_case_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "toUpperCase",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(0),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringToUpperCase,
        fast_fn: "fast_string_to_upper_case",
    })
}

pub(crate) const fn generated_string_to_upper_case_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_to_upper_case_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_to_upper_case_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = string_to_upper_case_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn string_to_upper_case_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_to_upper_case_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_to_upper_case_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_trim_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "trim",
        display_name: "trim",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_trim_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_trim_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "trim",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(0),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringTrim,
        fast_fn: "fast_string_trim",
    })
}

pub(crate) const fn generated_string_trim_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_trim_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_trim_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 0] {
    let spec = string_trim_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn string_trim_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_trim_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_trim_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_includes_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "includes",
        display_name: "includes",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_includes_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::String],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_includes_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "includes",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringIncludes,
        fast_fn: "fast_string_includes",
    })
}

pub(crate) const fn generated_string_includes_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_includes_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_includes_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = string_includes_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_includes_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_includes_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_includes_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_starts_with_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "startsWith",
        display_name: "startsWith",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_starts_with_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::String],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_starts_with_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "startsWith",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringStartsWith,
        fast_fn: "fast_string_starts_with",
    })
}

pub(crate) const fn generated_string_starts_with_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_starts_with_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_starts_with_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = string_starts_with_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_starts_with_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_starts_with_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_starts_with_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_ends_with_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "endsWith",
        display_name: "endsWith",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_ends_with_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::String],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_ends_with_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "endsWith",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringEndsWith,
        fast_fn: "fast_string_ends_with",
    })
}

pub(crate) const fn generated_string_ends_with_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_ends_with_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_ends_with_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = string_ends_with_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_ends_with_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_ends_with_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_ends_with_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_index_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "indexOf",
        display_name: "indexOf",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_index_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::String],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_index_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "indexOf",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringIndexOf,
        fast_fn: "fast_string_index_of_1",
    })
}

pub(crate) const fn generated_string_index_of_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_index_of_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_index_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = string_index_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_index_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_index_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_index_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_last_index_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "lastIndexOf",
        display_name: "lastIndexOf",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_last_index_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::String],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_last_index_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_last_index_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = string_last_index_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_last_index_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_last_index_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_last_index_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_trim_start_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "trimStart",
        display_name: "trimStart",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_trim_start_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_trim_start_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_trim_start_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = string_trim_start_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn string_trim_start_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_trim_start_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_trim_start_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_trim_end_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "trimEnd",
        display_name: "trimEnd",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_trim_end_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_trim_end_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_trim_end_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = string_trim_end_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn string_trim_end_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_trim_end_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_trim_end_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_repeat_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "repeat",
        display_name: "repeat",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_repeat_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_repeat_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_repeat_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = string_repeat_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_repeat_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_repeat_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_repeat_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_pad_start_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "padStart",
        display_name: "padStart",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_pad_start_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_pad_start_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_pad_start_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = string_pad_start_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_pad_start_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_pad_start_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_pad_start_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_pad_end_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "padEnd",
        display_name: "padEnd",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_pad_end_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_pad_end_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_pad_end_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = string_pad_end_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_pad_end_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_pad_end_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_pad_end_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_char_at_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "charAt",
        display_name: "charAt",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_char_at_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::EmptyString,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::EmptyString,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_char_at_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_char_at_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = string_char_at_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_char_at_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_char_at_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_char_at_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_at_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "at",
        display_name: "at",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_at_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::String,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_at_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_at_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = string_at_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_at_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_at_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_at_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_slice_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "slice",
        display_name: "slice",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_slice_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::EmptyString,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::EmptyString,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_slice_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_slice_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 2] {
    let spec = string_slice_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn string_slice_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_slice_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_slice_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_substring_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "substring",
        display_name: "substring",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_substring_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::EmptyString,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::EmptyString,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_substring_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_substring_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = string_substring_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn string_substring_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_substring_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_substring_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_substr_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "substr",
        display_name: "substr",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_substr_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::EmptyString,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::EmptyString,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_substr_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn string_substr_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 2] {
    let spec = string_substr_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn string_substr_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn string_substr_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_substr_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn string_code_point_at_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "codePointAt",
        display_name: "codePointAt",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn string_code_point_at_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::String,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn string_code_point_at_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "codePointAt",
        receiver: crate::interp_ic_table::IhiReceiverKind::String,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::StringCodePointAt,
        fast_fn: "fast_string_code_point_at",
    })
}

pub(crate) const fn generated_string_code_point_at_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match string_code_point_at_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn string_code_point_at_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = string_code_point_at_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn string_code_point_at_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "codePointAt",
        receiver: "String",
        kind: "MethodCall",
        arity: Some(1),
        extern_name: "ic_string_code_point_at",
    })
}

pub(crate) const fn string_code_point_at_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn string_code_point_at_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_uint8_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readUInt8",
        display_name: "readUInt8",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_uint8_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 1,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::SingleByte,
    }
}

pub(crate) const fn buffer_read_uint8_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readUInt8",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadUInt8,
        fast_fn: "fast_buffer_read_u8",
    })
}

pub(crate) const fn generated_buffer_read_u_int8_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_uint8_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_uint8_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_uint8_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_uint8_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "readUInt8",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(1),
        extern_name: "ic_buffer_read_u8",
    })
}

pub(crate) const fn buffer_read_uint8_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_uint8_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_int8_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readInt8",
        display_name: "readInt8",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_int8_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 1,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::SingleByte,
    }
}

pub(crate) const fn buffer_read_int8_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readInt8",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadInt8,
        fast_fn: "fast_buffer_read_i8",
    })
}

pub(crate) const fn generated_buffer_read_int8_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_int8_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_int8_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_int8_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_int8_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_int8_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_int8_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_uint8_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeUInt8",
        display_name: "writeUInt8",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_uint8_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 1,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::SingleByte,
    }
}

pub(crate) const fn buffer_write_uint8_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeUInt8",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteUInt8,
        fast_fn: "fast_buffer_write_u8",
    })
}

pub(crate) const fn generated_buffer_write_u_int8_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_uint8_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_uint8_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_uint8_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_uint8_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "writeUInt8",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(2),
        extern_name: "ic_buffer_write_u8",
    })
}

pub(crate) const fn buffer_write_uint8_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_uint8_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_int8_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeInt8",
        display_name: "writeInt8",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_int8_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 1,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::SingleByte,
    }
}

pub(crate) const fn buffer_write_int8_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeInt8",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteInt8,
        fast_fn: "fast_buffer_write_i8",
    })
}

pub(crate) const fn generated_buffer_write_int8_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_int8_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_int8_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_int8_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_int8_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_int8_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_int8_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_uint16_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readUInt16LE",
        display_name: "readUInt16LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_uint16_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 2,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_uint16_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readUInt16LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadUInt16LE,
        fast_fn: "fast_buffer_read_u16le",
    })
}

pub(crate) const fn generated_buffer_read_u_int16_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_uint16_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_uint16_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_uint16_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_uint16_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "readUInt16LE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(1),
        extern_name: "ic_buffer_read_u16le",
    })
}

pub(crate) const fn buffer_read_uint16_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_uint16_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_uint16_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readUInt16BE",
        display_name: "readUInt16BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_uint16_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 2,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_uint16_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readUInt16BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadUInt16BE,
        fast_fn: "fast_buffer_read_u16be",
    })
}

pub(crate) const fn generated_buffer_read_u_int16_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_uint16_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_uint16_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_uint16_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_uint16_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "readUInt16BE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(1),
        extern_name: "ic_buffer_read_u16be",
    })
}

pub(crate) const fn buffer_read_uint16_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_uint16_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_int16_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readInt16LE",
        display_name: "readInt16LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_int16_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 2,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_int16_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readInt16LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadInt16LE,
        fast_fn: "fast_buffer_read_i16le",
    })
}

pub(crate) const fn generated_buffer_read_int16_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_int16_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_int16_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_int16_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_int16_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_int16_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_int16_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_int16_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readInt16BE",
        display_name: "readInt16BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_int16_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 2,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_int16_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readInt16BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadInt16BE,
        fast_fn: "fast_buffer_read_i16be",
    })
}

pub(crate) const fn generated_buffer_read_int16_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_int16_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_int16_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_int16_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_int16_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_int16_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_int16_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_uint16_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeUInt16LE",
        display_name: "writeUInt16LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_uint16_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 2,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_uint16_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeUInt16LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteUInt16LE,
        fast_fn: "fast_buffer_write_u16le",
    })
}

pub(crate) const fn generated_buffer_write_u_int16_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_uint16_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_uint16_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_uint16_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_uint16_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "writeUInt16LE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(2),
        extern_name: "ic_buffer_write_u16le",
    })
}

pub(crate) const fn buffer_write_uint16_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_uint16_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_uint16_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeUInt16BE",
        display_name: "writeUInt16BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_uint16_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 2,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_uint16_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeUInt16BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteUInt16BE,
        fast_fn: "fast_buffer_write_u16be",
    })
}

pub(crate) const fn generated_buffer_write_u_int16_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_uint16_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_uint16_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_uint16_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_uint16_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "writeUInt16BE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(2),
        extern_name: "ic_buffer_write_u16be",
    })
}

pub(crate) const fn buffer_write_uint16_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_uint16_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_int16_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeInt16LE",
        display_name: "writeInt16LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_int16_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 2,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_int16_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeInt16LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteInt16LE,
        fast_fn: "fast_buffer_write_i16le",
    })
}

pub(crate) const fn generated_buffer_write_int16_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_int16_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_int16_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_int16_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_int16_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_int16_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_int16_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_int16_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeInt16BE",
        display_name: "writeInt16BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_int16_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 2,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_int16_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeInt16BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteInt16BE,
        fast_fn: "fast_buffer_write_i16be",
    })
}

pub(crate) const fn generated_buffer_write_int16_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_int16_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_int16_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_int16_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_int16_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_int16_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_int16_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_uint32_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readUInt32LE",
        display_name: "readUInt32LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_uint32_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_uint32_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readUInt32LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadUInt32LE,
        fast_fn: "fast_buffer_read_u32le",
    })
}

pub(crate) const fn generated_buffer_read_u_int32_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_uint32_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_uint32_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_uint32_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_uint32_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "readUInt32LE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(1),
        extern_name: "ic_buffer_read_u32le",
    })
}

pub(crate) const fn buffer_read_uint32_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_uint32_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_uint32_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readUInt32BE",
        display_name: "readUInt32BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_uint32_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_uint32_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readUInt32BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadUInt32BE,
        fast_fn: "fast_buffer_read_u32be",
    })
}

pub(crate) const fn generated_buffer_read_u_int32_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_uint32_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_uint32_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_uint32_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_uint32_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "readUInt32BE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(1),
        extern_name: "jit_buffer_read_u32be",
    })
}

pub(crate) const fn buffer_read_uint32_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_uint32_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_int32_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readInt32LE",
        display_name: "readInt32LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_int32_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_int32_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readInt32LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadInt32LE,
        fast_fn: "fast_buffer_read_i32le",
    })
}

pub(crate) const fn generated_buffer_read_int32_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_int32_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_int32_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_int32_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_int32_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_int32_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_int32_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_int32_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readInt32BE",
        display_name: "readInt32BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_int32_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_int32_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readInt32BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadInt32BE,
        fast_fn: "fast_buffer_read_i32be",
    })
}

pub(crate) const fn generated_buffer_read_int32_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_int32_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_int32_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_int32_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_int32_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "readInt32BE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(1),
        extern_name: "ic_buffer_read_i32be",
    })
}

pub(crate) const fn buffer_read_int32_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_int32_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_uint32_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeUInt32LE",
        display_name: "writeUInt32LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_uint32_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_uint32_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeUInt32LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteUInt32LE,
        fast_fn: "fast_buffer_write_u32le",
    })
}

pub(crate) const fn generated_buffer_write_u_int32_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_uint32_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_uint32_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_uint32_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_uint32_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "writeUInt32LE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(2),
        extern_name: "ic_buffer_write_u32le",
    })
}

pub(crate) const fn buffer_write_uint32_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_uint32_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_uint32_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeUInt32BE",
        display_name: "writeUInt32BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_uint32_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_uint32_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeUInt32BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteUInt32BE,
        fast_fn: "fast_buffer_write_u32be",
    })
}

pub(crate) const fn generated_buffer_write_u_int32_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_uint32_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_uint32_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_uint32_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_uint32_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    Some(crate::native_api_manifest::GeneratedJitIcSpec {
        key: "writeUInt32BE",
        receiver: "Buffer",
        kind: "MethodCall",
        arity: Some(2),
        extern_name: "jit_buffer_write_u32be",
    })
}

pub(crate) const fn buffer_write_uint32_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_uint32_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_int32_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeInt32LE",
        display_name: "writeInt32LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_int32_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_int32_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeInt32LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteInt32LE,
        fast_fn: "fast_buffer_write_i32le",
    })
}

pub(crate) const fn generated_buffer_write_int32_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_int32_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_int32_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_int32_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_int32_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_int32_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_int32_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_int32_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeInt32BE",
        display_name: "writeInt32BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_int32_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_int32_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeInt32BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteInt32BE,
        fast_fn: "fast_buffer_write_i32be",
    })
}

pub(crate) const fn generated_buffer_write_int32_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_int32_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_int32_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_int32_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_int32_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_int32_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_int32_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_float_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readFloatLE",
        display_name: "readFloatLE",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_float_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_float_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readFloatLE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadFloatLE,
        fast_fn: "fast_buffer_read_f32le",
    })
}

pub(crate) const fn generated_buffer_read_float_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_float_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_float_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_float_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_float_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_float_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_float_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_float_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readFloatBE",
        display_name: "readFloatBE",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_float_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_float_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readFloatBE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadFloatBE,
        fast_fn: "fast_buffer_read_f32be",
    })
}

pub(crate) const fn generated_buffer_read_float_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_float_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_float_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_float_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_float_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_float_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_float_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_double_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readDoubleLE",
        display_name: "readDoubleLE",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_double_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_double_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readDoubleLE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadDoubleLE,
        fast_fn: "fast_buffer_read_f64le",
    })
}

pub(crate) const fn generated_buffer_read_double_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_double_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_double_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_double_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_double_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_double_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_double_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_double_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readDoubleBE",
        display_name: "readDoubleBE",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_double_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_double_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readDoubleBE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadDoubleBE,
        fast_fn: "fast_buffer_read_f64be",
    })
}

pub(crate) const fn generated_buffer_read_double_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_double_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_double_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_double_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_double_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_double_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_double_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_float_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeFloatLE",
        display_name: "writeFloatLE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_float_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_float_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeFloatLE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteFloatLE,
        fast_fn: "fast_buffer_write_f32le",
    })
}

pub(crate) const fn generated_buffer_write_float_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_float_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_float_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_float_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_float_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_float_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_float_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_float_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeFloatBE",
        display_name: "writeFloatBE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_float_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_float_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeFloatBE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteFloatBE,
        fast_fn: "fast_buffer_write_f32be",
    })
}

pub(crate) const fn generated_buffer_write_float_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_float_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_float_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_float_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_float_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_float_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_float_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_double_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeDoubleLE",
        display_name: "writeDoubleLE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_double_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_double_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeDoubleLE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteDoubleLE,
        fast_fn: "fast_buffer_write_f64le",
    })
}

pub(crate) const fn generated_buffer_write_double_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_double_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_double_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_double_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_double_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_double_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_double_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_double_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeDoubleBE",
        display_name: "writeDoubleBE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_double_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_double_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeDoubleBE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteDoubleBE,
        fast_fn: "fast_buffer_write_f64be",
    })
}

pub(crate) const fn generated_buffer_write_double_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_double_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_double_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_double_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_double_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_double_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_double_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_int_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeIntBE",
        display_name: "writeIntBE",
        length: 3,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_int_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "byteLength 1..6",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_int_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_write_int_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_write_int_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_int_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_int_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_int_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_int_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeIntLE",
        display_name: "writeIntLE",
        length: 3,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_int_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "byteLength 1..6",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_int_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_write_int_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_write_int_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_int_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_int_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_int_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_uint_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeUIntBE",
        display_name: "writeUIntBE",
        length: 3,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_uint_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "byteLength 1..6",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_uint_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_write_uint_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_write_uint_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_uint_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_uint_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_uint_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_uint_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeUIntLE",
        display_name: "writeUIntLE",
        length: 3,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_uint_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "byteLength 1..6",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_uint_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_write_uint_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_write_uint_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_uint_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_uint_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_uint_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_int_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readIntBE",
        display_name: "readIntBE",
        length: 2,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_int_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "byteLength 1..6",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_int_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_read_int_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_read_int_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_read_int_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_int_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_int_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_int_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readIntLE",
        display_name: "readIntLE",
        length: 2,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_int_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "byteLength 1..6",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_int_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_read_int_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_read_int_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_read_int_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_int_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_int_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_uint_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readUIntBE",
        display_name: "readUIntBE",
        length: 2,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_uint_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "byteLength 1..6",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_uint_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_read_uint_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_read_uint_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_read_uint_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_uint_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_uint_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_uint_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readUIntLE",
        display_name: "readUIntLE",
        length: 2,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_uint_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "byteLength 1..6",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_uint_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_read_uint_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_read_uint_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_read_uint_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_uint_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_uint_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_big_uint64_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readBigUInt64LE",
        display_name: "readBigUInt64LE",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_big_uint64_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::BigInt],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_big_uint64_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readBigUInt64LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadBigUInt64LE,
        fast_fn: "fast_buffer_read_big_u64le",
    })
}

pub(crate) const fn generated_buffer_read_big_uint64_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_big_uint64_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_big_uint64_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_big_uint64_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_big_uint64_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_big_uint64_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_big_uint64_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_big_uint64_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readBigUInt64BE",
        display_name: "readBigUInt64BE",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_big_uint64_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::BigInt],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_big_uint64_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readBigUInt64BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadBigUInt64BE,
        fast_fn: "fast_buffer_read_big_u64be",
    })
}

pub(crate) const fn generated_buffer_read_big_uint64_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_big_uint64_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_big_uint64_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_big_uint64_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_big_uint64_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_big_uint64_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_big_uint64_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_big_int64_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readBigInt64LE",
        display_name: "readBigInt64LE",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_big_int64_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::BigInt],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_read_big_int64_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readBigInt64LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadBigInt64LE,
        fast_fn: "fast_buffer_read_big_i64le",
    })
}

pub(crate) const fn generated_buffer_read_big_int64_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_big_int64_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_big_int64_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_big_int64_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_big_int64_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_big_int64_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_big_int64_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_read_big_int64_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "readBigInt64BE",
        display_name: "readBigInt64BE",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_read_big_int64_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::BigInt],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_read_big_int64_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "readBigInt64BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(1),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferReadBigInt64BE,
        fast_fn: "fast_buffer_read_big_i64be",
    })
}

pub(crate) const fn generated_buffer_read_big_int64_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_read_big_int64_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_read_big_int64_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_read_big_int64_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_read_big_int64_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_read_big_int64_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_read_big_int64_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_big_uint64_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeBigUInt64LE",
        display_name: "writeBigUInt64LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_big_uint64_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::BigInt,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_big_uint64_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeBigUInt64LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteBigUInt64LE,
        fast_fn: "fast_buffer_write_big_u64le",
    })
}

pub(crate) const fn generated_buffer_write_big_uint64_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_big_uint64_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_big_uint64_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_big_uint64_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_big_uint64_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_big_uint64_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_big_uint64_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_big_uint64_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeBigUInt64BE",
        display_name: "writeBigUInt64BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_big_uint64_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::BigInt,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_big_uint64_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeBigUInt64BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteBigUInt64BE,
        fast_fn: "fast_buffer_write_big_u64be",
    })
}

pub(crate) const fn generated_buffer_write_big_uint64_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_big_uint64_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_big_uint64_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_big_uint64_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_big_uint64_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_big_uint64_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_big_uint64_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_big_int64_le_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeBigInt64LE",
        display_name: "writeBigInt64LE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_big_int64_le_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::BigInt,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Little,
    }
}

pub(crate) const fn buffer_write_big_int64_le_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeBigInt64LE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteBigInt64LE,
        fast_fn: "fast_buffer_write_big_i64le",
    })
}

pub(crate) const fn generated_buffer_write_big_int64_le_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_big_int64_le_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_big_int64_le_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_big_int64_le_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_big_int64_le_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_big_int64_le_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_big_int64_le_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_big_int64_be_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "writeBigInt64BE",
        display_name: "writeBigInt64BE",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_big_int64_be_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::BigInt,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "fixed",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::Big,
    }
}

pub(crate) const fn buffer_write_big_int64_be_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    Some(crate::native_api_manifest::GeneratedIhiSpec {
        key: "writeBigInt64BE",
        receiver: crate::interp_ic_table::IhiReceiverKind::Buffer,
        arity: Some(2),
        cached_id_field: crate::interp_ic_table::IhiCachedField::BufferWriteBigInt64BE,
        fast_fn: "fast_buffer_write_big_i64be",
    })
}

pub(crate) const fn generated_buffer_write_big_int64_be_ihi_entry(
    fast: fn(&mut crate::Runtime, &crate::Value, &[crate::Value]) -> Option<crate::Value>,
) -> crate::interp_ic_table::IhiEntry {
    let spec = match buffer_write_big_int64_be_generated_ihi_spec() {
        Some(spec) => spec,
        None => panic!("generated IHI entry requested for a row without IHI facts"),
    };
    crate::interp_ic_table::IhiEntry {
        key: spec.key,
        receiver: spec.receiver,
        arity: spec.arity,
        cached_id_field: spec.cached_id_field,
        fast,
    }
}

pub(crate) fn buffer_write_big_int64_be_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_write_big_int64_be_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_big_int64_be_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_big_int64_be_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_big_int64_be_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_to_string_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toString",
        display_name: "toString",
        length: 3,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_to_string_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::String,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "optional-overload:encoding,start,end",
        encoding_policy: "strict-label-or-ERR_UNKNOWN_ENCODING",
        range_window: "start/end clamp to receiver byteLength",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_UNKNOWN_ENCODING"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_to_string_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_to_string_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_to_string_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_to_string_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_to_string_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_to_string_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_write_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "write",
        display_name: "write",
        length: 4,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_write_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 4,
        args: &[
            crate::native_api_manifest::NativeApiDomain::String,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::String,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "optional-overload:string,offset,length,encoding",
        encoding_policy: "strict-label-or-ERR_UNKNOWN_ENCODING",
        range_window: "offset/length bounded by receiver byteLength",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_UNKNOWN_ENCODING"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_write_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_write_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 4] {
    let spec = buffer_write_generated_validation_spec();
    debug_assert_eq!(spec.arity, 4);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
        args.get(3).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_write_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_write_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_write_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_byte_length_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "byteLength",
        display_name: "byteLength",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_byte_length_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::String,
            crate::native_api_manifest::NativeApiDomain::String,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "string-or-buffer-arraybuffer-view,optional-encoding",
        encoding_policy: "nominal-size-unknown-falls-back-to-utf8",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_byte_length_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_byte_length_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_static_byte_length_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_static_byte_length_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_byte_length_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_byte_length_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_is_encoding_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isEncoding",
        display_name: "isEncoding",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_is_encoding_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::String],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "encoding-label-or-non-string-false",
        encoding_policy: "label-membership-predicate",
        range_window: "none",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_is_encoding_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_is_encoding_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_static_is_encoding_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_static_is_encoding_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_is_encoding_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_is_encoding_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_from_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "from",
        display_name: "from",
        length: 3,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_from_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[crate::native_api_manifest::NativeApiDomain::String, crate::native_api_manifest::NativeApiDomain::String, crate::native_api_manifest::NativeApiDomain::Undefined],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "string/array/array-like/ArrayBuffer/TypedArray/DataView/json-buffer, optional encoding/window overloads",
        encoding_policy: "strict-label-or-ERR_UNKNOWN_ENCODING",
        range_window: "allocates new Buffer except ArrayBuffer overload shares byte window",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[
            "ERR_UNKNOWN_ENCODING",
            "ERR_INVALID_ARG_TYPE",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_from_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_from_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_static_from_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_static_from_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_from_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_from_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_includes_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "includes",
        display_name: "includes",
        length: 4,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_includes_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::String,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape:
            "number|string|Buffer|Uint8Array needle, optional offset, optional encoding",
        encoding_policy: "string needles use strict label or ERR_UNKNOWN_ENCODING",
        range_window: "relative search offset, negative-from-end",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_UNKNOWN_ENCODING", "ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_includes_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_includes_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_includes_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_includes_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_includes_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_includes_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_index_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "indexOf",
        display_name: "indexOf",
        length: 4,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_index_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::String,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape:
            "number|string|Buffer|Uint8Array needle, optional offset, optional encoding",
        encoding_policy: "string needles use strict label or ERR_UNKNOWN_ENCODING",
        range_window: "relative search offset, negative-from-end, -1 on miss",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_UNKNOWN_ENCODING", "ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_index_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_index_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_index_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_index_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_index_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_index_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_last_index_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "lastIndexOf",
        display_name: "lastIndexOf",
        length: 4,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_last_index_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::String,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape:
            "number|string|Buffer|Uint8Array needle, optional offset, optional encoding",
        encoding_policy: "string needles use strict label or ERR_UNKNOWN_ENCODING",
        range_window: "reverse relative search offset, negative-from-end, -1 on miss",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_UNKNOWN_ENCODING", "ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_last_index_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_last_index_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_last_index_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_last_index_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_last_index_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_last_index_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_equals_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "equals",
        display_name: "equals",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_equals_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "Buffer-or-Uint8Array target only",
        encoding_policy: "none",
        range_window: "full-buffer byte equality",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_equals_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_equals_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = buffer_equals_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_equals_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_equals_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_equals_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_compare_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "compare",
        display_name: "compare",
        length: 5,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_compare_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 5,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "Buffer-or-Uint8Array target plus optional target/source windows",
        encoding_policy: "none",
        range_window: "targetStart,targetEnd,sourceStart,sourceEnd byte windows",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_compare_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_compare_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 5] {
    let spec = buffer_compare_generated_validation_spec();
    debug_assert_eq!(spec.arity, 5);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
        args.get(3).cloned().unwrap_or(crate::Value::Undefined),
        args.get(4).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_compare_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_compare_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_compare_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_compare_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "compare",
        display_name: "compare",
        length: 2,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_compare_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::Buffer,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "two Buffer-or-Uint8Array operands",
        encoding_policy: "none",
        range_window: "full-buffer byte lexicographic order",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_compare_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_compare_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_static_compare_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_static_compare_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_compare_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_compare_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_copy_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "copy",
        display_name: "copy",
        length: 4,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_copy_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 4,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "target Buffer/Uint8Array plus targetStart, sourceStart, sourceEnd",
        encoding_policy: "none",
        range_window: "target/source byte windows, clamped copy count",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_copy_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_copy_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 4] {
    let spec = buffer_copy_generated_validation_spec();
    debug_assert_eq!(spec.arity, 4);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
        args.get(3).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_copy_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_copy_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_copy_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_fill_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "fill",
        display_name: "fill",
        length: 4,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_fill_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 4,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::String,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "number|string|Buffer|Uint8Array value plus offset,end,encoding",
        encoding_policy: "string fill uses strict label or ERR_UNKNOWN_ENCODING",
        range_window: "offset/end byte window, fill bytes cycle",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_UNKNOWN_ENCODING", "ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_fill_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_fill_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 4] {
    let spec = buffer_fill_generated_validation_spec();
    debug_assert_eq!(spec.arity, 4);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
        args.get(3).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_fill_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_fill_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_fill_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_slice_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "slice",
        display_name: "slice",
        length: 2,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_slice_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "start,end relative indexes",
        encoding_policy: "none",
        range_window: "returns Buffer view over byte window; negative offsets clamp",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_slice_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_slice_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 2] {
    let spec = buffer_slice_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_slice_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_slice_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_slice_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_subarray_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "subarray",
        display_name: "subarray",
        length: 2,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_subarray_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "start,end relative indexes",
        encoding_policy: "none",
        range_window: "returns Buffer view over byte window; negative offsets clamp",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_subarray_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_subarray_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_subarray_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_subarray_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_subarray_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_subarray_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "alloc",
        display_name: "alloc",
        length: 3,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_alloc_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::String,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "size, optional fill value, optional encoding",
        encoding_policy: "string fill uses strict label or ERR_UNKNOWN_ENCODING",
        range_window: "allocates zero-filled or fill-cycled Buffer",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[
            "ERR_OUT_OF_RANGE",
            "ERR_INVALID_ARG_TYPE",
            "ERR_UNKNOWN_ENCODING",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_alloc_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_alloc_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = buffer_static_alloc_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_static_alloc_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_unsafe_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "allocUnsafe",
        display_name: "allocUnsafe",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_alloc_unsafe_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "size only",
        encoding_policy: "none",
        range_window: "allocates Buffer of requested byte length",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_OUT_OF_RANGE", "ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_alloc_unsafe_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_alloc_unsafe_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_static_alloc_unsafe_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_static_alloc_unsafe_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_unsafe_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_unsafe_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_unsafe_slow_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "allocUnsafeSlow",
        display_name: "allocUnsafeSlow",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_alloc_unsafe_slow_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "size only",
        encoding_policy: "none",
        range_window: "allocates Buffer of requested byte length",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_OUT_OF_RANGE", "ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_alloc_unsafe_slow_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_alloc_unsafe_slow_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_static_alloc_unsafe_slow_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_static_alloc_unsafe_slow_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_unsafe_slow_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_alloc_unsafe_slow_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_concat_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "concat",
        display_name: "concat",
        length: 2,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_concat_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Buffer,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array of Buffer/Uint8Array plus optional totalLength",
        encoding_policy: "none",
        range_window: "concatenates, truncates, or zero-fills to totalLength",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &["ERR_INVALID_ARG_TYPE"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_concat_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_concat_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = buffer_static_concat_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn buffer_static_concat_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_concat_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_concat_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_is_buffer_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isBuffer",
        display_name: "isBuffer",
        length: 1,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn buffer_static_is_buffer_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "single value brand predicate",
        encoding_policy: "none",
        range_window: "true only for runtime Buffer brand",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_is_buffer_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_is_buffer_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = buffer_static_is_buffer_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn buffer_static_is_buffer_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_is_buffer_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_is_buffer_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn buffer_static_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "of",
        display_name: "of",
        length: 0,
        writable: true,
        enumerable: true,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn buffer_static_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Buffer,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Buffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "variadic byte values",
        encoding_policy: "none",
        range_window: "allocates Buffer from ToUint8 argument bytes",
        receiver_semantics: "ordinary",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn buffer_static_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn buffer_static_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = buffer_static_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn buffer_static_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn buffer_static_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn buffer_static_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_static_is_array_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isArray",
        display_name: "isArray",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_static_is_array_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-brand",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_static_is_array_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_static_is_array_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_static_is_array_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_static_is_array_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_static_is_array_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_static_is_array_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_at_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "at",
        display_name: "at",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_at_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_at_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_at_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_at_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_at_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_at_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_at_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_includes_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "includes",
        display_name: "includes",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_includes_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_includes_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_includes_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_includes_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_includes_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_includes_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_includes_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_index_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "indexOf",
        display_name: "indexOf",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_index_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_index_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_index_of_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_index_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_index_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_index_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_index_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_last_index_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "lastIndexOf",
        display_name: "lastIndexOf",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_last_index_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_last_index_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_last_index_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_last_index_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_last_index_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_last_index_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_last_index_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_find_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "find",
        display_name: "find",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_find_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "predicate-forward",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_find_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_find_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_find_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_find_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_find_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_find_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_find_index_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "findIndex",
        display_name: "findIndex",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_find_index_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "predicate-forward",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_find_index_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_find_index_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_find_index_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_find_index_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_find_index_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_find_index_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_find_last_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "findLast",
        display_name: "findLast",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_find_last_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "predicate-reverse",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_find_last_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_find_last_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_find_last_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_find_last_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_find_last_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_find_last_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_find_last_index_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "findLastIndex",
        display_name: "findLastIndex",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_find_last_index_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-scalar-search",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "predicate-reverse",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_find_last_index_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_find_last_index_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_find_last_index_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_find_last_index_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_find_last_index_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_find_last_index_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_for_each_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "forEach",
        display_name: "forEach",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_for_each_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-iteration-callback",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "iteration-forward-side-effect",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_for_each_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_for_each_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_for_each_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_for_each_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_for_each_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_for_each_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_map_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "map",
        display_name: "map",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_map_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-iteration-callback",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "iteration-forward-map",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_map_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_map_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_map_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_map_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_map_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_map_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_filter_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "filter",
        display_name: "filter",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_filter_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-iteration-callback",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "iteration-forward-filter",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_filter_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_filter_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_filter_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_filter_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_filter_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_filter_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_some_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "some",
        display_name: "some",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_some_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-iteration-callback",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "iteration-forward-some",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_some_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_some_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_some_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_some_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_some_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_some_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_every_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "every",
        display_name: "every",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_every_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-iteration-callback",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "iteration-forward-every",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_every_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_every_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_every_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_every_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_every_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_every_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_reduce_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "reduce",
        display_name: "reduce",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_reduce_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-iteration-callback",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "reducer-forward",
        error_codes: &[
            "TypeError:callback-not-callable",
            "TypeError:empty-without-initial-value",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_reduce_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_reduce_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_reduce_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_reduce_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_reduce_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_reduce_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_reduce_right_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "reduceRight",
        display_name: "reduceRight",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_reduce_right_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-iteration-callback",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "reducer-reverse",
        error_codes: &[
            "TypeError:callback-not-callable",
            "TypeError:empty-without-initial-value",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_reduce_right_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_reduce_right_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_reduce_right_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_reduce_right_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_reduce_right_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_reduce_right_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_flat_map_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "flatMap",
        display_name: "flatMap",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_flat_map_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-iteration-callback",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "array-like",
        callback_policy: "iteration-forward-flat-map",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_flat_map_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_flat_map_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_flat_map_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_flat_map_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_flat_map_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_flat_map_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_push_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "push",
        display_name: "push",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_push_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-length-mutating",
        encoding_policy: "none",
        range_window: "length-append",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_push_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_push_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_push_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_push_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_push_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_push_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_pop_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "pop",
        display_name: "pop",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_pop_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 0,
        args: &[],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-length-mutating",
        encoding_policy: "none",
        range_window: "length-tail-delete",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_pop_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_pop_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 0] {
    let spec = array_pop_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_pop_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_pop_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_pop_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_shift_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "shift",
        display_name: "shift",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_shift_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 0,
        args: &[],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-length-mutating",
        encoding_policy: "none",
        range_window: "length-head-shift",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_shift_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_shift_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 0] {
    let spec = array_shift_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_shift_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_shift_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_shift_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_unshift_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "unshift",
        display_name: "unshift",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_unshift_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-length-mutating",
        encoding_policy: "none",
        range_window: "length-head-insert",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_unshift_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_unshift_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_unshift_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_unshift_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_unshift_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_unshift_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_reverse_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "reverse",
        display_name: "reverse",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_reverse_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-inplace-mutation",
        encoding_policy: "none",
        range_window: "whole-length",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_reverse_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_reverse_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 0] {
    let spec = array_reverse_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_reverse_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_reverse_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_reverse_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_splice_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "splice",
        display_name: "splice",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_splice_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::ClampedIndex,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-structural-edit",
        encoding_policy: "none",
        range_window: "start-delete-insert",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &["TypeError:length-limit"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_splice_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_splice_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 2] {
    let spec = array_splice_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn array_splice_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_splice_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_splice_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_copy_within_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "copyWithin",
        display_name: "copyWithin",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_copy_within_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::ClampedIndex,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-inplace-mutation",
        encoding_policy: "none",
        range_window: "target-start-end",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_copy_within_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_copy_within_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = array_copy_within_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn array_copy_within_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_copy_within_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_copy_within_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_fill_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "fill",
        display_name: "fill",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_fill_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::ClampedIndex,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-inplace-mutation",
        encoding_policy: "none",
        range_window: "start-end-fill",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_fill_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_fill_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_fill_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_fill_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_fill_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_fill_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_slice_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "slice",
        display_name: "slice",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_slice_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::ClampedIndex,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-allocation-species",
        encoding_policy: "none",
        range_window: "start-end-copy",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_slice_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_slice_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 2] {
    let spec = array_slice_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn array_slice_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_slice_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_slice_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_concat_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "concat",
        display_name: "concat",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_concat_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-allocation-species",
        encoding_policy: "none",
        range_window: "concat-spread",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_concat_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_concat_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_concat_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_concat_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_concat_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_concat_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_sort_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "sort",
        display_name: "sort",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_sort_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "array-sort-comparator",
        encoding_policy: "none",
        range_window: "whole-length-sort",
        receiver_semantics: "array-like",
        callback_policy: "sort-compare",
        error_codes: &[
            "TypeError:compare-not-callable",
            "TypeError:compare-result-symbol",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_sort_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_sort_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = array_sort_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_sort_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_sort_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_sort_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_flat_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "flat",
        display_name: "flat",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_flat_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Array,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::ClampedIndex,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "array-flattening",
        encoding_policy: "none",
        range_window: "depth-flatten",
        receiver_semantics: "array-like",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_flat_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_flat_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 0] {
    let spec = array_flat_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_flat_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_flat_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_flat_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_int8_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getInt8",
        display_name: "getInt8",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_int8_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-byte-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 1,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::SingleByte,
    }
}

pub(crate) const fn data_view_get_int8_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_int8_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_int8_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_int8_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_int8_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_int8_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_uint8_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUint8",
        display_name: "getUint8",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_uint8_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-byte-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 1,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::SingleByte,
    }
}

pub(crate) const fn data_view_get_uint8_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_uint8_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_uint8_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_uint8_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_uint8_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_uint8_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_int8_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setInt8",
        display_name: "setInt8",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_int8_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-byte-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 1,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::SingleByte,
    }
}

pub(crate) const fn data_view_set_int8_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_int8_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_int8_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_int8_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_int8_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_int8_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_uint8_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUint8",
        display_name: "setUint8",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_uint8_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-byte-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 1,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::SingleByte,
    }
}

pub(crate) const fn data_view_set_uint8_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_uint8_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_uint8_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_uint8_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_uint8_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_uint8_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_int16_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getInt16",
        display_name: "getInt16",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_int16_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 2,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_int16_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_int16_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_int16_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_int16_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_int16_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_int16_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_uint16_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUint16",
        display_name: "getUint16",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_uint16_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 2,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_uint16_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_uint16_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_uint16_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_uint16_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_uint16_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_uint16_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_int16_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setInt16",
        display_name: "setInt16",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_int16_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 2,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_int16_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_int16_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_int16_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_int16_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_int16_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_int16_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_uint16_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUint16",
        display_name: "setUint16",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_uint16_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 2,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_uint16_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_uint16_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_uint16_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_uint16_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_uint16_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_uint16_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_int32_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getInt32",
        display_name: "getInt32",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_int32_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_int32_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_int32_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_int32_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_int32_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_int32_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_int32_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_uint32_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUint32",
        display_name: "getUint32",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_uint32_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 4,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_uint32_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_uint32_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_uint32_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_uint32_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_uint32_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_uint32_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_int32_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setInt32",
        display_name: "setInt32",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_int32_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 4,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_int32_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_int32_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_int32_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_int32_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_int32_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_int32_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_uint32_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUint32",
        display_name: "setUint32",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_uint32_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 4,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_uint32_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_uint32_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_uint32_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_uint32_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_uint32_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_uint32_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_float16_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getFloat16",
        display_name: "getFloat16",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_float16_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 2,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_float16_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_float16_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_float16_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_float16_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_float16_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_float16_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_float32_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getFloat32",
        display_name: "getFloat32",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_float32_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 4,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_float32_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_float32_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_float32_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_float32_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_float32_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_float32_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_float64_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getFloat64",
        display_name: "getFloat64",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_float64_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 8,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_float64_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_float64_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_float64_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_float64_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_float64_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_float64_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_float16_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setFloat16",
        display_name: "setFloat16",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_float16_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 2,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_float16_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_float16_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_float16_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_float16_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_float16_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_float16_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_float32_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setFloat32",
        display_name: "setFloat32",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_float32_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 4,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_float32_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_float32_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_float32_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_float32_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_float32_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_float32_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_float64_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setFloat64",
        display_name: "setFloat64",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_float64_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 8,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_float64_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_float64_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_float64_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_float64_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_float64_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_float64_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_big_int64_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getBigInt64",
        display_name: "getBigInt64",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_big_int64_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::BigInt],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_big_int64_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_big_int64_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_big_int64_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_big_int64_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_big_int64_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_big_int64_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_get_big_uint64_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getBigUint64",
        display_name: "getBigUint64",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_get_big_uint64_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::BigInt],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "dataview-endian-get",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
        ],
        byte_width: 8,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_get_big_uint64_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_get_big_uint64_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = data_view_get_big_uint64_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn data_view_get_big_uint64_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_get_big_uint64_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_get_big_uint64_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_big_int64_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setBigInt64",
        display_name: "setBigInt64",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_big_int64_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::BigInt,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
            "TypeError:bigint-value-required",
        ],
        byte_width: 8,
        signed: true,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_big_int64_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_big_int64_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_big_int64_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_big_int64_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_big_int64_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_big_int64_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn data_view_set_big_uint64_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setBigUint64",
        display_name: "setBigUint64",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn data_view_set_big_uint64_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::DataView,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::BigInt,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "dataview-endian-set",
        encoding_policy: "none",
        range_window: "byte-offset",
        receiver_semantics: "dataview-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "RangeError:offset-out-of-range",
            "TypeError:detached-buffer",
            "TypeError:bigint-value-required",
        ],
        byte_width: 8,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::RuntimeFlag,
    }
}

pub(crate) const fn data_view_set_big_uint64_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn data_view_set_big_uint64_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = data_view_set_big_uint64_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn data_view_set_big_uint64_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn data_view_set_big_uint64_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn data_view_set_big_uint64_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_at_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "at",
        display_name: "at",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_at_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::BigInt,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::Undefined,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "typedarray-relative-index",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_at_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_at_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = typed_array_at_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn typed_array_at_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_at_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_at_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_includes_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "includes",
        display_name: "includes",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_includes_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "typedarray-search-value-from-index",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_includes_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_includes_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = typed_array_includes_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn typed_array_includes_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_includes_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_includes_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_index_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "indexOf",
        display_name: "indexOf",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_index_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "typedarray-search-value-from-index",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_index_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_index_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = typed_array_index_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn typed_array_index_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_index_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_index_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_last_index_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "lastIndexOf",
        display_name: "lastIndexOf",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_last_index_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "typedarray-search-value-from-index",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_last_index_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_last_index_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = typed_array_last_index_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn typed_array_last_index_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_last_index_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_last_index_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_fill_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "fill",
        display_name: "fill",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_fill_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "typedarray-value-start-end",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "TypeError:detached-buffer",
            "TypeError:bigint-value-required",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_fill_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_fill_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = typed_array_fill_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn typed_array_fill_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_fill_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_fill_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_reverse_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "reverse",
        display_name: "reverse",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_reverse_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "typedarray-in-place-reorder",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_reverse_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_reverse_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = typed_array_reverse_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn typed_array_reverse_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_reverse_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_reverse_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_copy_within_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "copyWithin",
        display_name: "copyWithin",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_copy_within_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "typedarray-target-start-end",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_copy_within_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_copy_within_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = typed_array_copy_within_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn typed_array_copy_within_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_copy_within_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_copy_within_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_set_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "set",
        display_name: "set",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_set_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "typedarray-source-offset",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "TypeError:detached-buffer",
            "RangeError:offset-out-of-range",
            "TypeError:bigint-value-required",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_set_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_set_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = typed_array_set_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn typed_array_set_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_set_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_set_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_slice_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "slice",
        display_name: "slice",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_slice_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "typedarray-start-end-copy",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "TypeError:detached-buffer",
            "TypeError:species-constructor",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_slice_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_slice_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = typed_array_slice_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn typed_array_slice_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_slice_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_slice_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_subarray_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "subarray",
        display_name: "subarray",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_subarray_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "typedarray-start-end-view",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_subarray_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_subarray_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = typed_array_subarray_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn typed_array_subarray_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_subarray_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_subarray_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_to_reversed_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toReversed",
        display_name: "toReversed",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_to_reversed_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "typedarray-change-by-copy-reverse",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_to_reversed_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_to_reversed_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = typed_array_to_reversed_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn typed_array_to_reversed_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_to_reversed_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_to_reversed_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn typed_array_to_sorted_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toSorted",
        display_name: "toSorted",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn typed_array_to_sorted_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::TypedArray,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "typedarray-change-by-copy-sort",
        encoding_policy: "none",
        range_window: "element-index",
        receiver_semantics: "typedarray-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "TypeError:detached-buffer",
            "TypeError:callback-not-callable",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn typed_array_to_sorted_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn typed_array_to_sorted_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = typed_array_to_sorted_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn typed_array_to_sorted_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn typed_array_to_sorted_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn typed_array_to_sorted_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_constructor_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "ArrayBuffer",
        display_name: "ArrayBuffer",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn array_buffer_constructor_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::ArrayBuffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "arraybuffer-constructor-length-options",
        encoding_policy: "none",
        range_window: "byte-length",
        receiver_semantics: "arraybuffer-construct-only",
        callback_policy: "none",
        error_codes: &[
            "TypeError:plain-call",
            "RangeError:invalid-byte-length",
            "RangeError:max-byte-length",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_constructor_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_constructor_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_buffer_constructor_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_buffer_constructor_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_constructor_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_constructor_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_byte_length_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "byteLength",
        display_name: "get byteLength",
        length: 0,
        writable: false,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_accessor_byte_length_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "zero-arg-accessor",
        encoding_policy: "none",
        range_window: "byte-length",
        receiver_semantics: "arraybuffer-lifecycle-accessor",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_accessor_byte_length_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_accessor_byte_length_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = array_buffer_accessor_byte_length_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_buffer_accessor_byte_length_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_byte_length_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_byte_length_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_max_byte_length_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "maxByteLength",
        display_name: "get maxByteLength",
        length: 0,
        writable: false,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_accessor_max_byte_length_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "zero-arg-accessor",
        encoding_policy: "none",
        range_window: "byte-length",
        receiver_semantics: "arraybuffer-lifecycle-accessor",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_accessor_max_byte_length_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_accessor_max_byte_length_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = array_buffer_accessor_max_byte_length_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_buffer_accessor_max_byte_length_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_max_byte_length_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_max_byte_length_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_detached_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "detached",
        display_name: "get detached",
        length: 0,
        writable: false,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_accessor_detached_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "zero-arg-accessor",
        encoding_policy: "none",
        range_window: "detach-state",
        receiver_semantics: "arraybuffer-lifecycle-accessor",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_accessor_detached_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_accessor_detached_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = array_buffer_accessor_detached_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_buffer_accessor_detached_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_detached_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_detached_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_resizable_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "resizable",
        display_name: "get resizable",
        length: 0,
        writable: false,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_accessor_resizable_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "zero-arg-accessor",
        encoding_policy: "none",
        range_window: "resizable-state",
        receiver_semantics: "arraybuffer-lifecycle-accessor",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_accessor_resizable_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_accessor_resizable_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = array_buffer_accessor_resizable_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_buffer_accessor_resizable_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_resizable_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_accessor_resizable_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn shared_array_buffer_constructor_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "SharedArrayBuffer",
        display_name: "SharedArrayBuffer",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn shared_array_buffer_constructor_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::SharedArrayBuffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::SharedArrayBuffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "sharedarraybuffer-constructor-length-options",
        encoding_policy: "none",
        range_window: "byte-length",
        receiver_semantics: "sharedarraybuffer-construct-only",
        callback_policy: "none",
        error_codes: &["TypeError:plain-call", "RangeError:invalid-byte-length"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn shared_array_buffer_constructor_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn shared_array_buffer_constructor_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = shared_array_buffer_constructor_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn shared_array_buffer_constructor_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn shared_array_buffer_constructor_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn shared_array_buffer_constructor_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn shared_array_buffer_accessor_byte_length_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "byteLength",
        display_name: "get byteLength",
        length: 0,
        writable: false,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn shared_array_buffer_accessor_byte_length_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::SharedArrayBuffer,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "zero-arg-accessor",
        encoding_policy: "none",
        range_window: "byte-length",
        receiver_semantics: "sharedarraybuffer-lifecycle-accessor",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn shared_array_buffer_accessor_byte_length_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn shared_array_buffer_accessor_byte_length_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = shared_array_buffer_accessor_byte_length_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn shared_array_buffer_accessor_byte_length_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn shared_array_buffer_accessor_byte_length_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn shared_array_buffer_accessor_byte_length_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn shared_array_buffer_slice_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "slice",
        display_name: "slice",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn shared_array_buffer_slice_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::SharedArrayBuffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::SharedArrayBuffer],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "sharedarraybuffer-start-end-copy",
        encoding_policy: "none",
        range_window: "byte-index",
        receiver_semantics: "sharedarraybuffer-brand",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn shared_array_buffer_slice_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn shared_array_buffer_slice_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = shared_array_buffer_slice_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn shared_array_buffer_slice_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn shared_array_buffer_slice_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn shared_array_buffer_slice_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_static_is_view_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isView",
        display_name: "isView",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_static_is_view_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "buffer-view-brand",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "arraybuffer-static",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_static_is_view_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_static_is_view_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_buffer_static_is_view_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_buffer_static_is_view_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_static_is_view_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_static_is_view_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_slice_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "slice",
        display_name: "slice",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_slice_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "arraybuffer-start-end-copy",
        encoding_policy: "none",
        range_window: "byte-index",
        receiver_semantics: "arraybuffer-brand-detach",
        callback_policy: "none",
        error_codes: &["TypeError:invalid-receiver", "TypeError:detached-buffer"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_slice_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_slice_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = array_buffer_slice_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn array_buffer_slice_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_slice_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_slice_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_resize_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "resize",
        display_name: "resize",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_resize_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Undefined],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "arraybuffer-new-byte-length",
        encoding_policy: "none",
        range_window: "byte-index",
        receiver_semantics: "arraybuffer-resizable-brand-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "TypeError:detached-buffer",
            "TypeError:not-resizable",
            "RangeError:max-byte-length",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_resize_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_resize_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = array_buffer_resize_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn array_buffer_resize_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_resize_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_resize_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_transfer_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "transfer",
        display_name: "transfer",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_transfer_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "arraybuffer-optional-new-byte-length",
        encoding_policy: "none",
        range_window: "byte-index",
        receiver_semantics: "arraybuffer-transfer-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "TypeError:detached-buffer",
            "RangeError:max-byte-length",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_transfer_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_transfer_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = array_buffer_transfer_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_buffer_transfer_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_transfer_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_transfer_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn array_buffer_transfer_to_fixed_length_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "transferToFixedLength",
        display_name: "transferToFixedLength",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn array_buffer_transfer_to_fixed_length_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::ArrayBuffer,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesReceiverBytes,
        argument_shape: "arraybuffer-optional-fixed-byte-length",
        encoding_policy: "none",
        range_window: "byte-index",
        receiver_semantics: "arraybuffer-transfer-fixed-detach",
        callback_policy: "none",
        error_codes: &[
            "TypeError:invalid-receiver",
            "TypeError:detached-buffer",
            "RangeError:max-byte-length",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn array_buffer_transfer_to_fixed_length_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn array_buffer_transfer_to_fixed_length_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = array_buffer_transfer_to_fixed_length_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn array_buffer_transfer_to_fixed_length_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn array_buffer_transfer_to_fixed_length_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn array_buffer_transfer_to_fixed_length_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_abs_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "abs",
        display_name: "abs",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_abs_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_abs_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_abs_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_abs_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_abs_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_abs_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_abs_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_floor_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "floor",
        display_name: "floor",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_floor_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_floor_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_floor_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_floor_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_floor_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_floor_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_floor_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_ceil_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "ceil",
        display_name: "ceil",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_ceil_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_ceil_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_ceil_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_ceil_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_ceil_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_ceil_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_ceil_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_trunc_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "trunc",
        display_name: "trunc",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_trunc_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_trunc_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_trunc_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_trunc_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_trunc_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_trunc_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_trunc_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_round_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "round",
        display_name: "round",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_round_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_round_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_round_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_round_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_round_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_round_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_round_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_sign_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "sign",
        display_name: "sign",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_sign_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_sign_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_sign_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_sign_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_sign_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_sign_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_sign_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_sqrt_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "sqrt",
        display_name: "sqrt",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_sqrt_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_sqrt_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_sqrt_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_sqrt_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_sqrt_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_sqrt_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_sqrt_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_max_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "max",
        display_name: "max",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_max_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "variadic-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_max_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_max_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = math_static_max_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn math_static_max_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_max_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_max_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_min_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "min",
        display_name: "min",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_min_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "variadic-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_min_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_min_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = math_static_min_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn math_static_min_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_min_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_min_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_pow_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "pow",
        display_name: "pow",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_pow_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-binary-number",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_pow_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_pow_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = math_static_pow_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn math_static_pow_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_pow_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_pow_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_imul_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "imul",
        display_name: "imul",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_imul_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-binary-int32-projection",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_imul_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_imul_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = math_static_imul_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn math_static_imul_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_imul_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_imul_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_clz32_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "clz32",
        display_name: "clz32",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_clz32_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-uint32-projection",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_clz32_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_clz32_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_clz32_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_clz32_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_clz32_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_clz32_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_fround_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "fround",
        display_name: "fround",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_fround_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-float32-projection",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_fround_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_fround_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_fround_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_fround_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_fround_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_fround_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_f16round_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "f16round",
        display_name: "f16round",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_f16round_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-float16-projection",
        encoding_policy: "ieee-float16",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_f16round_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_f16round_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_f16round_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_f16round_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_f16round_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_f16round_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_cbrt_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "cbrt",
        display_name: "cbrt",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_cbrt_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_cbrt_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_cbrt_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_cbrt_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_cbrt_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_cbrt_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_cbrt_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_exp_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "exp",
        display_name: "exp",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_exp_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_exp_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_exp_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_exp_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_exp_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_exp_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_exp_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_log10_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "log10",
        display_name: "log10",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_log10_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_log10_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_log10_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_log10_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_log10_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_log10_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_log10_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_sin_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "sin",
        display_name: "sin",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_sin_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_sin_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_sin_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_sin_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_sin_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_sin_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_sin_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_cos_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "cos",
        display_name: "cos",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_cos_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_cos_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_cos_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_cos_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_cos_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_cos_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_cos_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_atan2_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "atan2",
        display_name: "atan2",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_atan2_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-binary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_atan2_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_atan2_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = math_static_atan2_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn math_static_atan2_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_atan2_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_atan2_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_hypot_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "hypot",
        display_name: "hypot",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_hypot_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Number,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "variadic-scaled-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_hypot_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_hypot_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = math_static_hypot_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn math_static_hypot_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_hypot_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_hypot_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_cosh_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "cosh",
        display_name: "cosh",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_cosh_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_cosh_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_cosh_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_cosh_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_cosh_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_cosh_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_cosh_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_tanh_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "tanh",
        display_name: "tanh",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_tanh_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_tanh_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_tanh_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_tanh_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_tanh_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_tanh_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_tanh_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_asinh_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "asinh",
        display_name: "asinh",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_asinh_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "fixed-unary-libm-exact",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-number", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_asinh_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_asinh_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = math_static_asinh_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn math_static_asinh_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_asinh_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_asinh_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_static_random_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "random",
        display_name: "random",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn math_static_random_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Math,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::EntropyRead,
        argument_shape: "zero-arg-ignored-extra",
        encoding_policy: "none",
        range_window: "[0,1)",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn math_static_random_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn math_static_random_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = math_static_random_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn math_static_random_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn math_static_random_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn math_static_random_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn math_data_e_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "E",
        display_name: "E",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::String,
        writable: false,
        enumerable: false,
        configurable: false,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::Number,
        number_bits: "4005bf0a8b145769",
        string_value: "",
    }
}

pub(crate) const fn math_data_ln10_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "LN10",
        display_name: "LN10",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::String,
        writable: false,
        enumerable: false,
        configurable: false,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::Number,
        number_bits: "40026bb1bbb55516",
        string_value: "",
    }
}

pub(crate) const fn math_data_ln2_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "LN2",
        display_name: "LN2",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::String,
        writable: false,
        enumerable: false,
        configurable: false,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::Number,
        number_bits: "3fe62e42fefa39ef",
        string_value: "",
    }
}

pub(crate) const fn math_data_log10_e_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "LOG10E",
        display_name: "LOG10E",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::String,
        writable: false,
        enumerable: false,
        configurable: false,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::Number,
        number_bits: "3fdbcb7b1526e50e",
        string_value: "",
    }
}

pub(crate) const fn math_data_log2_e_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "LOG2E",
        display_name: "LOG2E",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::String,
        writable: false,
        enumerable: false,
        configurable: false,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::Number,
        number_bits: "3ff71547652b82fe",
        string_value: "",
    }
}

pub(crate) const fn math_data_pi_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "PI",
        display_name: "PI",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::String,
        writable: false,
        enumerable: false,
        configurable: false,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::Number,
        number_bits: "400921fb54442d18",
        string_value: "",
    }
}

pub(crate) const fn math_data_sqrt1_2_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "SQRT1_2",
        display_name: "SQRT1_2",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::String,
        writable: false,
        enumerable: false,
        configurable: false,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::Number,
        number_bits: "3fe6a09e667f3bcd",
        string_value: "",
    }
}

pub(crate) const fn math_data_sqrt2_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "SQRT2",
        display_name: "SQRT2",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::String,
        writable: false,
        enumerable: false,
        configurable: false,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::Number,
        number_bits: "3ff6a09e667f3bcd",
        string_value: "",
    }
}

pub(crate) const fn math_data_symbol_to_string_tag_generated_data_property_spec(
) -> crate::native_api_manifest::GeneratedDataPropertySpec {
    crate::native_api_manifest::GeneratedDataPropertySpec {
        property: "Symbol.toStringTag",
        display_name: "Symbol.toStringTag",
        property_key_kind: crate::native_api_manifest::NativeApiPropertyKeyKind::WellKnownSymbol,
        writable: false,
        enumerable: false,
        configurable: true,
        value_domain: crate::native_api_manifest::NativeApiDataValueDomain::String,
        number_bits: "",
        string_value: "Math",
    }
}

pub(crate) const fn number_static_is_finite_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isFinite",
        display_name: "isFinite",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_static_is_finite_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-static-predicate",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_static_is_finite_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_static_is_finite_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_static_is_finite_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_static_is_finite_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_static_is_finite_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_static_is_finite_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_static_is_integer_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isInteger",
        display_name: "isInteger",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_static_is_integer_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-static-predicate",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_static_is_integer_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_static_is_integer_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_static_is_integer_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_static_is_integer_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_static_is_integer_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_static_is_integer_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_static_is_na_n_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isNaN",
        display_name: "isNaN",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_static_is_na_n_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-static-predicate",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_static_is_na_n_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_static_is_na_n_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_static_is_na_n_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_static_is_na_n_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_static_is_na_n_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_static_is_na_n_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_static_is_safe_integer_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isSafeInteger",
        display_name: "isSafeInteger",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_static_is_safe_integer_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-static-predicate",
        encoding_policy: "none",
        range_window: "safe-integer",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_static_is_safe_integer_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_static_is_safe_integer_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_static_is_safe_integer_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_static_is_safe_integer_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_static_is_safe_integer_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_static_is_safe_integer_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_static_parse_float_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "parseFloat",
        display_name: "parseFloat",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_static_parse_float_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::String],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-static-parse-float",
        encoding_policy: "numeric-string",
        range_window: "none",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-string"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_static_parse_float_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_static_parse_float_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_static_parse_float_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_static_parse_float_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_static_parse_float_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_static_parse_float_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_static_parse_int_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "parseInt",
        display_name: "parseInt",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_static_parse_int_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::String,
            crate::native_api_manifest::NativeApiDomain::Number,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-static-parse-int",
        encoding_policy: "numeric-string-radix",
        range_window: "radix-2-to-36",
        receiver_semantics: "static-namespace",
        callback_policy: "none",
        error_codes: &["TypeError:symbol-to-string", "TypeError:bigint-to-number"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_static_parse_int_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_static_parse_int_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = number_static_parse_int_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn number_static_parse_int_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_static_parse_int_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_static_parse_int_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_to_string_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toString",
        display_name: "toString",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_to_string_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-prototype-radix",
        encoding_policy: "numeric-radix-string",
        range_window: "radix-2-to-36",
        receiver_semantics: "number-primitive-or-boxed",
        callback_policy: "none",
        error_codes: &[
            "TypeError:number-receiver",
            "TypeError:bigint-to-number",
            "RangeError:radix",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_to_string_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_to_string_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_to_string_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_to_string_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_to_string_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_to_string_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_to_fixed_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toFixed",
        display_name: "toFixed",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_to_fixed_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-prototype-fraction-digits",
        encoding_policy: "decimal-fixed",
        range_window: "digits-0-to-100",
        receiver_semantics: "number-primitive-or-boxed",
        callback_policy: "none",
        error_codes: &[
            "TypeError:number-receiver",
            "TypeError:bigint-to-number",
            "RangeError:fractionDigits",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_to_fixed_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_to_fixed_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_to_fixed_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_to_fixed_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_to_fixed_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_to_fixed_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_to_exponential_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toExponential",
        display_name: "toExponential",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_to_exponential_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-prototype-fraction-digits",
        encoding_policy: "decimal-exponential",
        range_window: "digits-0-to-100",
        receiver_semantics: "number-primitive-or-boxed",
        callback_policy: "none",
        error_codes: &[
            "TypeError:number-receiver",
            "TypeError:bigint-to-number",
            "RangeError:fractionDigits",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_to_exponential_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_to_exponential_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_to_exponential_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_to_exponential_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_to_exponential_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_to_exponential_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_to_precision_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toPrecision",
        display_name: "toPrecision",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_to_precision_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Number],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::ToIntegerOrInfinity,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-prototype-precision",
        encoding_policy: "decimal-precision",
        range_window: "precision-1-to-100",
        receiver_semantics: "number-primitive-or-boxed",
        callback_policy: "none",
        error_codes: &[
            "TypeError:number-receiver",
            "TypeError:bigint-to-number",
            "RangeError:precision",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_to_precision_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_to_precision_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = number_to_precision_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn number_to_precision_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_to_precision_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_to_precision_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn number_value_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "valueOf",
        display_name: "valueOf",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn number_value_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Number,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "number-prototype-value",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "number-primitive-or-boxed",
        callback_policy: "none",
        error_codes: &["TypeError:number-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn number_value_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn number_value_of_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = number_value_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn number_value_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn number_value_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn number_value_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_keys_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "keys",
        display_name: "keys",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_keys_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Array],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-own-enumerable-string-keys",
        encoding_policy: "property-key-order",
        range_window: "none",
        receiver_semantics: "to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_keys_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_keys_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_keys_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_keys_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_keys_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_keys_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_values_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "values",
        display_name: "values",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_values_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Array],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-own-enumerable-values",
        encoding_policy: "property-key-order",
        range_window: "none",
        receiver_semantics: "to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_values_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_values_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_values_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_values_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_values_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_values_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_entries_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "entries",
        display_name: "entries",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_entries_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Array],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-own-enumerable-entries",
        encoding_policy: "property-key-order",
        range_window: "none",
        receiver_semantics: "to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_entries_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_entries_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_entries_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_entries_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_entries_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_entries_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_has_own_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "hasOwn",
        display_name: "hasOwn",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_has_own_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Object,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-has-own-property-key",
        encoding_policy: "property-key",
        range_window: "none",
        receiver_semantics: "to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object", "TypeError:symbol-to-string"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_has_own_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_has_own_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = object_static_has_own_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn object_static_has_own_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_has_own_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_has_own_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_descriptor_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getOwnPropertyDescriptor",
        display_name: "getOwnPropertyDescriptor",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_get_own_property_descriptor_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Object,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::Object,
            crate::native_api_manifest::NativeApiDomain::Undefined,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-own-property-descriptor",
        encoding_policy: "property-key",
        range_window: "none",
        receiver_semantics: "to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object", "TypeError:symbol-to-string"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_get_own_property_descriptor_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_get_own_property_descriptor_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = object_static_get_own_property_descriptor_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn object_static_get_own_property_descriptor_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_descriptor_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_descriptor_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_descriptors_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getOwnPropertyDescriptors",
        display_name: "getOwnPropertyDescriptors",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_get_own_property_descriptors_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-own-property-descriptors",
        encoding_policy: "property-key-order",
        range_window: "none",
        receiver_semantics: "to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_get_own_property_descriptors_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_get_own_property_descriptors_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_get_own_property_descriptors_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_get_own_property_descriptors_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_descriptors_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_descriptors_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_names_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getOwnPropertyNames",
        display_name: "getOwnPropertyNames",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_get_own_property_names_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Array],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-own-string-keys",
        encoding_policy: "property-key-order",
        range_window: "none",
        receiver_semantics: "to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_get_own_property_names_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_get_own_property_names_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_get_own_property_names_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_get_own_property_names_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_names_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_names_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_symbols_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getOwnPropertySymbols",
        display_name: "getOwnPropertySymbols",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_get_own_property_symbols_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Array],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-own-symbol-keys",
        encoding_policy: "symbol-key-order",
        range_window: "none",
        receiver_semantics: "to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_get_own_property_symbols_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_get_own_property_symbols_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_get_own_property_symbols_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_get_own_property_symbols_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_symbols_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_get_own_property_symbols_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_assign_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "assign",
        display_name: "assign",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_assign_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Object,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesObjectShape,
        argument_shape: "object-assign-target-sources",
        encoding_policy: "property-key-order",
        range_window: "none",
        receiver_semantics: "target-to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_assign_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_assign_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = object_static_assign_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn object_static_assign_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_assign_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_assign_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_define_property_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "defineProperty",
        display_name: "defineProperty",
        length: 3,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_define_property_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Object,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Object,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesObjectShape,
        argument_shape: "object-define-property-descriptor",
        encoding_policy: "property-key",
        range_window: "none",
        receiver_semantics: "target-to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &[
            "TypeError:nullish-to-object",
            "TypeError:invalid-property-descriptor",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_define_property_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_define_property_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = object_static_define_property_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn object_static_define_property_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_define_property_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_define_property_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_define_properties_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "defineProperties",
        display_name: "defineProperties",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_define_properties_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Object,
            crate::native_api_manifest::NativeApiDomain::Object,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesObjectShape,
        argument_shape: "object-define-properties-descriptor-map",
        encoding_policy: "property-key-order",
        range_window: "none",
        receiver_semantics: "target-to-object-nullish-reject",
        callback_policy: "none",
        error_codes: &[
            "TypeError:nullish-to-object",
            "TypeError:invalid-property-descriptor",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_define_properties_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_define_properties_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = object_static_define_properties_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn object_static_define_properties_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_define_properties_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_define_properties_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_create_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "create",
        display_name: "create",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_create_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Object,
            crate::native_api_manifest::NativeApiDomain::Object,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-create-prototype-properties",
        encoding_policy: "prototype-descriptor-map",
        range_window: "none",
        receiver_semantics: "prototype-object-or-null",
        callback_policy: "none",
        error_codes: &[
            "TypeError:prototype-not-object-or-null",
            "TypeError:invalid-property-descriptor",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_create_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_create_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = object_static_create_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn object_static_create_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_create_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_create_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_freeze_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "freeze",
        display_name: "freeze",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_freeze_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesObjectShape,
        argument_shape: "object-freeze",
        encoding_policy: "extensibility-descriptor-flags",
        range_window: "none",
        receiver_semantics: "object-or-primitive-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_freeze_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_freeze_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_freeze_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_freeze_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_freeze_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_freeze_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_seal_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "seal",
        display_name: "seal",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_seal_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesObjectShape,
        argument_shape: "object-seal",
        encoding_policy: "extensibility-descriptor-flags",
        range_window: "none",
        receiver_semantics: "object-or-primitive-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_seal_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_seal_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_seal_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_seal_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_seal_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_seal_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_prevent_extensions_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "preventExtensions",
        display_name: "preventExtensions",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_prevent_extensions_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesObjectShape,
        argument_shape: "object-prevent-extensions",
        encoding_policy: "extensibility-flag",
        range_window: "none",
        receiver_semantics: "object-or-primitive-nullish-reject",
        callback_policy: "none",
        error_codes: &["TypeError:nullish-to-object"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_prevent_extensions_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_prevent_extensions_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_prevent_extensions_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_prevent_extensions_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_prevent_extensions_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_prevent_extensions_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_is_frozen_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isFrozen",
        display_name: "isFrozen",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_is_frozen_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-is-frozen",
        encoding_policy: "extensibility-descriptor-flags",
        range_window: "none",
        receiver_semantics: "object-or-primitive",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_is_frozen_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_is_frozen_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_is_frozen_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_is_frozen_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_is_frozen_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_is_frozen_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_is_sealed_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isSealed",
        display_name: "isSealed",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_is_sealed_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-is-sealed",
        encoding_policy: "extensibility-descriptor-flags",
        range_window: "none",
        receiver_semantics: "object-or-primitive",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_is_sealed_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_is_sealed_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_is_sealed_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_is_sealed_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_is_sealed_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_is_sealed_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn object_static_is_extensible_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "isExtensible",
        display_name: "isExtensible",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn object_static_is_extensible_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Object,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Object],
        returns: &[crate::native_api_manifest::NativeApiDomain::Boolean],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "object-is-extensible",
        encoding_policy: "extensibility-flag",
        range_window: "none",
        receiver_semantics: "object-or-primitive",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn object_static_is_extensible_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn object_static_is_extensible_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = object_static_is_extensible_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn object_static_is_extensible_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn object_static_is_extensible_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn object_static_is_extensible_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_static_resolve_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "resolve",
        display_name: "resolve",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_static_resolve_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-resolve-value-or-thenable",
        encoding_policy: "promise-assimilation",
        range_window: "none",
        receiver_semantics: "promise-constructor-static",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_static_resolve_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_static_resolve_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = promise_static_resolve_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn promise_static_resolve_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_static_resolve_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_static_resolve_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_static_reject_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "reject",
        display_name: "reject",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_static_reject_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-reject-reason",
        encoding_policy: "promise-reaction-job",
        range_window: "none",
        receiver_semantics: "promise-constructor-static",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_static_reject_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_static_reject_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = promise_static_reject_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn promise_static_reject_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_static_reject_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_static_reject_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_static_all_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "all",
        display_name: "all",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_static_all_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-combinator-iterable-all",
        encoding_policy: "iterator-promise-reactions",
        range_window: "none",
        receiver_semantics: "promise-constructor-static",
        callback_policy: "none",
        error_codes: &["TypeError:not-iterable"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_static_all_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_static_all_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = promise_static_all_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn promise_static_all_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_static_all_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_static_all_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_static_all_settled_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "allSettled",
        display_name: "allSettled",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_static_all_settled_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-combinator-iterable-all-settled",
        encoding_policy: "iterator-promise-reactions",
        range_window: "none",
        receiver_semantics: "promise-constructor-static",
        callback_policy: "none",
        error_codes: &["TypeError:not-iterable"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_static_all_settled_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_static_all_settled_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = promise_static_all_settled_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn promise_static_all_settled_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_static_all_settled_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_static_all_settled_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_static_any_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "any",
        display_name: "any",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_static_any_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-combinator-iterable-any",
        encoding_policy: "iterator-promise-reactions-aggregate-error",
        range_window: "none",
        receiver_semantics: "promise-constructor-static",
        callback_policy: "none",
        error_codes: &["TypeError:not-iterable", "AggregateError:all-rejected"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_static_any_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_static_any_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = promise_static_any_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn promise_static_any_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_static_any_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_static_any_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_static_race_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "race",
        display_name: "race",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_static_race_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-combinator-iterable-race",
        encoding_policy: "iterator-promise-reactions",
        range_window: "none",
        receiver_semantics: "promise-constructor-static",
        callback_policy: "none",
        error_codes: &["TypeError:not-iterable"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_static_race_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_static_race_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = promise_static_race_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn promise_static_race_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_static_race_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_static_race_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_static_with_resolvers_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "withResolvers",
        display_name: "withResolvers",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_static_with_resolvers_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Object],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "promise-with-resolvers-capability",
        encoding_policy: "promise-capability-record",
        range_window: "none",
        receiver_semantics: "promise-constructor-static",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_static_with_resolvers_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_static_with_resolvers_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = promise_static_with_resolvers_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn promise_static_with_resolvers_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_static_with_resolvers_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_static_with_resolvers_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_then_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "then",
        display_name: "then",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_then_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-prototype-reaction-handlers",
        encoding_policy: "promise-reaction-job",
        range_window: "none",
        receiver_semantics: "promise-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-promise-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_then_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_then_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 2] {
    let spec = promise_then_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn promise_then_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_then_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_then_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_catch_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "catch",
        display_name: "catch",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_catch_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-prototype-catch-handler",
        encoding_policy: "promise-reaction-job",
        range_window: "none",
        receiver_semantics: "promise-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-promise-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_catch_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_catch_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = promise_catch_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn promise_catch_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_catch_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_catch_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn promise_finally_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "finally",
        display_name: "finally",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn promise_finally_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Promise,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Promise],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::QueuesMicrotask,
        argument_shape: "promise-prototype-finally-handler",
        encoding_policy: "promise-reaction-job",
        range_window: "none",
        receiver_semantics: "promise-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-promise-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn promise_finally_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn promise_finally_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = promise_finally_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn promise_finally_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn promise_finally_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn promise_finally_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_constructor_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "Date",
        display_name: "Date",
        length: 7,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: true,
        function_prototype: true,
    }
}

pub(crate) const fn date_constructor_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 7,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Date],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-constructor-variadic-timevalue",
        encoding_policy: "date-timeclip",
        range_window: "timeclip",
        receiver_semantics: "date-constructor",
        callback_policy: "none",
        error_codes: &["RangeError:invalid-time-value"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_constructor_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_constructor_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 7] {
    let spec = date_constructor_generated_validation_spec();
    debug_assert_eq!(spec.arity, 7);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
        args.get(3).cloned().unwrap_or(crate::Value::Undefined),
        args.get(4).cloned().unwrap_or(crate::Value::Undefined),
        args.get(5).cloned().unwrap_or(crate::Value::Undefined),
        args.get(6).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn date_constructor_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_constructor_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_constructor_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_static_now_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "now",
        display_name: "now",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_static_now_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::ReadsWallClock,
        argument_shape: "date-now-wall-clock",
        encoding_policy: "none",
        range_window: "epoch-milliseconds",
        receiver_semantics: "date-static",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_static_now_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_static_now_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_static_now_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_static_now_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_static_now_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_static_now_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_static_parse_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "parse",
        display_name: "parse",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_static_parse_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-parse-string-coercion",
        encoding_policy: "selected-iso-parser-policy",
        range_window: "timeclip",
        receiver_semantics: "date-static",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_static_parse_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_static_parse_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = date_static_parse_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn date_static_parse_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_static_parse_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_static_parse_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_static_utc_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "UTC",
        display_name: "UTC",
        length: 7,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_static_utc_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 7,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-variadic-fields",
        encoding_policy: "date-timeclip",
        range_window: "timeclip",
        receiver_semantics: "date-static",
        callback_policy: "none",
        error_codes: &[],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_static_utc_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_static_utc_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 7] {
    let spec = date_static_utc_generated_validation_spec();
    debug_assert_eq!(spec.arity, 7);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
        args.get(3).cloned().unwrap_or(crate::Value::Undefined),
        args.get(4).cloned().unwrap_or(crate::Value::Undefined),
        args.get(5).cloned().unwrap_or(crate::Value::Undefined),
        args.get(6).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn date_static_utc_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_static_utc_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_static_utc_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_time_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getTime",
        display_name: "getTime",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_time_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-timevalue-read",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_time_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_time_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 0] {
    let spec = date_get_time_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_time_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_time_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_time_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_value_of_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "valueOf",
        display_name: "valueOf",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_value_of_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-timevalue-read",
        encoding_policy: "none",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_value_of_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_value_of_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 0] {
    let spec = date_value_of_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_value_of_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_value_of_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_value_of_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_to_isostring_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toISOString",
        display_name: "toISOString",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_to_isostring_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::RangeError,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-iso-string",
        encoding_policy: "utc-iso-string",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &[
            "TypeError:not-date-receiver",
            "RangeError:invalid-time-value",
        ],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_to_isostring_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_to_isostring_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_to_isostring_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_to_isostring_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_to_isostring_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_to_isostring_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_to_json_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toJSON",
        display_name: "toJSON",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_to_json_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[
            crate::native_api_manifest::NativeApiDomain::String,
            crate::native_api_manifest::NativeApiDomain::Null,
        ],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-json-key-ignored-selected",
        encoding_policy: "iso-or-null",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_to_json_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_to_json_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = date_to_json_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn date_to_json_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_to_json_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_to_json_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_to_utcstring_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "toUTCString",
        display_name: "toUTCString",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_to_utcstring_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::String],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-string",
        encoding_policy: "utc-rfc-string",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_to_utcstring_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_to_utcstring_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_to_utcstring_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_to_utcstring_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_to_utcstring_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_to_utcstring_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_utcfull_year_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUTCFullYear",
        display_name: "getUTCFullYear",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_utcfull_year_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-field-read",
        encoding_policy: "utc-calendar-field",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_utcfull_year_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_utcfull_year_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_get_utcfull_year_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_utcfull_year_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_utcfull_year_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_utcfull_year_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_utcmonth_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUTCMonth",
        display_name: "getUTCMonth",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_utcmonth_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-field-read",
        encoding_policy: "utc-calendar-field",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_utcmonth_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_utcmonth_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_get_utcmonth_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_utcmonth_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_utcmonth_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_utcmonth_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_utcdate_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUTCDate",
        display_name: "getUTCDate",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_utcdate_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-field-read",
        encoding_policy: "utc-calendar-field",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_utcdate_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_utcdate_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_get_utcdate_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_utcdate_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_utcdate_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_utcdate_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_utcday_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUTCDay",
        display_name: "getUTCDay",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_utcday_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-field-read",
        encoding_policy: "utc-calendar-field",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_utcday_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_utcday_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_get_utcday_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_utcday_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_utcday_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_utcday_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_utchours_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUTCHours",
        display_name: "getUTCHours",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_utchours_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-field-read",
        encoding_policy: "utc-calendar-field",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_utchours_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_utchours_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_get_utchours_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_utchours_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_utchours_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_utchours_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_utcminutes_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUTCMinutes",
        display_name: "getUTCMinutes",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_utcminutes_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-field-read",
        encoding_policy: "utc-calendar-field",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_utcminutes_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_utcminutes_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_get_utcminutes_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_utcminutes_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_utcminutes_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_utcminutes_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_utcseconds_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUTCSeconds",
        display_name: "getUTCSeconds",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_utcseconds_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-field-read",
        encoding_policy: "utc-calendar-field",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_utcseconds_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_utcseconds_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_get_utcseconds_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_utcseconds_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_utcseconds_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_utcseconds_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_get_utcmilliseconds_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "getUTCMilliseconds",
        display_name: "getUTCMilliseconds",
        length: 0,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_get_utcmilliseconds_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 0,
        args: &[],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: false,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::None,
        effect: crate::native_api_manifest::NativeApiEffect::Pure,
        argument_shape: "date-utc-field-read",
        encoding_policy: "utc-calendar-field",
        range_window: "none",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_get_utcmilliseconds_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_get_utcmilliseconds_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 0] {
    let spec = date_get_utcmilliseconds_generated_validation_spec();
    debug_assert_eq!(spec.arity, 0);
    []
}

pub(crate) const fn date_get_utcmilliseconds_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_get_utcmilliseconds_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_get_utcmilliseconds_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_set_time_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setTime",
        display_name: "setTime",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_set_time_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesDateTimeValue,
        argument_shape: "date-set-timevalue",
        encoding_policy: "date-timeclip",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_set_time_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_set_time_generated_validation_args(args: &[crate::Value]) -> [crate::Value; 1] {
    let spec = date_set_time_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn date_set_time_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_set_time_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_set_time_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_set_utcfull_year_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUTCFullYear",
        display_name: "setUTCFullYear",
        length: 3,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_set_utcfull_year_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesDateTimeValue,
        argument_shape: "date-utc-field-set",
        encoding_policy: "utc-calendar-recompose",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_set_utcfull_year_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_set_utcfull_year_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = date_set_utcfull_year_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn date_set_utcfull_year_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_set_utcfull_year_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_set_utcfull_year_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_set_utcmonth_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUTCMonth",
        display_name: "setUTCMonth",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_set_utcmonth_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesDateTimeValue,
        argument_shape: "date-utc-field-set",
        encoding_policy: "utc-calendar-recompose",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_set_utcmonth_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_set_utcmonth_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = date_set_utcmonth_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn date_set_utcmonth_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_set_utcmonth_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_set_utcmonth_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_set_utcdate_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUTCDate",
        display_name: "setUTCDate",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_set_utcdate_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesDateTimeValue,
        argument_shape: "date-utc-field-set",
        encoding_policy: "utc-calendar-recompose",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_set_utcdate_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_set_utcdate_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = date_set_utcdate_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn date_set_utcdate_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_set_utcdate_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_set_utcdate_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_set_utchours_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUTCHours",
        display_name: "setUTCHours",
        length: 4,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_set_utchours_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 4,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesDateTimeValue,
        argument_shape: "date-utc-field-set",
        encoding_policy: "utc-calendar-recompose",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_set_utchours_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_set_utchours_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 4] {
    let spec = date_set_utchours_generated_validation_spec();
    debug_assert_eq!(spec.arity, 4);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
        args.get(3).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn date_set_utchours_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_set_utchours_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_set_utchours_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_set_utcminutes_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUTCMinutes",
        display_name: "setUTCMinutes",
        length: 3,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_set_utcminutes_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 3,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesDateTimeValue,
        argument_shape: "date-utc-field-set",
        encoding_policy: "utc-calendar-recompose",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_set_utcminutes_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_set_utcminutes_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 3] {
    let spec = date_set_utcminutes_generated_validation_spec();
    debug_assert_eq!(spec.arity, 3);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
        args.get(2).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn date_set_utcminutes_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_set_utcminutes_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_set_utcminutes_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_set_utcseconds_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUTCSeconds",
        display_name: "setUTCSeconds",
        length: 2,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_set_utcseconds_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 2,
        args: &[
            crate::native_api_manifest::NativeApiDomain::Unknown,
            crate::native_api_manifest::NativeApiDomain::Unknown,
        ],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesDateTimeValue,
        argument_shape: "date-utc-field-set",
        encoding_policy: "utc-calendar-recompose",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_set_utcseconds_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_set_utcseconds_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 2] {
    let spec = date_set_utcseconds_generated_validation_spec();
    debug_assert_eq!(spec.arity, 2);
    [
        args.get(0).cloned().unwrap_or(crate::Value::Undefined),
        args.get(1).cloned().unwrap_or(crate::Value::Undefined),
    ]
}

pub(crate) const fn date_set_utcseconds_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_set_utcseconds_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_set_utcseconds_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

pub(crate) const fn date_set_utcmilliseconds_generated_registration_spec(
) -> crate::native_api_manifest::GeneratedRegistrationSpec {
    crate::native_api_manifest::GeneratedRegistrationSpec {
        property: "setUTCMilliseconds",
        display_name: "setUTCMilliseconds",
        length: 1,
        writable: true,
        enumerable: false,
        configurable: true,
        constructor: false,
        function_prototype: false,
    }
}

pub(crate) const fn date_set_utcmilliseconds_generated_validation_spec(
) -> crate::native_api_manifest::GeneratedValidationSpec {
    crate::native_api_manifest::GeneratedValidationSpec {
        receiver: crate::native_api_manifest::NativeApiReceiver::Date,
        arity: 1,
        args: &[crate::native_api_manifest::NativeApiDomain::Unknown],
        returns: &[crate::native_api_manifest::NativeApiDomain::Number],
        missing_arg_defaults_to_undefined: true,
        index_coercion: crate::native_api_manifest::NativeApiIndexCoercion::None,
        negative_or_infinite_result:
            crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        out_of_range_result: crate::native_api_manifest::NativeApiExceptionalResult::NumberNaN,
        effect: crate::native_api_manifest::NativeApiEffect::MutatesDateTimeValue,
        argument_shape: "date-utc-field-set",
        encoding_policy: "utc-calendar-recompose",
        range_window: "timeclip",
        receiver_semantics: "date-instance",
        callback_policy: "none",
        error_codes: &["TypeError:not-date-receiver"],
        byte_width: 0,
        signed: false,
        endian: crate::native_api_manifest::NativeApiEndian::None,
    }
}

pub(crate) const fn date_set_utcmilliseconds_generated_ihi_spec(
) -> Option<crate::native_api_manifest::GeneratedIhiSpec> {
    None
}

pub(crate) fn date_set_utcmilliseconds_generated_validation_args(
    args: &[crate::Value],
) -> [crate::Value; 1] {
    let spec = date_set_utcmilliseconds_generated_validation_spec();
    debug_assert_eq!(spec.arity, 1);
    [args.get(0).cloned().unwrap_or(crate::Value::Undefined)]
}

pub(crate) const fn date_set_utcmilliseconds_generated_jit_ic_spec(
) -> Option<crate::native_api_manifest::GeneratedJitIcSpec> {
    None
}

pub(crate) const fn date_set_utcmilliseconds_generated_lejit_expectation_spec(
) -> Option<crate::native_api_manifest::GeneratedLejitExpectationSpec> {
    None
}

pub(crate) const fn date_set_utcmilliseconds_generated_cruftscript_stdlib_signature_spec(
) -> Option<GeneratedCruftScriptStdlibSignatureSpec> {
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GeneratedCruftScriptStdlibSignatureSpec {
    pub api: &'static str,
    pub receiver: &'static str,
    pub property: &'static str,
    pub arity: u8,
    pub args: &'static [&'static str],
    pub returns: &'static [&'static str],
    pub nullish_receiver_rejects: bool,
    pub boundary_safe: bool,
}
