
use super::lejit_frame_array_object_roots::{
    frame_array_object_root_carrier, FrameArrayObjectRootCarrier,
};
use super::Runtime;
use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MworFrameArrayContractState {
    NotApplicable,
    AwaitingSingleReceiver,
    AwaitingExitTransaction,
    AwaitingRootedInvokeTransaction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MworFrameArrayStaticFacts {
    candidate_present: bool,
    receiver_slot_count: usize,
    property_count: usize,
    setprop_site_count: usize,
    osr_resume_mode: bool,
    exit_profile_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MworExitProfileFacts {
    helper_exit_count: usize,
    overflow_exit_count: usize,
    every_reason_permitted: bool,
    every_helper_exit_has_one_domain_map: bool,
    every_overflow_exit_has_one_safe_int_map: bool,
}

pub(super) struct MworFrameArrayCallPacket {
    pub(super) receiver_slot: usize,
    pub(super) normal_return_storeback_slots: Vec<usize>,
    pub(super) exits: Vec<MworFrameArrayExit>,
    _roots: FrameArrayObjectRootCarrier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MworFrameArrayExit {
    PropertyWrite {
        resume_pc: u32,
        phase: MworPropertyWriteExitPhase,
    },
    IntegerOverflow {
        resume_pc: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MworPropertyWriteExitPhase {
    PrewriteReplay,
    PostwriteNoReplay,
}

pub(super) fn classify_mwor_frame_array_contract(
    func: &rusty_js_jit::CompiledFn,
) -> MworFrameArrayContractState {
    let Some(candidate) = func.multi_write_osr_candidate.as_ref() else {
        return classify_static_mwor_frame_array_contract(MworFrameArrayStaticFacts {
            candidate_present: false,
            receiver_slot_count: 0,
            property_count: 0,
            setprop_site_count: 0,
            osr_resume_mode: false,
            exit_profile_ready: false,
        });
    };

    classify_static_mwor_frame_array_contract(MworFrameArrayStaticFacts {
        candidate_present: true,
        receiver_slot_count: candidate.receiver_slots.len(),
        property_count: candidate.prop_indices.len(),
        setprop_site_count: candidate.setprop_site_indices.len(),
        osr_resume_mode: func.osr_resume_mode,
        exit_profile_ready: has_complete_mwor_exit_profile(func),
    })
}

fn classify_static_mwor_frame_array_contract(
    facts: MworFrameArrayStaticFacts,
) -> MworFrameArrayContractState {
    if !facts.candidate_present {
        return MworFrameArrayContractState::NotApplicable;
    }

    if facts.receiver_slot_count != 1 || facts.property_count == 0 || facts.setprop_site_count == 0
    {
        return MworFrameArrayContractState::AwaitingSingleReceiver;
    }

    if !facts.osr_resume_mode || !facts.exit_profile_ready {
        return MworFrameArrayContractState::AwaitingExitTransaction;
    }

    MworFrameArrayContractState::AwaitingRootedInvokeTransaction
}

fn has_complete_mwor_exit_profile(func: &rusty_js_jit::CompiledFn) -> bool {
    use rusty_js_jit::deopt::{
        DeoptReason, RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
    };

    let helper_exit_count = func
        .deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
            )
        })
        .count();
    let overflow_exit_count = func
        .deopt_sites
        .iter()
        .filter(|site| matches!(site.reason, DeoptReason::IntegerOverflow { .. }))
        .count();
    let every_reason_permitted = func.deopt_sites.iter().all(|site| {
        matches!(
            site.reason,
            DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ) || matches!(site.reason, DeoptReason::IntegerOverflow { .. })
    });
    let every_helper_exit_has_one_domain_map = func
        .deopt_sites
        .iter()
        .filter(|site| {
            matches!(
                site.reason,
                DeoptReason::RuntimeHelperBailout { helper_id }
                    if helper_id == RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
            )
        })
        .all(|site| {
            mwor_property_write_exit_phase(site, &func.object_field_rmw_deopt_domain_maps).is_some()
        });
    let every_overflow_exit_has_one_safe_int_map = func
        .deopt_sites
        .iter()
        .filter(|site| matches!(site.reason, DeoptReason::IntegerOverflow { .. }))
        .all(|site| {
            let DeoptReason::IntegerOverflow { op_pc } = site.reason else {
                return false;
            };
            func.safe_int_overflow_deopt_domain_maps
                .iter()
                .filter(|map| {
                    map.op_pc == op_pc
                        && map.resume_pc == site.resume_pc
                        && (!map.safe_i64_local_slots.is_empty()
                            || !map.safe_i64_stack_indices.is_empty())
                })
                .count()
                == 1
        });
    exit_profile_is_complete(MworExitProfileFacts {
        helper_exit_count,
        overflow_exit_count,
        every_reason_permitted,
        every_helper_exit_has_one_domain_map,
        every_overflow_exit_has_one_safe_int_map,
    })
}

fn mwor_property_write_exit_phase(
    site: &rusty_js_jit::DeoptSite,
    maps: &[rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap],
) -> Option<MworPropertyWriteExitPhase> {
    use rusty_js_jit::deopt::{
        DeoptReason, RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
    };

    if !matches!(
        site.reason,
        DeoptReason::RuntimeHelperBailout { helper_id }
            if helper_id == RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
    ) {
        return None;
    }
    let matching_maps = maps
        .iter()
        .filter(|map| map.resume_pc == site.resume_pc)
        .collect::<Vec<_>>();
    let [map] = matching_maps.as_slice() else {
        return None;
    };
    if !map.ready_for_mixed_domain_frame_snapshot
        || !map.owned_string_local_slots.is_empty()
        || !map.owned_string_stack_indices.is_empty()
    {
        return None;
    }
    match (
        site.stack_depth,
        map.object_stack_indices.as_slice(),
        map.f64_bits_stack_indices.as_slice(),
    ) {
        (2, [0], [1]) => Some(MworPropertyWriteExitPhase::PrewriteReplay),
        (0, [], []) => Some(MworPropertyWriteExitPhase::PostwriteNoReplay),
        _ => None,
    }
}

fn exit_profile_is_complete(facts: MworExitProfileFacts) -> bool {
    facts.helper_exit_count + facts.overflow_exit_count > 0
        && facts.every_reason_permitted
        && facts.every_helper_exit_has_one_domain_map
        && facts.every_overflow_exit_has_one_safe_int_map
}

pub(super) fn mwor_frame_array_call_packet(
    rt: &mut Runtime,
    snapshot: &[Value],
    func: &rusty_js_jit::CompiledFn,
) -> Option<MworFrameArrayCallPacket> {
    let candidate = func.multi_write_osr_candidate.as_ref()?;
    if classify_mwor_frame_array_contract(func)
        != MworFrameArrayContractState::AwaitingRootedInvokeTransaction
    {
        return None;
    }
    let receiver_slot = usize::from(*candidate.receiver_slots.first()?);
    let facts = MworTransactionStaticFacts {
        frame_array_abi: func.func.osr_scalar_arity().is_none()
            && func.func.osr_scalar_mixed_i64_arity().is_none(),
        receiver_is_live: func.osr_snapshot_live_slots.contains(&receiver_slot),
        receiver_is_not_storeback: !func.osr_storeback_slots.contains(&receiver_slot),
    };
    if !transaction_static_admitted(facts) {
        return None;
    }
    let roots = frame_array_object_root_carrier(rt, &[receiver_slot], snapshot)?;
    let exits = func
        .deopt_sites
        .iter()
        .map(|site| match site.reason {
            rusty_js_jit::deopt::DeoptReason::RuntimeHelperBailout { .. } => {
                Some(MworFrameArrayExit::PropertyWrite {
                    resume_pc: site.resume_pc,
                    phase: mwor_property_write_exit_phase(
                        site,
                        &func.object_field_rmw_deopt_domain_maps,
                    )?,
                })
            }
            rusty_js_jit::deopt::DeoptReason::IntegerOverflow { .. } => {
                Some(MworFrameArrayExit::IntegerOverflow {
                    resume_pc: site.resume_pc,
                })
            }
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(MworFrameArrayCallPacket {
        receiver_slot,
        normal_return_storeback_slots: func.osr_storeback_slots.clone(),
        exits,
        _roots: roots,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MworTransactionStaticFacts {
    frame_array_abi: bool,
    receiver_is_live: bool,
    receiver_is_not_storeback: bool,
}

fn transaction_static_admitted(facts: MworTransactionStaticFacts) -> bool {
    facts.frame_array_abi && facts.receiver_is_live && facts.receiver_is_not_storeback
}

#[cfg(test)]
mod tests {
    use super::{
        classify_static_mwor_frame_array_contract, exit_profile_is_complete,
        mwor_property_write_exit_phase, transaction_static_admitted, MworExitProfileFacts,
        MworFrameArrayContractState, MworFrameArrayStaticFacts, MworPropertyWriteExitPhase,
        MworTransactionStaticFacts,
    };
    use rusty_js_jit::deopt::{
        DeoptReason, RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
    };
    use rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap;

    fn helper_site(resume_pc: u32, stack_depth: u8) -> rusty_js_jit::DeoptSite {
        rusty_js_jit::DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout {
                helper_id: RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc,
            live_locals: Vec::new(),
            stack_depth,
            stack_slots: Vec::new(),
        }
    }

    fn domain_map(
        resume_pc: u32,
        object_stack: Vec<u8>,
        f64_stack: Vec<u8>,
    ) -> ObjectFieldRmwDeoptDomainMap {
        ObjectFieldRmwDeoptDomainMap {
            resume_pc,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: object_stack,
            f64_bits_stack_indices: f64_stack,
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }
    }

    #[test]
    fn classifies_prewrite_and_postwrite_property_exit_actions() {
        let prewrite = helper_site(34, 2);
        assert_eq!(
            mwor_property_write_exit_phase(&prewrite, &[domain_map(34, vec![0], vec![1])]),
            Some(MworPropertyWriteExitPhase::PrewriteReplay),
        );

        let postwrite = helper_site(37, 0);
        assert_eq!(
            mwor_property_write_exit_phase(&postwrite, &[domain_map(37, Vec::new(), Vec::new())]),
            Some(MworPropertyWriteExitPhase::PostwriteNoReplay),
        );
        assert_eq!(
            mwor_property_write_exit_phase(&prewrite, &[domain_map(34, vec![0], Vec::new())]),
            None,
        );
        assert_eq!(
            mwor_property_write_exit_phase(
                &prewrite,
                &[
                    domain_map(34, vec![0], vec![1]),
                    domain_map(34, vec![0], vec![1])
                ],
            ),
            None,
        );
    }

    #[test]
    fn classifies_each_mwor_frame_array_admission_boundary() {
        let base = MworFrameArrayStaticFacts {
            candidate_present: true,
            receiver_slot_count: 1,
            property_count: 1,
            setprop_site_count: 2,
            osr_resume_mode: true,
            exit_profile_ready: true,
        };

        assert_eq!(
            classify_static_mwor_frame_array_contract(MworFrameArrayStaticFacts {
                candidate_present: false,
                ..base
            }),
            MworFrameArrayContractState::NotApplicable,
        );
        assert_eq!(
            classify_static_mwor_frame_array_contract(MworFrameArrayStaticFacts {
                receiver_slot_count: 2,
                ..base
            }),
            MworFrameArrayContractState::AwaitingSingleReceiver,
        );
        assert_eq!(
            classify_static_mwor_frame_array_contract(MworFrameArrayStaticFacts {
                exit_profile_ready: false,
                ..base
            }),
            MworFrameArrayContractState::AwaitingExitTransaction,
        );
        assert_eq!(
            classify_static_mwor_frame_array_contract(base),
            MworFrameArrayContractState::AwaitingRootedInvokeTransaction,
        );
    }

    #[test]
    fn requires_an_exhaustive_exit_profile_before_rooted_transaction() {
        assert!(exit_profile_is_complete(MworExitProfileFacts {
            helper_exit_count: 2,
            overflow_exit_count: 1,
            every_reason_permitted: true,
            every_helper_exit_has_one_domain_map: true,
            every_overflow_exit_has_one_safe_int_map: true,
        }));
        assert!(!exit_profile_is_complete(MworExitProfileFacts {
            helper_exit_count: 0,
            overflow_exit_count: 0,
            every_reason_permitted: true,
            every_helper_exit_has_one_domain_map: true,
            every_overflow_exit_has_one_safe_int_map: true,
        }));
        assert!(!exit_profile_is_complete(MworExitProfileFacts {
            helper_exit_count: 2,
            overflow_exit_count: 1,
            every_reason_permitted: false,
            every_helper_exit_has_one_domain_map: true,
            every_overflow_exit_has_one_safe_int_map: true,
        }));
        assert!(!exit_profile_is_complete(MworExitProfileFacts {
            helper_exit_count: 2,
            overflow_exit_count: 1,
            every_reason_permitted: true,
            every_helper_exit_has_one_domain_map: false,
            every_overflow_exit_has_one_safe_int_map: true,
        }));
        assert!(!exit_profile_is_complete(MworExitProfileFacts {
            helper_exit_count: 2,
            overflow_exit_count: 1,
            every_reason_permitted: true,
            every_helper_exit_has_one_domain_map: true,
            every_overflow_exit_has_one_safe_int_map: false,
        }));
    }

    #[test]
    fn requires_a_live_non_storeback_receiver_and_frame_array_abi() {
        let base = MworTransactionStaticFacts {
            frame_array_abi: true,
            receiver_is_live: true,
            receiver_is_not_storeback: true,
        };
        assert!(transaction_static_admitted(base));
        assert!(!transaction_static_admitted(MworTransactionStaticFacts {
            frame_array_abi: false,
            ..base
        }));
        assert!(!transaction_static_admitted(MworTransactionStaticFacts {
            receiver_is_live: false,
            ..base
        }));
        assert!(!transaction_static_admitted(MworTransactionStaticFacts {
            receiver_is_not_storeback: false,
            ..base
        }));
    }
}
