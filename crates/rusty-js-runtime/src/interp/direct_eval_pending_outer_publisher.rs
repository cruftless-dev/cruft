use super::eval_helpers::{DirectEvalOverlay, DirectEvalOverlayTarget};
use super::{Frame, Runtime};
use crate::Value;
use std::collections::HashSet;

pub(super) struct DirectEvalOuterLocalProjection {
    pub(super) outer_locals: Vec<(String, Value)>,
    pub(super) outer_const_locals: HashSet<String>,
}

pub(super) fn project_overlay_outer_locals(
    rt: &Runtime,
    caller: &Frame<'_>,
    overlay: &[DirectEvalOverlay],
) -> DirectEvalOuterLocalProjection {
    let mut outer_locals = Vec::<(String, Value)>::new();
    let mut outer_const_locals = HashSet::new();
    for entry in overlay
        .iter()
        .filter(|entry| {
            matches!(
                entry.target,
                DirectEvalOverlayTarget::Local(_) | DirectEvalOverlayTarget::Upvalue(_)
            )
        })

        .filter(|entry| {
            !caller.eval_var_env_is_global
                || !rt.global_has_own_property(&entry.name)
                || matches!(entry.target, DirectEvalOverlayTarget::Local(_))
        })
    {
        if let DirectEvalOverlayTarget::Local(slot) = entry.target {
            if caller
                .locals_names
                .get(slot)
                .is_some_and(|desc| matches!(desc.kind, rusty_js_ast::VariableKind::Const))
            {
                outer_const_locals.insert(entry.name.clone());
            }
        }
        if let Some(existing) = outer_locals
            .iter_mut()
            .find(|(name, _)| name == &entry.name)
        {
            existing.1 = entry.value.clone();
        } else {
            outer_locals.push((entry.name.clone(), entry.value.clone()));
        }
    }
    DirectEvalOuterLocalProjection {
        outer_locals,
        outer_const_locals,
    }
}
