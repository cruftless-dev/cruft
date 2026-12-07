
use super::admission_rewrite::{
    direct_call_entry_return_candidate, fresh_object_terminal_undefined_entry_return_candidate,
    has_object_method_mixed_objret_entry_return, host_native_object_entry_return_candidate,
    indexed_object_entry_return_candidate, interop_require_default_object_entry_return_candidate,
    materialized_object_or_undefined_entry_return_candidate, object_entry_return_candidate,
    object_like_entry_return_candidate, object_method_mixed_objret_entry_return_candidate,
    object_or_undefined_entry_return_candidate,
    straight_line_publication_object_entry_return_candidate,
    terminal_undefined_entry_return_candidate,
};
use super::admission_types::ParsedOp;
use super::domain::MixedDomainSlots;
use super::object_rmw_contracts::{
    straight_line_local_publication_rmw_candidate, StraightLineLocalPublicationRmwCandidate,
};
use super::policy::{loop_suffix_probe_enabled, straight_line_publication_probe_enabled};

pub const JIT_OBJECT_OR_UNDEFINED_RETURN_UNDEFINED_BITS: u64 = u64::MAX;

pub(super) fn trailing_return_undef_is_unreachable(parsed: &[(usize, ParsedOp)]) -> bool {
    let Some(&(tail_pc, ParsedOp::ReturnUndef)) = parsed.last() else {
        return false;
    };
    if !matches!(
        parsed.get(parsed.len().saturating_sub(2)),
        Some((_, ParsedOp::Return))
    ) {
        return false;
    }
    !parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::Jump(target)
                | ParsedOp::JumpIfTrue(target)
                | ParsedOp::JumpIfFalse(target)
                | ParsedOp::JumpIfTrueKeep(target)
                | ParsedOp::JumpIfFalseKeep(target)
                if *target == tail_pc
        )
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EntryReturnProjectionAbi {
    ObservableF64,
    InternalPredicateF64,
}

#[derive(Debug)]
pub(super) struct EntryReturnClassification {
    pub(super) straight_line_local_publication_rmw_candidate:
        Option<StraightLineLocalPublicationRmwCandidate>,
    pub(super) straight_line_final_metadata_setprop_site_index: Option<usize>,
    pub(super) object_or_undefined: bool,
    pub(super) object: bool,
    pub(super) fresh_object_terminal_undefined: bool,
    pub(super) terminal_undefined: bool,
    pub(super) direct_call: bool,
    pub(super) interop_require_default_object: bool,
    pub(super) host_native_object: bool,
    pub(super) indexed_object: bool,
    pub(super) object_like: bool,
    pub(super) object_method_mixed_objret: bool,
    pub(super) has_object_method_mixed_objret: bool,
    pub(super) straight_line_publication: bool,
    pub(super) materialized_object_or_undefined: bool,
    pub(super) object_or_undefined_return: bool,
}

pub(super) fn classify_entry_return(
    parsed: &[(usize, ParsedOp)],
    mixed_domain_slots: &MixedDomainSlots,
    mixed_domain_osr: bool,
) -> EntryReturnClassification {
    let straight_line_local_publication_rmw_candidate =
        straight_line_local_publication_rmw_candidate(parsed);
    let straight_line_final_metadata_setprop_site_index =
        straight_line_local_publication_rmw_candidate
            .as_ref()
            .map(|candidate| candidate.metadata_setprop_site_index);
    let object_or_undefined =
        object_or_undefined_entry_return_candidate(parsed, mixed_domain_slots);
    let object = object_entry_return_candidate(parsed, mixed_domain_slots);
    let fresh_object_terminal_undefined =
        fresh_object_terminal_undefined_entry_return_candidate(parsed);
    let terminal_undefined = terminal_undefined_entry_return_candidate(parsed);
    let direct_call = direct_call_entry_return_candidate(parsed);
    let interop_require_default_object =
        interop_require_default_object_entry_return_candidate(parsed, mixed_domain_slots);
    let host_native_object =
        loop_suffix_probe_enabled() && host_native_object_entry_return_candidate(parsed);
    let indexed_object =
        loop_suffix_probe_enabled() && indexed_object_entry_return_candidate(parsed);
    let object_like = loop_suffix_probe_enabled()
        && object_like_entry_return_candidate(parsed, mixed_domain_slots);
    let object_method_mixed_objret = object_method_mixed_objret_entry_return_candidate(parsed);
    let has_object_method_mixed_objret = has_object_method_mixed_objret_entry_return(parsed);
    let straight_line_publication = straight_line_publication_probe_enabled()
        && straight_line_publication_object_entry_return_candidate(
            parsed,
            straight_line_local_publication_rmw_candidate.as_ref(),
        );
    let materialized_object_or_undefined =
        materialized_object_or_undefined_entry_return_candidate(parsed, mixed_domain_slots);
    let captured_upvalue_call0_objret = parsed
        .iter()
        .any(|(_, op)| matches!(op, ParsedOp::CapturedUpvalueCall0ObjRet { .. }))
        && object_or_undefined;
    let direct_call0_objret = direct_call0_object_or_undefined_return_candidate(parsed);
    let object_or_undefined_return = captured_upvalue_call0_objret
        || direct_call0_objret
        || mixed_domain_osr
            && (object_or_undefined
                || object
                || fresh_object_terminal_undefined
                || terminal_undefined
                || direct_call
                || interop_require_default_object
                || host_native_object
                || indexed_object
                || object_like
                || object_method_mixed_objret
                || has_object_method_mixed_objret
                || straight_line_publication
                || materialized_object_or_undefined);

    EntryReturnClassification {
        straight_line_local_publication_rmw_candidate,
        straight_line_final_metadata_setprop_site_index,
        object_or_undefined,
        object,
        fresh_object_terminal_undefined,
        terminal_undefined,
        direct_call,
        interop_require_default_object,
        host_native_object,
        indexed_object,
        object_like,
        object_method_mixed_objret,
        has_object_method_mixed_objret,
        straight_line_publication,
        materialized_object_or_undefined,
        object_or_undefined_return,
    }
}

fn direct_call0_object_or_undefined_return_candidate(parsed: &[(usize, ParsedOp)]) -> bool {
    let mut saw_direct_call0_return = false;
    let mut saw_undefined_return = false;
    for i in 0..parsed.len() {
        if i + 1 == parsed.len() && trailing_return_undef_is_unreachable(parsed) {
            continue;
        }
        match parsed[i].1 {
            ParsedOp::Return => {
                if matches!(
                    i.checked_sub(1).and_then(|j| parsed.get(j)),
                    Some((_, ParsedOp::CallDirect { arity: 0, .. }))
                ) {
                    saw_direct_call0_return = true;
                } else if matches!(
                    i.checked_sub(1).and_then(|j| parsed.get(j)),
                    Some((_, ParsedOp::PushUndefined))
                ) {
                    saw_undefined_return = true;
                } else {
                    return false;
                }
            }
            ParsedOp::ReturnUndef => saw_undefined_return = true,
            _ => {}
        }
    }
    saw_direct_call0_return && saw_undefined_return
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailing_undef_after_return_without_target_is_unreachable() {
        let parsed = [(0, ParsedOp::Return), (1, ParsedOp::ReturnUndef)];
        assert!(trailing_return_undef_is_unreachable(&parsed));
    }

    #[test]
    fn targeted_trailing_undef_remains_reachable() {
        let parsed = [
            (0, ParsedOp::JumpIfFalse(4)),
            (2, ParsedOp::Return),
            (4, ParsedOp::ReturnUndef),
        ];
        assert!(!trailing_return_undef_is_unreachable(&parsed));
    }
}
