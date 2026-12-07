
use rusty_js_bytecode::op::{instruction_len_at, op_from_byte, Op};
use rusty_js_jit::deopt::{
    DeoptReason, DeoptRecoveredState, DeoptSite,
    RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
};
use rusty_js_jit::translator::ObjectFieldRmwDeoptDomainMap;

#[derive(Debug, Clone, PartialEq)]
pub(in crate::interp) enum ResumeValue {
    Object(i64),
    Number(f64),
}

#[derive(Debug)]
pub(in crate::interp) struct PropertyWriteResume {
    pub pc: usize,
    pub locals: Vec<(usize, ResumeValue)>,
    pub stack: Vec<ResumeValue>,
}

pub(super) fn is_property_write_exit_site(site: &DeoptSite) -> bool {
    matches!(
        site.reason,
        DeoptReason::RuntimeHelperBailout {
            helper_id: RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
        }
    ) || matches!(
        site.reason,
        DeoptReason::SideEffectCallError { call_pc }
            if call_pc == site.resume_pc && site.stack_depth == 2 && site.stack_slots.len() == 2
    )
}

pub(super) fn has_property_write_exit(sites: &[DeoptSite], state: &DeoptRecoveredState) -> bool {
    sites.iter().any(|site| {
        is_property_write_exit_site(site)
            && site.reason == state.reason
            && site.resume_pc == state.resume_pc
    })
}

fn unique<T: Copy + Ord>(values: &[T]) -> bool {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.windows(2).all(|pair| pair[0] != pair[1])
}

fn instruction_boundary(bytecode: &[u8], target: usize) -> bool {
    let mut pc = 0;
    while pc < target {
        let Some(length) = instruction_len_at(bytecode, pc) else {
            return false;
        };
        let Some(next) = pc.checked_add(length) else {
            return false;
        };
        pc = next;
    }
    pc == target && target <= bytecode.len()
}

#[allow(clippy::too_many_arguments)]
pub(in crate::interp) fn decode_property_write_resume(
    source: &[u8],
    generated: &[u8],
    source_start: usize,
    source_end: usize,
    sites: &[DeoptSite],
    maps: &[ObjectFieldRmwDeoptDomainMap],
    state: &DeoptRecoveredState,
    local_count: usize,
) -> Option<PropertyWriteResume> {
    let trace = super::super::runtime_env_truthy("CRUFT_LEJIT_PROPERTY_WRITE_RESUME_DECODER_TRACE");
    if !instruction_boundary(source, source_start) || !instruction_boundary(source, source_end) {
        if trace {
            eprintln!("[lejit-property-write-resume-refusal] reason=source-boundary source_start={source_start} source_end={source_end} source_len={}", source.len());
        }
        return None;
    }

    let region = source.get(source_start..source_end)?;
    let generated_matches_region = generated == region
        || (generated.get(..region.len())? == region
            && generated.get(region.len()..)? == [Op::ReturnUndef as u8]);
    if !generated_matches_region {
        if trace {
            eprintln!("[lejit-property-write-resume-refusal] reason=generated-body-mismatch source_len={} generated_len={} source_start={source_start} source_end={source_end}", region.len(), generated.len());
        }
        return None;
    }
    let relative = usize::try_from(state.resume_pc).ok()?;
    let mut pc = 0;
    let mut previous = None;
    while pc < relative {
        previous = Some(pc);
        pc = pc.checked_add(instruction_len_at(region, pc)?)?;
    }
    if pc != relative || relative >= region.len() {
        return None;
    }
    let matching_sites = sites
        .iter()
        .filter(|s| s.reason == state.reason && s.resume_pc == state.resume_pc)
        .collect::<Vec<_>>();
    let [site] = matching_sites.as_slice() else {
        if trace {
            eprintln!("[lejit-property-write-resume-refusal] reason=site-match count={} resume_pc={} deopt_reason={:?}", matching_sites.len(), state.resume_pc, state.reason);
        }
        return None;
    };
    if !is_property_write_exit_site(site) {
        return None;
    }
    let matching_maps = maps
        .iter()
        .filter(|m| m.resume_pc == state.resume_pc)
        .collect::<Vec<_>>();
    let [map] = matching_maps.as_slice() else {
        if trace {
            eprintln!(
                "[lejit-property-write-resume-refusal] reason=map-match count={} resume_pc={}",
                matching_maps.len(),
                state.resume_pc
            );
        }
        return None;
    };
    if !map.ready_for_mixed_domain_frame_snapshot
        || !map.owned_string_local_slots.is_empty()
        || !map.owned_string_stack_indices.is_empty()
    {
        if trace {
            eprintln!("[lejit-property-write-resume-refusal] reason=map-domain-ready ready={} owned_locals={} owned_stack={}", map.ready_for_mixed_domain_frame_snapshot, map.owned_string_local_slots.len(), map.owned_string_stack_indices.len());
        }
        return None;
    }
    let next = relative.checked_add(instruction_len_at(region, relative)?)?;
    let op = op_from_byte(region[relative])?;
    let resume = match op {
        Op::SetProp | Op::SetPropStrict
            if site.stack_depth == 2
                && map.object_stack_indices == [0]
                && map.f64_bits_stack_indices == [1]
                && region.get(next).and_then(|b| op_from_byte(*b)) == Some(Op::Pop) =>
        {
            relative
        }
        Op::Pop
            if site.stack_depth == 0
                && map.object_stack_indices.is_empty()
                && map.f64_bits_stack_indices.is_empty() =>
        {
            let prev = previous?;
            if !matches!(
                op_from_byte(region[prev]),
                Some(Op::SetProp | Op::SetPropStrict)
            ) || !sites.iter().any(|s| {
                s.reason == state.reason && s.resume_pc as usize == prev && s.stack_depth == 2
            }) {
                return None;
            }
            next
        }
        _ => return None,
    };
    let live = site
        .live_locals
        .iter()
        .map(|l| l.interp_slot)
        .collect::<Vec<_>>();
    let mut domains = map.object_local_slots.clone();
    domains.extend_from_slice(&map.numeric_local_slots);
    if !unique(&live)
        || !unique(&domains)
        || !unique(&map.materialized_local_slots)
        || !unique(&map.f64_bits_local_slots)
        || domains.len() != live.len()
        || map.materialized_local_slots.len() != live.len()
        || !live.iter().all(|slot| {
            usize::from(*slot) < local_count
                && domains.contains(slot)
                && map.materialized_local_slots.contains(slot)
        })
        || !map
            .f64_bits_local_slots
            .iter()
            .all(|s| map.numeric_local_slots.contains(s))
        || state.local_values.len() != live.len()
    {
        return None;
    }
    let mut locals = Vec::with_capacity(live.len());
    for slot in live {
        let values = state
            .local_values
            .iter()
            .filter(|(s, _)| *s == slot)
            .collect::<Vec<_>>();
        let [(_, raw)] = values.as_slice() else {
            return None;
        };
        let value = if map.object_local_slots.contains(&slot) {
            ResumeValue::Object(*raw)
        } else if map.f64_bits_local_slots.contains(&slot) {
            ResumeValue::Number(f64::from_bits(*raw as u64))
        } else {
            ResumeValue::Number(*raw as f64)
        };
        locals.push((usize::from(slot), value));
    }
    let depth = usize::from(site.stack_depth);
    let slots = site
        .stack_slots
        .iter()
        .map(|s| usize::from(s.interp_slot))
        .collect::<Vec<_>>();
    if slots.len() != depth
        || !unique(&slots)
        || slots.iter().any(|s| *s >= depth)
        || state.stack_values.len() != depth
    {
        return None;
    }
    let mut stack = Vec::with_capacity(depth);
    for slot in 0..depth {
        let values = state
            .stack_values
            .iter()
            .filter(|(s, _)| usize::from(*s) == slot)
            .collect::<Vec<_>>();
        let [(_, raw)] = values.as_slice() else {
            return None;
        };
        stack.push(if slot == 0 {
            ResumeValue::Object(*raw)
        } else {
            ResumeValue::Number(f64::from_bits(*raw as u64))
        });
    }
    let pc = source_start.checked_add(resume)?;
    if trace {
        eprintln!(
            "[lejit-property-write-resume-accepted] source_pc={pc} resume_pc={} deopt_reason={:?} locals={} stack={}",
            state.resume_pc,
            state.reason,
            locals.len(),
            stack.len(),
        );
    }
    Some(PropertyWriteResume { pc, locals, stack })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_jit::deopt::{DeoptLiveLocal, JitLocation};

    #[test]
    fn prewrite_sideeffect_setprop_packet_resumes_at_setprop() {
        let source = vec![Op::SetProp as u8, 0, 0, Op::Pop as u8];
        let mut generated = source.clone();
        generated.push(Op::ReturnUndef as u8);
        let reason = DeoptReason::SideEffectCallError { call_pc: 0 };
        let sites = vec![DeoptSite {
            reason,
            resume_pc: 0,
            live_locals: Vec::new(),
            stack_depth: 2,
            stack_slots: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
        }];
        let maps = vec![ObjectFieldRmwDeoptDomainMap {
            resume_pc: 0,
            object_local_slots: Vec::new(),
            numeric_local_slots: Vec::new(),
            f64_bits_local_slots: Vec::new(),
            owned_string_local_slots: Vec::new(),
            materialized_local_slots: Vec::new(),
            object_stack_indices: vec![0],
            f64_bits_stack_indices: vec![1],
            owned_string_stack_indices: Vec::new(),
            ready_for_mixed_domain_frame_snapshot: true,
        }];
        let state = DeoptRecoveredState {
            reason,
            resume_pc: 0,
            local_values: Vec::new(),
            stack_values: vec![(0, 41), (1, 17.5_f64.to_bits() as i64)],
        };

        assert!(has_property_write_exit(&sites, &state));
        let resume = decode_property_write_resume(
            &source,
            &generated,
            0,
            source.len(),
            &sites,
            &maps,
            &state,
            0,
        )
        .expect("pre-write SetProp packet should decode");
        assert_eq!(resume.pc, 0);
        assert_eq!(
            resume.stack,
            vec![ResumeValue::Object(41), ResumeValue::Number(17.5)]
        );
    }
}
