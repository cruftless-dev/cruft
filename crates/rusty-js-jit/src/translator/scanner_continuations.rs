use super::admission_types::ParsedOp;
use super::policy::{
    identifier_keyword_continuation_lowering_enabled,
    identifier_keyword_continuation_lowering_trace_enabled,
    numeric_literal_continuation_lowering_enabled,
    numeric_literal_continuation_lowering_trace_enabled,
    whitespace_comment_scanner_body_lowering_enabled,
    whitespace_comment_scanner_body_lowering_trace_enabled,
};
use super::{local_slot_by_name, push_unique_sorted};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ScannerMarkerCountContinuationContract {
    pub(super) source_slot: u16,
    pub(super) cursor_slot: u16,
    pub(super) code_slot: u16,
    pub(super) word_slot: u16,
    pub(super) token_slot: u16,
    pub(super) count_slot: u16,
    pub(super) charcode_pc: usize,
    pub(super) predicate_pc: usize,
    pub(super) word_branch_pc: usize,
    pub(super) marker_store_pc: usize,
    pub(super) delimiter_length_pcs: Vec<usize>,
    pub(super) count_store_pc: usize,
    pub(super) cursor_store_pc: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IdentifierKeywordContinuationContract {
    pub(super) source_slot: u16,
    pub(super) cursor_slot: u16,
    pub(super) code_slot: u16,
    pub(super) word_slot: u16,
    pub(super) token_slot: u16,
    pub(super) keyword_count_slot: u16,
    pub(super) ident_count_slot: u16,
    pub(super) hash_slot: u16,
    pub(super) charcode_pc: usize,
    pub(super) predicate_pc: usize,
    pub(super) word_branch_pc: usize,
    pub(super) marker_store_pc: usize,
    pub(super) delimiter_length_pc: usize,
    pub(super) keyword_literal_count: usize,
    pub(super) keyword_count_store_pc: usize,
    pub(super) ident_count_store_pc: usize,
    pub(super) hash_charcode_pc: usize,
    pub(super) hash_store_pc: usize,
    pub(super) token_reset_pc: usize,
    pub(super) cursor_store_pc: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NumericLiteralContinuationContract {
    pub(super) source_slot: u16,
    pub(super) cursor_slot: u16,
    pub(super) code_slot: u16,
    pub(super) start_slot: u16,
    pub(super) total_slot: u16,
    pub(super) floats_slot: u16,
    pub(super) hexes_slot: u16,
    pub(super) charcode_sites: Vec<usize>,
    pub(super) ushr_count: usize,
    pub(super) digit_gate_pc: usize,
    pub(super) hex_prefix_branch_pc: usize,
    pub(super) decimal_dot_branch_pc: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WhitespaceCommentScannerContract {
    pub(super) source_slot: u16,
    pub(super) cursor_slot: u16,
    pub(super) code_slot: u16,
    pub(super) spaces_slot: u16,
    pub(super) comments_slot: u16,
    pub(super) lines_slot: u16,
    pub(super) hash_slot: u16,
    pub(super) charcode_sites: Vec<usize>,
    pub(super) first_charcode_pc: usize,
    pub(super) whitespace_branch_pc: usize,
    pub(super) newline_branch_pc: usize,
    pub(super) line_comment_branch_pc: usize,
    pub(super) block_comment_branch_pc: usize,
    pub(super) hash_store_pc: usize,
    pub(super) ushr_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IdentifierBooleanContinuationContract {
    pub(super) word_slot: u16,
    pub(super) cursor_slot: u16,
    pub(super) code_slot: u16,
    pub(super) first_slot: u16,
    pub(super) rest_slot: u16,
    pub(super) charcode_pc: usize,
}

pub(super) fn identifier_boolean_continuation_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<IdentifierBooleanContinuationContract> {
    let charcode_idx = crate::ic_table::lookup_by_key("charCodeAt")?;
    for (charcode_window_idx, window) in parsed.windows(7).enumerate() {
        let [(_, ParsedOp::LoadLocal(word_slot)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(resolve_idx)), (charcode_pc, ParsedOp::LoadLocal(cursor_slot)), (_, ParsedOp::IcMethodCall(call_idx)), (_, ParsedOp::InitLocal(code_slot) | ParsedOp::StoreLocal(code_slot)), (
            _,
            ParsedOp::ScannerAsciiIdentifierStartPredicate {
                tested_slot,
                materialized_slot: first_slot,
            },
        )] = window
        else {
            continue;
        };
        if resolve_idx != call_idx || *resolve_idx != charcode_idx || tested_slot != code_slot {
            continue;
        }

        let tail = &parsed[charcode_window_idx + 7..parsed.len().min(charcode_window_idx + 55)];
        let rest_slot = tail.iter().filter_map(|(_, op)| match op {
            ParsedOp::ScannerAsciiIdentPredicate { tested_slot, materialized_slot }
                if tested_slot == code_slot => Some(*materialized_slot),
            _ => None,
        }).next().or_else(|| {
            tail.windows(12).find_map(|w| {
                let [
                    (_, ParsedOp::LoadLocal(first)), (_, ParsedOp::JumpIfTrueKeep(join)),
                    (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(code)), (_, ParsedOp::PushI32(48)),
                    (_, ParsedOp::Ge), (_, ParsedOp::JumpIfFalseKeep(join_ge)),
                    (_, ParsedOp::Pop), (_, ParsedOp::LoadLocal(code_hi)), (_, ParsedOp::PushI32(57)),
                    (_, ParsedOp::Le), (_, ParsedOp::InitLocal(rest) | ParsedOp::StoreLocal(rest)),
                ] = w else { return None };
                (first == first_slot && code == code_slot && code_hi == code_slot && join == join_ge).then_some(*rest)
            })
        })?;
        let has_cursor_zero_ternary = parsed.windows(4).any(|w| {
            matches!(w[0].1, ParsedOp::LoadLocal(slot) if slot == *cursor_slot)
                && matches!(w[1].1, ParsedOp::PushI32(0))
                && matches!(w[2].1, ParsedOp::StrictEq)
                && matches!(w[3].1, ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrue(_))
        });
        let early_false_returns = parsed
            .windows(2)
            .filter(|w| {
                matches!(
                    w[0].1,
                    ParsedOp::PushBooleanLiteral(false) | ParsedOp::PushI32(0)
                ) && matches!(w[1].1, ParsedOp::Return)
            })
            .count();
        let has_backedge = parsed
            .iter()
            .any(|(pc, op)| matches!(op, ParsedOp::Jump(target) if target < pc));
        if has_cursor_zero_ternary && early_false_returns >= 1 && has_backedge {
            return Some(IdentifierBooleanContinuationContract {
                word_slot: *word_slot,
                cursor_slot: *cursor_slot,
                code_slot: *code_slot,
                first_slot: *first_slot,
                rest_slot,
                charcode_pc: *charcode_pc,
            });
        }
    }
    None
}

pub(super) fn scanner_predicate_materialized_slots(parsed: &[(usize, ParsedOp)]) -> Vec<u16> {
    let mut slots = Vec::new();
    for (_, op) in parsed {
        match *op {
            ParsedOp::ScannerAsciiWordPredicate {
                materialized_slot, ..
            }
            | ParsedOp::ScannerAsciiIdentPredicate {
                materialized_slot, ..
            }
            | ParsedOp::ScannerAsciiIdentifierStartPredicate {
                materialized_slot, ..
            }
            | ParsedOp::ScannerAsciiLineBreakPredicate {
                materialized_slot, ..
            } => push_unique_sorted(&mut slots, materialized_slot),
            _ => {}
        }
    }
    slots
}

pub(super) fn scanner_word_charcode_count_hash_generic_safe(parsed: &[(usize, ParsedOp)]) -> bool {
    scanner_word_charcode_count_hash_generic_slots(parsed).is_some()
}

pub(super) fn scanner_word_charcode_count_hash_generic_slots(
    parsed: &[(usize, ParsedOp)],
) -> Option<(u16, u16, u16, u16)> {
    let Some(charcode_idx) = crate::ic_table::lookup_by_key("charCodeAt") else {
        return None;
    };
    if parsed.iter().any(|(_, op)| {
        matches!(
            op,
            ParsedOp::PrimitiveStringIndexRead { .. }
                | ParsedOp::StringAppendPrimitiveAsciiIdentRun { .. }
                | ParsedOp::StringAppendPrimitiveAsciiNonIdentGt32Run { .. }
                | ParsedOp::StringAppendPrimitiveCodeUnit { .. }
                | ParsedOp::StringConcatOwnedResult { .. }
                | ParsedOp::StringConcatLocalValue { .. }
                | ParsedOp::StringConcatLocalValuePreserveRight { .. }
                | ParsedOp::IdentifierKeywordContinuationProduce { .. }
                | ParsedOp::Site874WordRunContinuationProduce { .. }
                | ParsedOp::NumericLiteralContinuationProduce { .. }
                | ParsedOp::WhitespaceCommentScannerBodyProduce { .. }
        )
    }) {
        return None;
    }

    let Some((predicate_idx, source_slot, cursor_slot, code_slot, word_slot)) =
        parsed.windows(7).enumerate().find_map(|(idx, window)| {
            let [
                (_, ParsedOp::LoadLocal(source_slot)),
                (_, ParsedOp::Dup),
                (_, ParsedOp::IcMethodResolve(resolve_idx)),
                (_, ParsedOp::LoadLocal(cursor_slot)),
                (_, ParsedOp::IcMethodCall(call_idx)),
                (_, ParsedOp::InitLocal(code_slot) | ParsedOp::StoreLocal(code_slot)),
                (
                    _,
                    ParsedOp::ScannerAsciiWordPredicate {
                        tested_slot,
                        materialized_slot,
                    },
                ),
            ] = window
            else {
                return None;
            };
            if resolve_idx == call_idx && *resolve_idx == charcode_idx && tested_slot == code_slot {
                Some((idx + 6, *source_slot, *cursor_slot, *code_slot, *materialized_slot))
            } else {
                None
            }
        })
    else {
        return None;
    };

    let Some((branch_idx, delimiter_pc)) =
        parsed[predicate_idx + 1..]
            .iter()
            .enumerate()
            .find_map(|(rel, (_, op))| {
                let branch_idx = predicate_idx + 1 + rel;
                if matches!(
                    parsed.get(branch_idx.saturating_sub(1)),
                    Some((_, ParsedOp::LoadLocal(slot))) if *slot == word_slot
                ) {
                    if let ParsedOp::JumpIfFalse(target) = *op {
                        return Some((branch_idx, target));
                    }
                }
                None
            })
    else {
        return None;
    };
    let Some(delimiter_idx) = parsed.iter().position(|(pc, _)| *pc == delimiter_pc) else {
        return None;
    };
    if branch_idx >= delimiter_idx {
        return None;
    }
    let word_arm = &parsed[branch_idx + 1..delimiter_idx];

    let valid_postinc_storeback = |base_slot: u16,
                                   old_slot: u16,
                                   new_slot: u16,
                                   load_new_slot: u16,
                                   store_base_slot: u16,
                                   load_old_slot: u16| {
        base_slot == store_base_slot
            && new_slot == load_new_slot
            && old_slot == load_old_slot
            && base_slot != source_slot
            && base_slot != cursor_slot
            && base_slot != code_slot
            && base_slot != word_slot
    };
    let count_store = word_arm
        .windows(10)
        .find_map(|window| {
            let [
                (_, ParsedOp::LoadLocal(base_slot)),
                (_, ParsedOp::ToNumeric),
                (_, ParsedOp::Dup),
                (_, ParsedOp::StoreLocal(old_slot)),
                (_, ParsedOp::Inc | ParsedOp::IncI64),
                (_, ParsedOp::StoreLocal(new_slot)),
                (_, ParsedOp::LoadLocal(load_new_slot)),
                (_, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)),
                (_, ParsedOp::LoadLocal(load_old_slot)),
                (_, ParsedOp::Pop),
            ] = window
            else {
                return None;
            };
            valid_postinc_storeback(
                *base_slot,
                *old_slot,
                *new_slot,
                *load_new_slot,
                *store_base_slot,
                *load_old_slot,
            )
            .then_some(*base_slot)
        })
        .or_else(|| {
            word_arm.windows(11).find_map(|window| {
                let [
                    (_, ParsedOp::LoadLocal(base_slot)),
                    (_, ParsedOp::ToNumeric),
                    (_, ParsedOp::Dup),
                    (_, ParsedOp::StoreLocal(old_slot)),
                    (_, ParsedOp::Inc | ParsedOp::IncI64),
                    (_, ParsedOp::StoreLocal(new_slot)),
                    (_, ParsedOp::LoadLocal(load_new_slot)),
                    (
                        _,
                        ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot),
                    ),
                    (_, ParsedOp::ResetLocalCellNop),
                    (_, ParsedOp::LoadLocal(load_old_slot)),
                    (_, ParsedOp::Pop),
                ] = window
                else {
                    return None;
                };
                valid_postinc_storeback(
                    *base_slot,
                    *old_slot,
                    *new_slot,
                    *load_new_slot,
                    *store_base_slot,
                    *load_old_slot,
                )
                .then_some(*base_slot)
            })
        })
        .or_else(|| {
            word_arm.windows(3).find_map(|window| {
                if matches!(window[0].1, ParsedOp::LoadLocal(slot)
                    if slot != source_slot && slot != cursor_slot && slot != code_slot && slot != word_slot)
                    && matches!(window[1].1, ParsedOp::Inc | ParsedOp::IncI64)
                    && matches!(
                        (window[0].1, window[2].1),
                        (ParsedOp::LoadLocal(src), ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst))
                            if src == dst
                    )
                {
                    if let ParsedOp::LoadLocal(slot) = window[0].1 {
                        return Some(slot);
                    }
                }
                None
            })
        })?;

    let hash_store = word_arm.windows(9).find_map(|window| {
        let [
            (_, ParsedOp::LoadLocal(hash_slot)),
            (_, ParsedOp::LoadLocal(load_code_slot)),
            (_, ParsedOp::BitXor),
            (_, ParsedOp::PushI32(16_777_619)),
            (_, ParsedOp::StaticMathImul | ParsedOp::MathImul),
            (_, ParsedOp::PushI32(0)),
            (_, ParsedOp::UShr),
            (_, ParsedOp::Dup),
            (_, ParsedOp::StoreLocal(store_hash_slot) | ParsedOp::InitLocal(store_hash_slot)),
        ] = window
        else {
            return None;
        };
        (hash_slot == store_hash_slot
            && *load_code_slot == code_slot
            && *hash_slot != source_slot
            && *hash_slot != cursor_slot
            && *hash_slot != code_slot
            && *hash_slot != word_slot)
            .then_some(*hash_slot)
    })?;

    let cursor_store = parsed[delimiter_idx..].windows(3).any(|window| {
        matches!(window[0].1, ParsedOp::LoadLocal(slot) if slot == cursor_slot)
            && matches!(window[1].1, ParsedOp::Inc | ParsedOp::IncI64)
            && matches!(window[2].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == cursor_slot)
    }) || parsed[delimiter_idx..].windows(10).any(|window| {
        let [
            (_, ParsedOp::LoadLocal(base_slot)),
            (_, ParsedOp::ToNumeric),
            (_, ParsedOp::Dup),
            (_, ParsedOp::StoreLocal(old_slot)),
            (_, ParsedOp::Inc | ParsedOp::IncI64),
            (_, ParsedOp::StoreLocal(new_slot)),
            (_, ParsedOp::LoadLocal(load_new_slot)),
            (_, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)),
            (_, ParsedOp::LoadLocal(load_old_slot)),
            (_, ParsedOp::Pop),
        ] = window
        else {
            return false;
        };
        *base_slot == cursor_slot
            && base_slot == store_base_slot
            && new_slot == load_new_slot
            && old_slot == load_old_slot
    }) || parsed[delimiter_idx..].windows(11).any(|window| {
        let [
            (_, ParsedOp::LoadLocal(base_slot)),
            (_, ParsedOp::ToNumeric),
            (_, ParsedOp::Dup),
            (_, ParsedOp::StoreLocal(old_slot)),
            (_, ParsedOp::Inc | ParsedOp::IncI64),
            (_, ParsedOp::StoreLocal(new_slot)),
            (_, ParsedOp::LoadLocal(load_new_slot)),
            (_, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)),
            (_, ParsedOp::ResetLocalCellNop),
            (_, ParsedOp::LoadLocal(load_old_slot)),
            (_, ParsedOp::Pop),
        ] = window
        else {
            return false;
        };
        *base_slot == cursor_slot
            && base_slot == store_base_slot
            && new_slot == load_new_slot
            && old_slot == load_old_slot
    });
    if !cursor_store {
        return None;
    }
    Some((source_slot, cursor_slot, count_store, hash_store))
}

pub(super) fn identifier_keyword_continuation_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<IdentifierKeywordContinuationContract> {
    let charcode_idx = crate::ic_table::lookup_by_key("charCodeAt")?;
    let length_idx = crate::ic_table::lookup_by_key("length")?;
    let mut idx = 0usize;
    while idx + 9 < parsed.len() {
        let [(_, ParsedOp::LoadLocal(source_slot)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(resolve_idx)), (charcode_pc, ParsedOp::LoadLocal(cursor_slot)), (_, ParsedOp::IcMethodCall(call_idx)), (_, ParsedOp::InitLocal(code_slot) | ParsedOp::StoreLocal(code_slot)), (
            predicate_pc,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot,
                materialized_slot: word_slot,
            },
        )] = parsed.get(idx..idx + 7)?
        else {
            idx += 1;
            continue;
        };
        if resolve_idx != call_idx || *resolve_idx != charcode_idx || tested_slot != code_slot {
            idx += 1;
            continue;
        }
        let Some((word_branch_idx, word_branch_pc, delimiter_pc)) = parsed
            [idx + 7..(idx + 96).min(parsed.len())]
            .iter()
            .enumerate()
            .find_map(|(rel, (pc, op))| {
                if !matches!(op, ParsedOp::JumpIfFalse(_)) || rel == 0 {
                    return None;
                }
                let branch_idx = idx + 7 + rel;
                if matches!(
                    parsed.get(branch_idx.saturating_sub(1)),
                    Some((_, ParsedOp::LoadLocal(slot))) if *slot == *word_slot
                ) {
                    if let ParsedOp::JumpIfFalse(target) = *op {
                        return Some((branch_idx, *pc, target));
                    }
                }
                None
            })
        else {
            idx += 1;
            continue;
        };
        let word_arm_start = word_branch_idx + 1;
        let Some(delimiter_idx) = parsed.iter().position(|(pc, _)| *pc == delimiter_pc) else {
            idx += 1;
            continue;
        };
        let Some((marker_store_idx, marker_store_pc, token_slot)) = parsed
            .get(word_arm_start..delimiter_idx)
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .find_map(|(rel, (pc, op))| match op {
                ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                    Some((word_arm_start + rel, *pc, *slot))
                }
                _ => None,
            })
        else {
            idx += 1;
            continue;
        };
        let word_arm = parsed.get(word_arm_start..=marker_store_idx).unwrap_or(&[]);
        let word_arm_uses_source_cursor = word_arm.windows(4).any(|window| {
            matches!(window[0].1, ParsedOp::LoadLocal(slot) if slot == *source_slot)
                && matches!(window[1].1, ParsedOp::LoadLocal(slot) if slot == *cursor_slot)
                && matches!(window[2].1, ParsedOp::PrimitiveStringIndexRead { .. })
                && matches!(window[3].1, ParsedOp::Add)
        }) || word_arm.windows(4).any(|window| {
            matches!(window[0].1, ParsedOp::LoadLocal(slot) if slot == token_slot)
                && matches!(window[1].1, ParsedOp::LoadLocal(slot) if slot == *source_slot)
                && matches!(window[2].1, ParsedOp::LoadLocal(slot) if slot == *cursor_slot)
                && matches!(
                    window[3].1,
                    ParsedOp::StringAppendPrimitiveAsciiIdentRun {
                        left_slot,
                        receiver_slot,
                        index_slot
                    } if left_slot == token_slot
                        && receiver_slot == *source_slot
                        && index_slot == *cursor_slot
                )
        });
        if !word_arm_uses_source_cursor {
            idx += 1;
            continue;
        }
        let delimiter_scan_end = (delimiter_idx + 96).min(parsed.len());
        let delimiter = &parsed[delimiter_idx..delimiter_scan_end];
        let Some(delimiter_length_pc) = delimiter.windows(2).find_map(|window| {
            if matches!(window[0].1, ParsedOp::LoadLocal(slot) if slot == token_slot)
                && matches!(window[1].1, ParsedOp::IcPropertyGet(idx) if idx == length_idx)
            {
                Some(window[1].0)
            } else {
                None
            }
        }) else {
            idx += 1;
            continue;
        };
        let keyword_literal_count = delimiter
            .iter()
            .filter(|(_, op)| matches!(op, ParsedOp::PushStringConst { len, .. } if matches!(*len, 2 | 3 | 4 | 5 | 6 | 7 | 8)))
            .count();
        if keyword_literal_count < 12 {
            idx += 1;
            continue;
        }
        let mut inc_stores = delimiter
            .windows(3)
            .filter_map(|window| {
                if matches!(window[0].1, ParsedOp::LoadLocal(slot) if matches!(window[2].1, ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst) if dst == slot))
                    && matches!(window[1].1, ParsedOp::Inc | ParsedOp::IncI64)
                {
                    match window[2].1 {
                        ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                            Some((window[2].0, slot))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        inc_stores.extend(delimiter.windows(10).filter_map(|window| {
            let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (store_pc, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
                window
            else {
                return None;
            };
            if base_slot == store_base_slot
                && new_slot == load_new_slot
                && old_slot == load_old_slot
            {
                Some((*store_pc, *base_slot))
            } else {
                None
            }
        }));
        inc_stores.extend(delimiter.windows(11).filter_map(|window| {
            let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (store_pc, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
                window
            else {
                return None;
            };
            if base_slot == store_base_slot
                && new_slot == load_new_slot
                && old_slot == load_old_slot
            {
                Some((*store_pc, *base_slot))
            } else {
                None
            }
        }));
        inc_stores.retain(|(_, slot)| {
            *slot != *source_slot
                && *slot != *cursor_slot
                && *slot != *code_slot
                && *slot != *word_slot
                && *slot != token_slot
        });
        inc_stores.sort_unstable();
        inc_stores.dedup();
        if inc_stores.len() < 2 {
            idx += 1;
            continue;
        }
        let (keyword_count_store_pc, keyword_count_slot) = inc_stores[0];
        let (ident_count_store_pc, ident_count_slot) = inc_stores[1];
        let hash_region = &parsed[delimiter_idx..];
        let Some((hash_charcode_pc, hash_store_pc, hash_slot)) =
            hash_region.windows(8).find_map(|window| {
                let token_charcode = matches!(window[0].1, ParsedOp::LoadLocal(slot) if slot == token_slot)
                    && matches!(window[1].1, ParsedOp::Dup)
                    && matches!(window[2].1, ParsedOp::IcMethodResolve(idx) if idx == charcode_idx)
                    && matches!(window[4].1, ParsedOp::IcMethodCall(idx) if idx == charcode_idx);
                if !token_charcode {
                    return None;
                }
                for hash_window in hash_region.windows(5) {
                    if matches!(hash_window[0].1, ParsedOp::UShr)
                        && matches!(hash_window[1].1, ParsedOp::Dup)
                        && matches!(hash_window[2].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot != token_slot && slot != *cursor_slot)
                    {
                        let slot = match hash_window[2].1 {
                            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => slot,
                            _ => unreachable!(),
                        };
                        return Some((window[4].0, hash_window[2].0, slot));
                    }
                }
                None
            })
        else {
            idx += 1;
            continue;
        };
        let Some((token_reset_pc, cursor_store_pc)) = parsed[delimiter_idx..]
            .windows(3)
            .find_map(|window| {
                if matches!(window[0].1, ParsedOp::PushStringConst { len: 0, .. })
                    && matches!(window[2].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == token_slot)
                {
                    Some(window[2].0)
                } else {
                    None
                }
            })
            .and_then(|token_reset_pc| {
                parsed[delimiter_idx..]
                    .windows(3)
                    .find_map(|window| {
                        if matches!(window[0].1, ParsedOp::LoadLocal(slot) if slot == *cursor_slot)
                            && matches!(window[1].1, ParsedOp::Inc | ParsedOp::IncI64)
                            && matches!(window[2].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == *cursor_slot)
                        {
                            Some((token_reset_pc, window[2].0))
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        parsed[delimiter_idx..].windows(10).find_map(|window| {
                            let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (store_pc, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
                                window
                            else {
                                return None;
                            };
                            if base_slot == cursor_slot
                                && base_slot == store_base_slot
                                && new_slot == load_new_slot
                                && old_slot == load_old_slot
                            {
                                Some((token_reset_pc, *store_pc))
                            } else {
                                None
                            }
                        })
                    })
                    .or_else(|| {
                        parsed[delimiter_idx..].windows(11).find_map(|window| {
                            let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (store_pc, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
                                window
                            else {
                                return None;
                            };
                            if base_slot == cursor_slot
                                && base_slot == store_base_slot
                                && new_slot == load_new_slot
                                && old_slot == load_old_slot
                            {
                                Some((token_reset_pc, *store_pc))
                            } else {
                                None
                            }
                        })
                    })
            })
        else {
            idx += 1;
            continue;
        };
        return Some(IdentifierKeywordContinuationContract {
            source_slot: *source_slot,
            cursor_slot: *cursor_slot,
            code_slot: *code_slot,
            word_slot: *word_slot,
            token_slot,
            keyword_count_slot,
            ident_count_slot,
            hash_slot,
            charcode_pc: *charcode_pc,
            predicate_pc: *predicate_pc,
            word_branch_pc,
            marker_store_pc,
            delimiter_length_pc,
            keyword_literal_count,
            keyword_count_store_pc,
            ident_count_store_pc,
            hash_charcode_pc,
            hash_store_pc,
            token_reset_pc,
            cursor_store_pc,
        });
    }
    None
}

pub(super) fn identifier_keyword_continuation_compact_miss_reason(
    parsed: &[(usize, ParsedOp)],
) -> &'static str {
    if identifier_keyword_continuation_contract(parsed).is_some() {
        return "none";
    }
    let Some(length_idx) = crate::ic_table::lookup_by_key("length") else {
        return "missing-length-ic";
    };
    let Some((predicate_idx, _, word_slot)) =
        parsed.iter().enumerate().find_map(|(idx, (pc, op))| {
            if let ParsedOp::ScannerAsciiWordPredicate {
                materialized_slot, ..
            } = *op
            {
                Some((idx, *pc, materialized_slot))
            } else {
                None
            }
        })
    else {
        return "missing-word-predicate";
    };
    let Some((branch_idx, delimiter_pc)) = parsed[predicate_idx + 1..parsed.len()]
        .iter()
        .enumerate()
        .find_map(|(rel, (_, op))| {
            let branch_idx = predicate_idx + 1 + rel;
            if matches!(
                parsed.get(branch_idx.saturating_sub(1)),
                Some((_, ParsedOp::LoadLocal(slot))) if *slot == word_slot
            ) {
                if let ParsedOp::JumpIfFalse(target) = *op {
                    return Some((branch_idx, target));
                }
            }
            None
        })
    else {
        return "missing-word-branch";
    };
    let Some(delimiter_idx) = parsed.iter().position(|(pc, _)| *pc == delimiter_pc) else {
        return "missing-delimiter-target";
    };
    if parsed[branch_idx + 1..delimiter_idx]
        .iter()
        .all(|(_, op)| !matches!(op, ParsedOp::StoreLocal(_) | ParsedOp::InitLocal(_)))
    {
        return "missing-token-store";
    }
    let delimiter = &parsed[delimiter_idx..(delimiter_idx + 96).min(parsed.len())];
    if !delimiter.windows(2).any(|window| {
        matches!(window[0].1, ParsedOp::LoadLocal(_))
            && matches!(window[1].1, ParsedOp::IcPropertyGet(idx) if idx == length_idx)
    }) {
        return "missing-token-length";
    }
    let keyword_literal_count = delimiter
        .iter()
        .filter(|(_, op)| {
            matches!(op, ParsedOp::PushStringConst { len, .. } if matches!(*len, 2 | 3 | 4 | 5 | 6 | 7 | 8))
        })
        .count();
    if keyword_literal_count < 12 {
        return "keyword-literal-count-under-12";
    }
    let mut inc_stores = delimiter
        .windows(3)
        .filter_map(|window| {
            if matches!(window[0].1, ParsedOp::LoadLocal(slot) if matches!(window[2].1, ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst) if dst == slot))
                    && matches!(window[1].1, ParsedOp::Inc | ParsedOp::IncI64)
            {
                match window[2].1 {
                    ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                        Some((window[2].0, slot))
                    }
                    _ => None,
                }
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    inc_stores.extend(delimiter.windows(10).filter_map(|window| {
        let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (store_pc, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
            window
        else {
            return None;
        };
        if base_slot == store_base_slot && new_slot == load_new_slot && old_slot == load_old_slot {
            Some((*store_pc, *base_slot))
        } else {
            None
        }
    }));
    inc_stores.extend(delimiter.windows(11).filter_map(|window| {
        let [(_, ParsedOp::LoadLocal(base_slot)), (_, ParsedOp::ToNumeric), (_, ParsedOp::Dup), (_, ParsedOp::StoreLocal(old_slot)), (_, ParsedOp::Inc | ParsedOp::IncI64), (_, ParsedOp::StoreLocal(new_slot)), (_, ParsedOp::LoadLocal(load_new_slot)), (store_pc, ParsedOp::StoreLocal(store_base_slot) | ParsedOp::InitLocal(store_base_slot)), (_, ParsedOp::ResetLocalCellNop), (_, ParsedOp::LoadLocal(load_old_slot)), (_, ParsedOp::Pop)] =
            window
        else {
            return None;
        };
        if base_slot == store_base_slot && new_slot == load_new_slot && old_slot == load_old_slot {
            Some((*store_pc, *base_slot))
        } else {
            None
        }
    }));
    inc_stores.dedup();
    if inc_stores.len() < 2 {
        return "missing-two-counter-stores";
    }
    "missing-tail"
}

pub(super) fn numeric_literal_continuation_contract(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Option<NumericLiteralContinuationContract> {
    let source_slot = local_slot_by_name(locals, "source")?;
    let cursor_slot = local_slot_by_name(locals, "p")?;
    let code_slot = local_slot_by_name(locals, "c")?;
    let start_slot = local_slot_by_name(locals, "start")?;
    let total_slot = local_slot_by_name(locals, "total")?;
    let floats_slot = local_slot_by_name(locals, "floats")?;
    let hexes_slot = local_slot_by_name(locals, "hexes")?;
    let charcode_idx = crate::ic_table::lookup_by_key("charCodeAt")?;
    let charcode_sites = parsed
        .windows(5)
        .filter_map(|window| match window {
            [
                (_, ParsedOp::LoadLocal(src)),
                (_, ParsedOp::Dup),
                (_, ParsedOp::IcMethodResolve(resolve_idx)),
                (_, ParsedOp::LoadLocal(_)),
                (pc, ParsedOp::IcMethodCall(call_idx)),
            ] if *src == source_slot
                && *resolve_idx == charcode_idx
                && *call_idx == charcode_idx =>
            {
                Some(*pc)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if charcode_sites.len() < 3 {
        return None;
    }
    let digit_gate_pc = parsed.windows(6).find_map(|window| match window {
        [
            (_, ParsedOp::LoadLocal(slot_a)),
            (_, ParsedOp::PushI32(48)),
            (_, ParsedOp::Ge),
            (pc, ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfFalse(_)),
            (_, ParsedOp::Pop),
            (_, ParsedOp::LoadLocal(slot_b)),
        ] if *slot_a == code_slot && *slot_b == code_slot => Some(*pc),
        _ => None,
    })?;
    let hex_prefix_branch_pc = parsed.windows(6).find_map(|window| match window {
        [
            (_, ParsedOp::LoadLocal(slot)),
            (_, ParsedOp::PushI32(48)),
            (_, ParsedOp::StrictEq),
            (pc, ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfFalse(_)),
            (_, ParsedOp::Pop),
            (_, ParsedOp::LoadLocal(src)),
        ] if *slot == code_slot && *src == source_slot => Some(*pc),
        _ => None,
    })?;
    let decimal_dot_branch_pc = parsed.windows(4).find_map(|window| match window {
        [
            (_, ParsedOp::LoadLocal(slot)),
            (_, ParsedOp::PushI32(46)),
            (_, ParsedOp::StrictEq),
            (pc, ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrueKeep(_)),
        ] if *slot == code_slot => Some(*pc),
        _ => None,
    });
    let stores_slot = |slot: u16| {
        parsed.iter().any(|(_, op)| {
            matches!(op, ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst) if *dst == slot)
        })
    };
    if !stores_slot(cursor_slot)
        || !stores_slot(start_slot)
        || !stores_slot(total_slot)
        || !stores_slot(floats_slot)
        || !stores_slot(hexes_slot)
    {
        return None;
    }
    let ushr_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::UShr))
        .count();
    if ushr_count < 2 {
        return None;
    }
    Some(NumericLiteralContinuationContract {
        source_slot,
        cursor_slot,
        code_slot,
        start_slot,
        total_slot,
        floats_slot,
        hexes_slot,
        charcode_sites,
        ushr_count,
        digit_gate_pc,
        hex_prefix_branch_pc,
        decimal_dot_branch_pc,
    })
}

pub(super) fn whitespace_comment_scanner_contract(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Option<WhitespaceCommentScannerContract> {
    whitespace_comment_scanner_contract_checked(parsed, locals).ok()
}

fn whitespace_comment_scanner_contract_checked(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) -> Result<WhitespaceCommentScannerContract, &'static str> {
    let source_slot = local_slot_by_name(locals, "source").ok_or("missing-source-local")?;
    let cursor_slot = local_slot_by_name(locals, "p").ok_or("missing-p-local")?;
    let code_slot = local_slot_by_name(locals, "c").ok_or("missing-c-local")?;
    let spaces_slot = local_slot_by_name(locals, "spaces").ok_or("missing-spaces-local")?;
    let comments_slot = local_slot_by_name(locals, "comments").ok_or("missing-comments-local")?;
    let lines_slot = local_slot_by_name(locals, "lines").ok_or("missing-lines-local")?;
    let hash_slot = local_slot_by_name(locals, "hash").ok_or("missing-hash-local")?;
    let charcode_idx = crate::ic_table::lookup_by_key("charCodeAt").ok_or("missing-charcode-ic")?;
    let length_idx = crate::ic_table::lookup_by_key("length").ok_or("missing-length-ic")?;

    let charcode_sites = parsed
        .iter()
        .filter_map(|(pc, op)| match op {
            ParsedOp::IcMethodCall(call_idx) if *call_idx == charcode_idx => Some(*pc),
            _ => None,
        })
        .collect::<Vec<_>>();
    if charcode_sites.len() < 4 {
        return Err("fewer-than-four-charcode-sites");
    }

    let source_length_guard = parsed.windows(3).any(|window| {
        matches!(window[0].1, ParsedOp::LoadLocal(slot) if slot == source_slot)
            && matches!(window[1].1, ParsedOp::IcPropertyGet(idx) if idx == length_idx)
            && matches!(window[2].1, ParsedOp::Lt)
    });
    if !source_length_guard {
        return Err("missing-source-length-guard");
    }

    let branch_on_code_eq = |needle: i32| {
        parsed.windows(4).find_map(|window| match window {
            [
                (_, ParsedOp::LoadLocal(slot)),
                (_, ParsedOp::PushI32(value)),
                (_, ParsedOp::StrictEq),
                (pc, ParsedOp::JumpIfFalse(_) | ParsedOp::JumpIfTrueKeep(_)),
            ] if *slot == code_slot && *value == needle => Some(*pc),
            _ => None,
        })
    };
    let whitespace_branch_pc = branch_on_code_eq(32).ok_or("missing-space-branch")?;
    let newline_branch_pc = branch_on_code_eq(10).ok_or("missing-newline-branch")?;

    let source_charcode_at_cursor_plus_one = |needle: i32| {
        parsed.windows(8).find_map(|window| {
            let has_source_receiver =
                matches!(window[0].1, ParsedOp::LoadLocal(src) if src == source_slot)
                    && matches!(window[2].1, ParsedOp::IcMethodResolve(resolve_idx) if resolve_idx == charcode_idx);
            let has_cursor_plus_one =
                matches!(window[3].1, ParsedOp::LoadLocal(cursor) if cursor == cursor_slot)
                    && matches!(window[4].1, ParsedOp::PushI32(1))
                    && matches!(window[5].1, ParsedOp::Add)
                    && matches!(window[6].1, ParsedOp::IcMethodCall(call_idx) if call_idx == charcode_idx);
            if has_source_receiver
                && has_cursor_plus_one
                && matches!(window[7].1, ParsedOp::PushI32(value) if value == needle)
            {
                Some(window[7].0)
            } else {
                None
            }
        })
    };
    let line_comment_branch_pc =
        source_charcode_at_cursor_plus_one(47).ok_or("missing-line-comment-lookahead")?;
    let block_comment_branch_pc =
        source_charcode_at_cursor_plus_one(42).ok_or("missing-block-comment-lookahead")?;

    let inc_store_for = |slot: u16| {
        let compact = parsed.windows(3).any(|window| {
            matches!(window[0].1, ParsedOp::LoadLocal(src) if src == slot)
                && matches!(window[1].1, ParsedOp::Inc | ParsedOp::IncI64)
                && matches!(window[2].1, ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst) if dst == slot)
        });
        compact
            || parsed.windows(4).any(|window| {
                matches!(window[0].1, ParsedOp::LoadLocal(src) if src == slot)
                    && matches!(window[1].1, ParsedOp::ToNumeric)
                    && matches!(window[2].1, ParsedOp::Inc | ParsedOp::IncI64)
                    && matches!(window[3].1, ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst) if dst == slot)
            })
    };
    if !inc_store_for(spaces_slot) || !inc_store_for(comments_slot) || !inc_store_for(lines_slot) {
        return Err("missing-counter-increment-store");
    }

    let hash_store_pc = parsed.windows(3).find_map(|window| {
        if matches!(window[0].1, ParsedOp::UShr)
            && matches!(window[1].1, ParsedOp::Dup)
            && matches!(window[2].1, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if slot == hash_slot)
        {
            Some(window[2].0)
        } else {
            None
        }
    })
    .ok_or("missing-hash-ushr-store")?;
    let ushr_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::UShr))
        .count();

    Ok(WhitespaceCommentScannerContract {
        source_slot,
        cursor_slot,
        code_slot,
        spaces_slot,
        comments_slot,
        lines_slot,
        hash_slot,
        first_charcode_pc: charcode_sites[0],
        charcode_sites,
        whitespace_branch_pc,
        newline_branch_pc,
        line_comment_branch_pc,
        block_comment_branch_pc,
        hash_store_pc,
        ushr_count,
    })
}

pub(super) fn rewrite_identifier_keyword_continuation_production(
    parsed: &mut Vec<(usize, ParsedOp)>,
) {
    if !identifier_keyword_continuation_lowering_enabled() {
        return;
    }
    let Some(contract) = identifier_keyword_continuation_contract(parsed) else {
        return;
    };
    let Some(charcode_arg_idx) = parsed
        .iter()
        .position(|(pc, _)| *pc == contract.charcode_pc)
    else {
        return;
    };
    let Some(start_idx) = charcode_arg_idx.checked_sub(3) else {
        return;
    };
    let charcode_prelude_matches = matches!(
        (
            parsed.get(start_idx).map(|(_, op)| op),
            parsed.get(start_idx + 1).map(|(_, op)| op),
            parsed.get(start_idx + 2).map(|(_, op)| op),
            parsed.get(charcode_arg_idx).map(|(_, op)| op),
            parsed.get(charcode_arg_idx + 1).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::LoadLocal(source_slot)),
            Some(ParsedOp::Dup),
            Some(ParsedOp::IcMethodResolve(_)),
            Some(ParsedOp::LoadLocal(cursor_slot)),
            Some(ParsedOp::IcMethodCall(_)),
        ) if *source_slot == contract.source_slot && *cursor_slot == contract.cursor_slot
    );
    if !charcode_prelude_matches {
        return;
    }
    let Some(end_idx) = parsed
        .iter()
        .position(|(pc, _)| *pc == contract.cursor_store_pc)
    else {
        return;
    };
    if start_idx >= end_idx {
        return;
    }
    let replacement_pc = parsed[start_idx].0;
    let rewritten_end_pc = parsed[end_idx].0;
    parsed.splice(
        start_idx..=end_idx,
        [(
            replacement_pc,
            ParsedOp::IdentifierKeywordContinuationProduce {
                source_slot: contract.source_slot,
                token_slot: contract.token_slot,
                p_slot: contract.cursor_slot,
                keyword_count_slot: contract.keyword_count_slot,
                ident_count_slot: contract.ident_count_slot,
                hash_slot: contract.hash_slot,
            },
        )],
    );
    if identifier_keyword_continuation_lowering_trace_enabled() {
        eprintln!(
            "[identifier-keyword-continuation-lowering] rewrote relative_pc_range={}..={} source_slot={} token_slot={} p_slot={} keyword_count_slot={} ident_count_slot={} hash_slot={} execute=true next=prove-node-stdout-parity",
            replacement_pc,
            rewritten_end_pc,
            contract.source_slot,
            contract.token_slot,
            contract.cursor_slot,
            contract.keyword_count_slot,
            contract.ident_count_slot,
            contract.hash_slot
        );
    }
}

pub(super) fn rewrite_numeric_literal_continuation_production(
    parsed: &mut Vec<(usize, ParsedOp)>,
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) {
    if !numeric_literal_continuation_lowering_enabled() {
        return;
    }
    let Some(contract) = numeric_literal_continuation_contract(parsed, locals) else {
        return;
    };
    let Some(charcode_idx) = parsed
        .iter()
        .position(|(pc, _)| *pc == contract.charcode_sites[0])
    else {
        return;
    };
    let Some(start_idx) = charcode_idx.checked_sub(4) else {
        return;
    };
    let charcode_prelude_matches = matches!(
        (
            parsed.get(start_idx).map(|(_, op)| op),
            parsed.get(start_idx + 1).map(|(_, op)| op),
            parsed.get(start_idx + 2).map(|(_, op)| op),
            parsed.get(start_idx + 3).map(|(_, op)| op),
            parsed.get(charcode_idx).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::LoadLocal(source_slot)),
            Some(ParsedOp::Dup),
            Some(ParsedOp::IcMethodResolve(_)),
            Some(ParsedOp::LoadLocal(cursor_slot)),
            Some(ParsedOp::IcMethodCall(_)),
        ) if *source_slot == contract.source_slot && *cursor_slot == contract.cursor_slot
    );
    if !charcode_prelude_matches {
        return;
    }
    let Some(end_idx) = parsed.iter().rposition(|(_, op)| {
        matches!(op, ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) if *slot == contract.cursor_slot)
    }) else {
        return;
    };
    if start_idx >= end_idx {
        return;
    }
    let replacement_pc = parsed[start_idx].0;
    let rewritten_end_pc = parsed[end_idx].0;
    parsed.splice(
        start_idx..=end_idx,
        [(
            replacement_pc,
            ParsedOp::NumericLiteralContinuationProduce {
                source_slot: contract.source_slot,
                p_slot: contract.cursor_slot,
                total_slot: contract.total_slot,
                floats_slot: contract.floats_slot,
                hexes_slot: contract.hexes_slot,
            },
        )],
    );
    if numeric_literal_continuation_lowering_trace_enabled() {
        eprintln!(
            "[numeric-literal-continuation-lowering] rewrote relative_pc_range={}..={} source_slot={} p_slot={} total_slot={} floats_slot={} hexes_slot={} execute=true next=prove-node-stdout-parity",
            replacement_pc,
            rewritten_end_pc,
            contract.source_slot,
            contract.cursor_slot,
            contract.total_slot,
            contract.floats_slot,
            contract.hexes_slot,
        );
    }
}

pub(super) fn rewrite_whitespace_comment_scanner_body_production(
    parsed: &mut Vec<(usize, ParsedOp)>,
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
) {
    if !whitespace_comment_scanner_body_lowering_enabled() {
        return;
    }
    let Some(contract) = whitespace_comment_scanner_contract(parsed, locals) else {
        return;
    };
    let Some(charcode_idx) = parsed
        .iter()
        .position(|(pc, _)| *pc == contract.first_charcode_pc)
    else {
        return;
    };
    let Some(start_idx) = charcode_idx.checked_sub(4) else {
        return;
    };
    let charcode_prelude_matches = matches!(
        (
            parsed.get(start_idx).map(|(_, op)| op),
            parsed.get(start_idx + 1).map(|(_, op)| op),
            parsed.get(start_idx + 2).map(|(_, op)| op),
            parsed.get(start_idx + 3).map(|(_, op)| op),
            parsed.get(charcode_idx).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::LoadLocal(source_slot)),
            Some(ParsedOp::Dup),
            Some(ParsedOp::IcMethodResolve(_)),
            Some(ParsedOp::LoadLocal(cursor_slot)),
            Some(ParsedOp::IcMethodCall(_)),
        ) if *source_slot == contract.source_slot && *cursor_slot == contract.cursor_slot
    );
    if !charcode_prelude_matches {
        return;
    }
    let Some(end_idx) = parsed
        .iter()
        .position(|(pc, _)| *pc == contract.hash_store_pc)
    else {
        return;
    };
    if start_idx >= end_idx {
        return;
    }
    let replacement_pc = parsed[start_idx].0;
    let pop_cleanup_idx = parsed
        .get(end_idx + 1)
        .and_then(|(_, op)| matches!(op, ParsedOp::Pop).then_some(end_idx + 1));
    let splice_end_idx = pop_cleanup_idx.unwrap_or(end_idx);
    let rewritten_end_pc = parsed[splice_end_idx].0;
    parsed.splice(
        start_idx..=splice_end_idx,
        [(
            replacement_pc,
            ParsedOp::WhitespaceCommentScannerBodyProduce {
                source_slot: contract.source_slot,
                p_slot: contract.cursor_slot,
                spaces_slot: contract.spaces_slot,
                comments_slot: contract.comments_slot,
                lines_slot: contract.lines_slot,
                hash_slot: contract.hash_slot,
            },
        )],
    );
    if whitespace_comment_scanner_body_lowering_trace_enabled() {
        eprintln!(
            "[whitespace-comment-scanner-body-lowering] rewrote relative_pc_range={}..={} source_slot={} p_slot={} spaces_slot={} comments_slot={} lines_slot={} hash_slot={} execute=true next=prove-node-stdout-parity",
            replacement_pc,
            rewritten_end_pc,
            contract.source_slot,
            contract.cursor_slot,
            contract.spaces_slot,
            contract.comments_slot,
            contract.lines_slot,
            contract.hash_slot,
        );
    }
}

pub(super) fn report_acorn_micro_charcode_scan_body_probe(
    parsed: &[(usize, ParsedOp)],
    locals: &[rusty_js_bytecode::compiler::LocalDescriptor],
    phase: &str,
) {
    if !super::env_flag_truthy("CRUFT_LEJIT_ACORN_MICRO_CHARCODE_BODY_PROBE") {
        return;
    }
    let charcode_idx = crate::ic_table::lookup_by_key("charCodeAt");
    let charcode_sites = parsed
        .iter()
        .filter(|(_, op)| {
            matches!(
                (charcode_idx, op),
                (Some(idx), ParsedOp::IcMethodCall(candidate)) if idx == *candidate
            )
        })
        .map(|(pc, _)| *pc)
        .collect::<Vec<_>>();
    let math_imul_sites = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::MathImul))
        .map(|(pc, _)| *pc)
        .collect::<Vec<_>>();
    let static_math_imul_sites = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::StaticMathImul))
        .map(|(pc, _)| *pc)
        .collect::<Vec<_>>();
    let math_imul_receiver_sentinel_sites = parsed
        .windows(3)
        .filter_map(|window| match window {
            [(pc, ParsedOp::PushI32(0)), (_, ParsedOp::Dup), (
                _,
                ParsedOp::HostGlobalObjectProp {
                    global_kind: crate::ic_table::HostGlobalObjectKind::Math,
                    ..
                },
            )] => Some(*pc),
            _ => None,
        })
        .collect::<Vec<_>>();
    let word_predicate_sites = parsed
        .iter()
        .filter_map(|(pc, op)| {
            if let ParsedOp::ScannerAsciiWordPredicate {
                tested_slot,
                materialized_slot,
            } = op
            {
                Some((*pc, *tested_slot, *materialized_slot))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    if charcode_sites.is_empty()
        && math_imul_sites.is_empty()
        && static_math_imul_sites.is_empty()
        && word_predicate_sites.is_empty()
    {
        return;
    }
    let bitxor_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::BitXor))
        .count();
    let ushr_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::UShr))
        .count();
    let store_count = parsed
        .iter()
        .filter(|(_, op)| matches!(op, ParsedOp::StoreLocal(_) | ParsedOp::InitLocal(_)))
        .count();
    let postinc_chains = parsed
        .windows(11)
        .filter_map(|window| match window {
            [
                (load_pc, ParsedOp::LoadLocal(src)),
                (_, ParsedOp::ToNumeric),
                (_, ParsedOp::Dup),
                (_, ParsedOp::StoreLocal(tmp_pre)),
                (_, ParsedOp::Inc),
                (_, ParsedOp::StoreLocal(tmp_post)),
                (_, ParsedOp::LoadLocal(tmp_post_load)),
                (_, ParsedOp::StoreLocal(dst)),
                (_, ParsedOp::ResetLocalCellNop),
                (_, ParsedOp::LoadLocal(tmp_pre_load)),
                (_, ParsedOp::Pop),
            ] if tmp_post == tmp_post_load && tmp_pre == tmp_pre_load => Some(format!(
                "{{pc:{load_pc},src:{}:{},dst:{}:{},tmp_pre:{}:{},tmp_post:{tmp_post}:{}}}",
                src,
                super::local_name(locals, *src),
                dst,
                super::local_name(locals, *dst),
                tmp_pre,
                super::local_name(locals, *tmp_pre),
                super::local_name(locals, *tmp_post),
            )),
            _ => None,
        })
        .collect::<Vec<_>>();
    let marker_count_contract = scanner_marker_count_continuation_contract(parsed);
    let identifier_keyword_contract = identifier_keyword_continuation_contract(parsed);
    let identifier_keyword_miss = identifier_keyword_continuation_compact_miss_reason(parsed);
    let numeric_literal_contract = numeric_literal_continuation_contract(parsed, locals);
    let whitespace_comment_contract = whitespace_comment_scanner_contract(parsed, locals);
    let whitespace_comment_contract_miss =
        whitespace_comment_scanner_contract_checked(parsed, locals)
            .err()
            .unwrap_or("matched");
    let focus_pc = word_predicate_sites
        .first()
        .map(|(pc, _, _)| *pc)
        .or_else(|| charcode_sites.first().copied())
        .or_else(|| math_imul_sites.first().copied())
        .unwrap_or(0);
    let focus_idx = parsed
        .iter()
        .position(|(pc, _)| *pc == focus_pc)
        .unwrap_or(0);
    let from = focus_idx.saturating_sub(8);
    let to = (focus_idx + 24).min(parsed.len());
    let window = parsed[from..to]
        .iter()
        .enumerate()
        .map(|(offset, (pc, op))| {
            format!(
                "{}pc={}:{}",
                if from + offset == focus_idx { "*" } else { "" },
                pc,
                super::scanner_codeunit_pair_probe_op_label(*op, locals)
            )
        })
        .collect::<Vec<_>>()
        .join("|");
    eprintln!(
        "[acorn-micro-charcode-body-probe:{phase}] parsed_ops={} charcode_sites={:?} word_predicate_sites={:?} math_imul_sites={:?} static_math_imul_sites={:?} math_imul_receiver_sentinel_sites={:?} bitxor_count={} ushr_count={} store_count={} postinc_chains=[{}] marker_count_contract={:?} identifier_keyword_contract={:?} identifier_keyword_miss={} numeric_literal_contract={:?} whitespace_comment_contract={:?} whitespace_comment_contract_miss={} window={}",
        parsed.len(),
        charcode_sites,
        word_predicate_sites,
        math_imul_sites,
        static_math_imul_sites,
        math_imul_receiver_sentinel_sites,
        bitxor_count,
        ushr_count,
        store_count,
        postinc_chains.join(","),
        marker_count_contract,
        identifier_keyword_contract,
        identifier_keyword_miss,
        numeric_literal_contract,
        whitespace_comment_contract,
        whitespace_comment_contract_miss,
        window
    );
}

pub(super) fn scanner_marker_count_continuation_contract(
    parsed: &[(usize, ParsedOp)],
) -> Option<ScannerMarkerCountContinuationContract> {
    let charcode_idx = crate::ic_table::lookup_by_key("charCodeAt")?;
    let mut idx = 0usize;
    while idx + 15 < parsed.len() {
        let [(_, ParsedOp::LoadLocal(source_slot)), (_, ParsedOp::Dup), (_, ParsedOp::IcMethodResolve(resolve_idx)), (charcode_pc, ParsedOp::LoadLocal(cursor_slot)), (_, ParsedOp::IcMethodCall(call_idx)), (_, ParsedOp::InitLocal(code_slot) | ParsedOp::StoreLocal(code_slot)), (
            predicate_pc,
            ParsedOp::ScannerAsciiWordPredicate {
                tested_slot,
                materialized_slot: word_slot,
            },
        ), (_, ParsedOp::LoadLocal(word_load_slot)), (word_branch_pc, ParsedOp::JumpIfFalse(delimiter_pc))] =
            parsed.get(idx..idx + 9)?
        else {
            idx += 1;
            continue;
        };
        if resolve_idx != call_idx
            || *resolve_idx != charcode_idx
            || tested_slot != code_slot
            || word_load_slot != word_slot
        {
            idx += 1;
            continue;
        }
        let word_arm_start = idx + 9;
        let Some(marker_store_rel) = parsed[word_arm_start..]
            .iter()
            .position(|(_, op)| matches!(op, ParsedOp::StoreLocal(_) | ParsedOp::InitLocal(_)))
        else {
            idx += 1;
            continue;
        };
        let marker_store_idx = word_arm_start + marker_store_rel;
        let (marker_store_pc, token_slot) = match parsed[marker_store_idx].1 {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                (parsed[marker_store_idx].0, slot)
            }
            _ => unreachable!(),
        };
        let pushed_nonempty_marker = parsed[word_arm_start..marker_store_idx]
            .iter()
            .any(|(_, op)| matches!(op, ParsedOp::PushStringConst { len, .. } if *len > 0));
        if !pushed_nonempty_marker {
            idx += 1;
            continue;
        }
        let Some(delimiter_idx) = parsed.iter().position(|(pc, _)| pc == delimiter_pc) else {
            idx += 1;
            continue;
        };
        let mut delimiter_length_pcs = Vec::new();
        let mut count_store = None;
        let mut cursor_store = None;
        let scan_end = (delimiter_idx + 32).min(parsed.len());
        let mut j = delimiter_idx;
        while j < scan_end {
            match parsed[j].1 {
                ParsedOp::LoadLocal(slot) if slot == token_slot => {
                    if matches!(parsed.get(j + 1).map(|(_, op)| op), Some(ParsedOp::IcPropertyGet(idx)) if super::ic_property_get_is(*idx, "length"))
                    {
                        delimiter_length_pcs.push(parsed[j + 1].0);
                    }
                }
                ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                    if count_store.is_none()
                        && j >= 2
                        && matches!(parsed[j - 1].1, ParsedOp::Inc | ParsedOp::IncI64)
                        && matches!(parsed[j - 2].1, ParsedOp::LoadLocal(src) if src == slot)
                    {
                        count_store = Some((parsed[j].0, slot));
                    }
                    if slot == *cursor_slot
                        && j >= 1
                        && (matches!(parsed[j - 1].1, ParsedOp::Inc | ParsedOp::IncI64)
                            || (j >= 2
                                && matches!(parsed[j - 1].1, ParsedOp::ResetLocalCellNop)
                                && matches!(parsed[j - 2].1, ParsedOp::LoadLocal(src) if src == slot)))
                    {
                        cursor_store = Some(parsed[j].0);
                    }
                }
                _ => {}
            }
            j += 1;
        }
        delimiter_length_pcs.sort_unstable();
        delimiter_length_pcs.dedup();
        let Some((count_store_pc, count_slot)) = count_store else {
            idx += 1;
            continue;
        };
        let Some(cursor_store_pc) = cursor_store else {
            idx += 1;
            continue;
        };
        if delimiter_length_pcs.is_empty() {
            idx += 1;
            continue;
        }
        return Some(ScannerMarkerCountContinuationContract {
            source_slot: *source_slot,
            cursor_slot: *cursor_slot,
            code_slot: *code_slot,
            word_slot: *word_slot,
            token_slot,
            count_slot,
            charcode_pc: *charcode_pc,
            predicate_pc: *predicate_pc,
            word_branch_pc: *word_branch_pc,
            marker_store_pc,
            delimiter_length_pcs,
            count_store_pc,
            cursor_store_pc,
        });
    }
    None
}
