#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DirectEvalCellShareReason {
    ImmutableSelfName,
    GlobalFreeVar,
    FunctionScopeSharedBinding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DirectEvalCellShareSeedSource {
    CallerLocal,
    GlobalObject,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DirectEvalCellSharePlan {
    pub(super) slot: usize,
    pub(super) name: String,
    pub(super) reason: DirectEvalCellShareReason,
    pub(super) is_const: bool,
    pub(super) seed_source: DirectEvalCellShareSeedSource,
    pub(super) global_backed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DirectEvalLocalBindingPlan {
    Share(DirectEvalCellSharePlan),
    SkipGlobalOwned,
    Overlay,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn classify_direct_eval_local_binding_plan(
    slot: usize,
    name: String,
    is_const: bool,
    is_immutable_self_name: bool,
    caller_eval_var_env_is_global: bool,
    desc_depth: u32,
    desc_is_var: bool,
    global_has_own: bool,
    eval_declares_name: bool,
    caller_in_parameter_prologue: bool,
    slot_is_parameter: bool,
    eval_block_function_var_name: bool,
    eval_plain_var_name: bool,
    eval_function_name: bool,
) -> DirectEvalLocalBindingPlan {
    if is_immutable_self_name {
        return DirectEvalLocalBindingPlan::Share(DirectEvalCellSharePlan {
            slot,
            name,
            reason: DirectEvalCellShareReason::ImmutableSelfName,
            is_const,
            seed_source: DirectEvalCellShareSeedSource::CallerLocal,
            global_backed: false,
        });
    }

    if caller_eval_var_env_is_global && desc_depth == 0 && desc_is_var && global_has_own {
        if !eval_declares_name {
            return DirectEvalLocalBindingPlan::Share(DirectEvalCellSharePlan {
                slot,
                name,
                reason: DirectEvalCellShareReason::GlobalFreeVar,
                is_const,
                seed_source: DirectEvalCellShareSeedSource::GlobalObject,
                global_backed: true,
            });
        }
        return DirectEvalLocalBindingPlan::SkipGlobalOwned;
    }

    if caller_eval_var_env_is_global && desc_depth == 0 && global_has_own {
        return DirectEvalLocalBindingPlan::SkipGlobalOwned;
    }

    let annex_b_parameter_hoist = slot_is_parameter
        && eval_block_function_var_name
        && !eval_plain_var_name
        && !eval_function_name;
    if !caller_eval_var_env_is_global
        && (!eval_declares_name
            || caller_in_parameter_prologue
            || (desc_depth == 0 && desc_is_var)
            || annex_b_parameter_hoist)
    {
        return DirectEvalLocalBindingPlan::Share(DirectEvalCellSharePlan {
            slot,
            name,
            reason: DirectEvalCellShareReason::FunctionScopeSharedBinding,
            is_const,
            seed_source: DirectEvalCellShareSeedSource::CallerLocal,
            global_backed: false,
        });
    }

    DirectEvalLocalBindingPlan::Overlay
}
