#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DirectEvalDynamicVarSkipReason {
    ExistingCallerFunctionVar,
    ExistingCallerParameter,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DirectEvalDynamicVarDisposition {
    PlainVarShadow {
        name: String,
    },
    BlockFunctionShadow {
        name: String,
    },
    FunctionShadow {
        name: String,
    },
    Skip {
        name: String,
        reason: DirectEvalDynamicVarSkipReason,
    },
}

pub(super) fn classify_direct_eval_dynamic_var_name(
    name: &str,
    is_plain_eval_var: bool,
    existing_caller_function_var: bool,
    existing_caller_parameter: bool,
) -> DirectEvalDynamicVarDisposition {
    if existing_caller_function_var {
        return DirectEvalDynamicVarDisposition::Skip {
            name: name.to_string(),
            reason: DirectEvalDynamicVarSkipReason::ExistingCallerFunctionVar,
        };
    }
    if existing_caller_parameter {
        return DirectEvalDynamicVarDisposition::Skip {
            name: name.to_string(),
            reason: DirectEvalDynamicVarSkipReason::ExistingCallerParameter,
        };
    }
    if is_plain_eval_var {
        DirectEvalDynamicVarDisposition::PlainVarShadow {
            name: name.to_string(),
        }
    } else {
        DirectEvalDynamicVarDisposition::BlockFunctionShadow {
            name: name.to_string(),
        }
    }
}

pub(super) fn classify_direct_eval_dynamic_function_name(
    name: &str,
    existing_caller_function_var: bool,
) -> DirectEvalDynamicVarDisposition {
    if existing_caller_function_var {
        return DirectEvalDynamicVarDisposition::Skip {
            name: name.to_string(),
            reason: DirectEvalDynamicVarSkipReason::ExistingCallerFunctionVar,
        };
    }
    DirectEvalDynamicVarDisposition::FunctionShadow {
        name: name.to_string(),
    }
}
