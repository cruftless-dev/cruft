#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DirectEvalPersistVarSuppression {
    ExistingCallerFunctionVar,
    ExistingCallerParameter,
    ExistingGlobalProperty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DirectEvalPersistVarDisposition {
    Suppress {
        name: String,
        reason: DirectEvalPersistVarSuppression,
    },
    TemporaryOverlay {
        name: String,
        persist_after_eval: bool,
        append_introduced_global: bool,
    },
}

pub(super) fn classify_direct_eval_persist_var_name(
    name: &str,
    strict_eval: bool,
    caller_in_parameter_prologue: bool,
    eval_declares_plain_var: bool,
    eval_declares_block_function_var: bool,
    eval_declares_function: bool,
    existing_caller_function_var: bool,
    existing_caller_parameter: bool,
    global_has_own_property: bool,
) -> DirectEvalPersistVarDisposition {
    if !caller_in_parameter_prologue && eval_declares_plain_var && existing_caller_function_var {
        return DirectEvalPersistVarDisposition::Suppress {
            name: name.to_string(),
            reason: DirectEvalPersistVarSuppression::ExistingCallerFunctionVar,
        };
    }
    if eval_declares_block_function_var
        && !eval_declares_plain_var
        && !eval_declares_function
        && existing_caller_parameter
    {
        return DirectEvalPersistVarDisposition::Suppress {
            name: name.to_string(),
            reason: DirectEvalPersistVarSuppression::ExistingCallerParameter,
        };
    }
    if global_has_own_property {
        return DirectEvalPersistVarDisposition::Suppress {
            name: name.to_string(),
            reason: DirectEvalPersistVarSuppression::ExistingGlobalProperty,
        };
    }

    DirectEvalPersistVarDisposition::TemporaryOverlay {
        name: name.to_string(),
        persist_after_eval: !strict_eval && eval_declares_plain_var,
        append_introduced_global: !strict_eval && eval_declares_plain_var,
    }
}

pub(super) fn classify_direct_eval_persist_function_name(
    name: &str,
    strict_eval: bool,
    global_has_own_property: bool,
) -> DirectEvalPersistVarDisposition {
    if global_has_own_property {
        return DirectEvalPersistVarDisposition::Suppress {
            name: name.to_string(),
            reason: DirectEvalPersistVarSuppression::ExistingGlobalProperty,
        };
    }

    DirectEvalPersistVarDisposition::TemporaryOverlay {
        name: name.to_string(),
        persist_after_eval: !strict_eval,
        append_introduced_global: !strict_eval,
    }
}
