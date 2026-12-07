use super::admission_types::{ExprOrigin, MaskedIndexGuardExprSite, Origin, ParsedOp};
use super::numeric_helpers::{finite_integral_f64_to_i64, livein_const_safe_i64};
use super::object_rmw_contracts::{PackedReadAffineIndex, PackedReadIndexMask};
use super::{
    direct_call_leaf_arity, direct_call_result_origin, osr_empty_stack_admission_trace_enabled,
    osr_livein_numeric_const_hint, push_unique_sorted, DirectCallLeaf,
};

pub(super) fn ic_method_result_origin(idx: u8) -> Option<Origin> {
    let entry = crate::ic_table::IC_TABLE.get(idx as usize)?;
    if !matches!(entry.kind, crate::ic_table::IcEntryKind::MethodCall { .. }) {
        return None;
    }
    Some(if matches!(entry.key, "join" | "repeat") {
        Origin::OwnedStringResult
    } else if entry.key == "exec" {
        Origin::IndexedObjectCallee {
            receiver_slot: None,
            index_mask: None,
            index_slot: None,
        }
    } else {
        Origin::Other
    })
}

pub(super) fn host_native_object_prop_origin(
    object_kind: crate::ic_table::HostNativeObjectKind,
    prop_idx: u16,
) -> Origin {
    match object_kind {
        crate::ic_table::HostNativeObjectKind::PathParseResult => Origin::OwnedStringResult,
        _ => Origin::HostNativeObjectProperty {
            object_kind,
            prop_idx,
        },
    }
}

pub(super) fn merge_expr_locals(a: &[u16], b: &[u16]) -> Vec<u16> {
    let mut out = a.to_vec();
    for slot in b {
        push_unique_sorted(&mut out, *slot);
    }
    out
}

pub(super) fn merge_expr_site_indices(a: &[usize], b: &[usize]) -> Vec<usize> {
    let mut out = a.to_vec();
    for site in b {
        if !out.contains(site) {
            out.push(*site);
        }
    }
    out.sort_unstable();
    out
}

pub(super) fn merge_masked_guard_sites(
    a: &[MaskedIndexGuardExprSite],
    b: &[MaskedIndexGuardExprSite],
) -> Vec<MaskedIndexGuardExprSite> {
    let mut out = a.to_vec();
    for site in b {
        if !out
            .iter()
            .any(|existing: &MaskedIndexGuardExprSite| existing.site_index == site.site_index)
        {
            out.push(site.clone());
        }
    }
    out.sort_by_key(|site| site.site_index);
    out
}

pub(super) fn masked_guard_site(
    site_index: usize,
    l: &ExprOrigin,
    r: &ExprOrigin,
) -> MaskedIndexGuardExprSite {
    MaskedIndexGuardExprSite {
        site_index,
        operand_slots: merge_expr_locals(&l.locals, &r.locals),
    }
}

pub(super) fn affine_add(
    base: Option<PackedReadAffineIndex>,
    rhs: Option<i32>,
) -> Option<PackedReadAffineIndex> {
    let base = base?;
    Some(PackedReadAffineIndex {
        slot: base.slot,
        offset: base.offset.checked_add(rhs?)?,
    })
}

pub(super) fn affine_sub(
    base: Option<PackedReadAffineIndex>,
    rhs: Option<i32>,
) -> Option<PackedReadAffineIndex> {
    let base = base?;
    Some(PackedReadAffineIndex {
        slot: base.slot,
        offset: base.offset.checked_sub(rhs?)?,
    })
}

pub(super) fn simulate_expr_stack(out: &[(usize, ParsedOp)]) -> Option<Vec<ExprOrigin>> {
    let mut st: Vec<ExprOrigin> = Vec::new();
    let mut stable_host_global_slots: std::collections::HashMap<
        u16,
        crate::ic_table::HostGlobalObjectKind,
    > = std::collections::HashMap::new();
    let mut stable_host_object_slots: std::collections::HashMap<
        u16,
        crate::ic_table::HostNativeObjectKind,
    > = std::collections::HashMap::new();
    let mut local_expr_provenance: std::collections::HashMap<u16, ExprOrigin> =
        std::collections::HashMap::new();
    for (op_index, (_, op)) in out.iter().enumerate() {
        match op {
            ParsedOp::PushThis => st.push(ExprOrigin {
                origin: Origin::ThisObject,
                locals: Vec::new(),
                integer_rooted: false,
                const_i32: None,
                const_number: None,
                const_string_literal: None,
                safe_i64_guard_op_sites: Vec::new(),
                masked_index_guard_op_sites: Vec::new(),
                bitand_mask: None,
                affine_index: None,
                typed_array_length_receiver_slot: None,
                string_length_receiver_slot: None,
                string_mod_length_index: None,
            }),
            ParsedOp::LoadLocal(s) => {
                if let Some(provenance) = local_expr_provenance.get(s) {
                    let mut expr = provenance.clone();
                    expr.origin = Origin::Local(*s);
                    push_unique_sorted(&mut expr.locals, *s);
                    st.push(expr);
                } else {
                    st.push(ExprOrigin {
                        origin: stable_host_global_slots
                            .get(s)
                            .copied()
                            .map(Origin::HostGlobalObject)
                            .or_else(|| {
                                stable_host_object_slots
                                    .get(s)
                                    .copied()
                                    .map(Origin::HostNativeObject)
                            })
                            .unwrap_or(Origin::Local(*s)),
                        locals: vec![*s],
                        integer_rooted: osr_livein_numeric_const_hint(*s)
                            .and_then(livein_const_safe_i64)
                            .is_some(),
                        const_i32: None,
                        const_number: osr_livein_numeric_const_hint(*s),
                        const_string_literal: None,
                        safe_i64_guard_op_sites: Vec::new(),
                        masked_index_guard_op_sites: Vec::new(),
                        bitand_mask: None,
                        affine_index: Some(PackedReadAffineIndex {
                            slot: *s,
                            offset: 0,
                        }),
                        typed_array_length_receiver_slot: None,
                        string_length_receiver_slot: None,
                        string_mod_length_index: None,
                    });
                }
            }
            ParsedOp::StableCalleePreload { .. }
            | ParsedOp::StableObjectUpvaluePreload { .. }
            | ParsedOp::StableNumericUpvaluePreload { .. }
            | ParsedOp::StableStringUpvaluePreload { .. }
            | ParsedOp::ScannerAsciiWordPredicate { .. }
            | ParsedOp::ScannerAsciiIdentPredicate { .. }
            | ParsedOp::ScannerAsciiIdentifierStartPredicate { .. }
            | ParsedOp::ScannerAsciiLineBreakPredicate { .. }
            | ParsedOp::Site874TokenFinalizationAggregateProduce { .. }
            | ParsedOp::Site874WordRunContinuationProduce { .. }
            | ParsedOp::IdentifierKeywordContinuationProduce { .. }
            | ParsedOp::NumericLiteralContinuationProduce { .. }
            | ParsedOp::WhitespaceCommentScannerBodyProduce { .. } => {}
            ParsedOp::ScannerAsciiWordPredicatePush { .. } => st.push(ExprOrigin::default()),
            ParsedOp::StableStringUpvalueRead { .. } => st.push(ExprOrigin {
                origin: Origin::OwnedStringResult,
                locals: Vec::new(),
                integer_rooted: false,
                const_i32: None,
                const_number: None,
                const_string_literal: None,
                safe_i64_guard_op_sites: Vec::new(),
                masked_index_guard_op_sites: Vec::new(),
                bitand_mask: None,
                affine_index: None,
                typed_array_length_receiver_slot: None,
                string_length_receiver_slot: None,
                string_mod_length_index: None,
            }),
            ParsedOp::ForInKeysObject { .. } => {
                st.push(ExprOrigin {
                    origin: Origin::FreshArrayLiteral,
                    locals: Vec::new(),
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: Vec::new(),
                    masked_index_guard_op_sites: Vec::new(),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::ScannerCharCodeIsDigitPair { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::StableHostGlobalObjectPreload {
                local_slot,
                object_kind,
                ..
            } => {
                stable_host_global_slots.insert(*local_slot, *object_kind);
            }
            ParsedOp::StableHostObjectPreload {
                local_slot,
                object_kind,
                ..
            } => {
                stable_host_object_slots.insert(*local_slot, *object_kind);
            }
            ParsedOp::LoadArg(_)
            | ParsedOp::PendingNumberGlobal
            | ParsedOp::PendingStringGlobal
            | ParsedOp::GlobalThis
            | ParsedOp::StringFromCharCodeReceiver => st.push(ExprOrigin::default()),
            ParsedOp::PushNull => st.push(ExprOrigin {
                origin: Origin::Null,
                ..ExprOrigin::default()
            }),
            ParsedOp::PushUndefined => st.push(ExprOrigin::default()),
            ParsedOp::Void => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::PushConst(n) => st.push(ExprOrigin {
                integer_rooted: finite_integral_f64_to_i64(*n).is_some(),
                const_number: Some(*n),
                ..ExprOrigin::default()
            }),
            ParsedOp::PushStringConst { ptr, len } => st.push(ExprOrigin {
                origin: Origin::OwnedStringResult,
                const_string_literal: Some((op_index, *ptr, *len)),
                ..ExprOrigin::default()
            }),
            ParsedOp::StringCommaIfTruthy { .. } => st.push(ExprOrigin {
                origin: Origin::OwnedStringResult,
                ..ExprOrigin::default()
            }),
            ParsedOp::NewObjectLiteral { .. } => st.push(ExprOrigin {
                origin: Origin::FreshObjectLiteral,
                ..ExprOrigin::default()
            }),
            ParsedOp::NewArrayEmpty | ParsedOp::NewArrayLiteral { .. } => st.push(ExprOrigin {
                origin: Origin::FreshArrayLiteral,
                ..ExprOrigin::default()
            }),
            ParsedOp::PushI32(_) => st.push(ExprOrigin {
                integer_rooted: true,
                const_i32: match op {
                    ParsedOp::PushI32(v) => Some(*v),
                    _ => None,
                },
                const_number: match op {
                    ParsedOp::PushI32(v) => Some(f64::from(*v)),
                    _ => None,
                },
                ..ExprOrigin::default()
            }),
            ParsedOp::PushBooleanLiteral(_) => st.push(ExprOrigin {
                origin: Origin::BooleanLiteral,
                ..ExprOrigin::default()
            }),
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => {
                let value = st.pop()?;
                if value.masked_index_guard_op_sites.is_empty() {
                    local_expr_provenance.remove(slot);
                } else {
                    local_expr_provenance.insert(*slot, value);
                }
            }
            ParsedOp::LocalUpdateNoResult { slot, .. } => {
                local_expr_provenance.remove(slot);
            }
            ParsedOp::TdzSeedLocal(_) => {}
            ParsedOp::StoreScriptGlobalVar { .. } | ParsedOp::InitPropStaticObject { .. } => {
                st.pop()?;
            }
            ParsedOp::Pop | ParsedOp::RequireObjectCoercibleLocal(_) => {
                st.pop()?;
            }
            ParsedOp::ToPropertyKeyLocal(_) => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::Nop
            | ParsedOp::ResetLocalCellNop
            | ParsedOp::ScriptGlobalBindAssign { .. } => {}
            ParsedOp::ToNumeric => {}
            ParsedOp::Dup => {
                let top = st.last().cloned().unwrap_or_default();
                st.push(top);
            }
            ParsedOp::Inc | ParsedOp::Dec | ParsedOp::IncI64 | ParsedOp::DecI64 => {
                let mut v = st.pop()?;
                v.origin = Origin::Other;
                st.push(v);
            }
            ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::UShr
            | ParsedOp::Shl
            | ParsedOp::Shr => {
                let r = st.pop()?;
                let l = st.pop()?;
                let bitand_mask = if matches!(op, ParsedOp::BitAnd) {
                    match (l.const_i32, r.const_i32, l.origin, r.origin) {
                        (Some(mask), _, _, _) if mask >= 0 => Some(PackedReadIndexMask::I32(mask)),
                        (_, Some(mask), _, _) if mask >= 0 => Some(PackedReadIndexMask::I32(mask)),
                        (_, _, _, Origin::Local(slot)) => Some(PackedReadIndexMask::Local(slot)),
                        (_, _, Origin::Local(slot), _) => Some(PackedReadIndexMask::Local(slot)),
                        _ => None,
                    }
                } else {
                    None
                };
                let merged_masked_guard_sites = merge_masked_guard_sites(
                    &l.masked_index_guard_op_sites,
                    &r.masked_index_guard_op_sites,
                );
                let masked_index_guard_op_sites = if matches!(op, ParsedOp::BitXor) {
                    merge_masked_guard_sites(
                        &merged_masked_guard_sites,
                        &[masked_guard_site(op_index, &l, &r)],
                    )
                } else {
                    merged_masked_guard_sites
                };
                st.push(ExprOrigin {
                    origin: Origin::Other,
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: true,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &l.safe_i64_guard_op_sites,
                        &r.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites,
                    bitand_mask,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::BitNot | ParsedOp::Neg | ParsedOp::Not => {
                let v = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::Other,
                    locals: v.locals,
                    integer_rooted: true,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: v.safe_i64_guard_op_sites,
                    masked_index_guard_op_sites: v.masked_index_guard_op_sites,
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::Add
            | ParsedOp::AddConstTernaryI32 { .. }
            | ParsedOp::BitOrConstTernaryI32 { .. }
            | ParsedOp::Sub
            | ParsedOp::AddI64
            | ParsedOp::SubI64 => {
                let r = st.pop()?;
                let l = st.pop()?;
                let add_produces_string = matches!(op, ParsedOp::Add)
                    && (l.origin == Origin::OwnedStringResult
                        || r.origin == Origin::OwnedStringResult);
                let affine_index = match op {
                    ParsedOp::Add | ParsedOp::AddI64 => affine_add(l.affine_index, r.const_i32)
                        .or_else(|| affine_add(r.affine_index, l.const_i32)),
                    ParsedOp::Sub | ParsedOp::SubI64 => affine_sub(l.affine_index, r.const_i32),
                    _ => None,
                };
                let mut safe_i64_guard_op_sites =
                    merge_expr_site_indices(&l.safe_i64_guard_op_sites, &r.safe_i64_guard_op_sites);
                if affine_index.is_some() {
                    safe_i64_guard_op_sites.push(op_index);
                    safe_i64_guard_op_sites.sort_unstable();
                    safe_i64_guard_op_sites.dedup();
                }
                st.push(ExprOrigin {
                    origin: if add_produces_string {
                        Origin::OwnedStringResult
                    } else {
                        Origin::Other
                    },
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: if matches!(op, ParsedOp::BitOrConstTernaryI32 { .. }) {
                        true
                    } else {
                        !add_produces_string && l.integer_rooted && r.integer_rooted
                    },
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites,
                    masked_index_guard_op_sites: {
                        let merged = merge_masked_guard_sites(
                            &l.masked_index_guard_op_sites,
                            &r.masked_index_guard_op_sites,
                        );
                        merge_masked_guard_sites(&merged, &[masked_guard_site(op_index, &l, &r)])
                    },
                    bitand_mask: None,
                    affine_index,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::Mul | ParsedOp::MulI64 => {
                let r = st.pop()?;
                let l = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::Other,
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: l.integer_rooted && r.integer_rooted,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &l.safe_i64_guard_op_sites,
                        &r.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: {
                        let merged = merge_masked_guard_sites(
                            &l.masked_index_guard_op_sites,
                            &r.masked_index_guard_op_sites,
                        );
                        merge_masked_guard_sites(&merged, &[masked_guard_site(op_index, &l, &r)])
                    },
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::Div => {
                let r = st.pop()?;
                let l = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::Other,
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: l.integer_rooted && r.integer_rooted,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &l.safe_i64_guard_op_sites,
                        &r.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: merge_masked_guard_sites(
                        &l.masked_index_guard_op_sites,
                        &r.masked_index_guard_op_sites,
                    ),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::Mod => {
                let r = st.pop()?;
                let l = st.pop()?;
                let mod_index = l.affine_index.and_then(|index| {
                    if index.offset == 0 {
                        r.string_length_receiver_slot
                            .map(|receiver_slot| (index.slot, receiver_slot))
                    } else {
                        None
                    }
                });
                st.push(ExprOrigin {
                    origin: Origin::Other,
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: mod_index.is_some() || (l.integer_rooted && r.integer_rooted),
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &l.safe_i64_guard_op_sites,
                        &r.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: merge_masked_guard_sites(
                        &l.masked_index_guard_op_sites,
                        &r.masked_index_guard_op_sites,
                    ),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: mod_index,
                });
            }
            ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::StringLocalConstStrictEq { .. }
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64 => {
                let r = st.pop()?;
                let l = st.pop()?;
                st.push(ExprOrigin {
                    origin: if matches!(
                        op,
                        ParsedOp::LtI64
                            | ParsedOp::LeI64
                            | ParsedOp::GtI64
                            | ParsedOp::GeI64
                            | ParsedOp::EqI64
                            | ParsedOp::NeI64
                    ) {
                        Origin::StatusI64
                    } else if matches!(op, ParsedOp::StringLocalConstStrictEq { .. }) {
                        Origin::Other
                    } else {
                        Origin::ComparisonResult
                    },
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: l.integer_rooted && r.integer_rooted,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &l.safe_i64_guard_op_sites,
                        &r.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: merge_masked_guard_sites(
                        &l.masked_index_guard_op_sites,
                        &r.masked_index_guard_op_sites,
                    ),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::GetIndexOnObject => {
                let r = st.pop()?;
                let l = st.pop()?;
                let receiver_slot = match l.origin {
                    Origin::Local(slot) => Some(slot),
                    _ => None,
                };
                st.push(ExprOrigin {
                    origin: Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: r.bitand_mask,
                        index_slot: if r.locals.len() == 1 {
                            r.locals.first().copied()
                        } else {
                            None
                        },
                    },
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: l.integer_rooted && r.integer_rooted,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &l.safe_i64_guard_op_sites,
                        &r.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: merge_masked_guard_sites(
                        &l.masked_index_guard_op_sites,
                        &r.masked_index_guard_op_sites,
                    ),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::IcPropertyGet(idx) => {
                let recv = st.pop()?;
                let length_receiver_slot =
                    crate::ic_table::IC_TABLE
                        .get(*idx as usize)
                        .and_then(|entry| {
                            if entry.key == "length"
                                && matches!(entry.kind, crate::ic_table::IcEntryKind::PropertyGet)
                            {
                                match recv.origin {
                                    Origin::Local(slot) => Some(slot),
                                    _ => None,
                                }
                            } else {
                                None
                            }
                        });
                if let Some(slot) = length_receiver_slot {
                    st.push(ExprOrigin {
                        locals: vec![slot],
                        typed_array_length_receiver_slot: Some(slot),
                        string_length_receiver_slot: Some(slot),
                        string_mod_length_index: None,
                        ..ExprOrigin::default()
                    });
                } else {
                    st.push(ExprOrigin::default());
                }
            }
            ParsedOp::StringFromCharCodeCallee => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::PrimitiveNumberMethod { .. } => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::OwnedStringMethod { .. } => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallStringFromCharCode => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallStringCtor => {
                let arg = st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    locals: arg.locals,
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: arg.safe_i64_guard_op_sites,
                    masked_index_guard_op_sites: arg.masked_index_guard_op_sites,
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::PrimitiveNumberToRadixString { .. } => {
                let arg = st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    locals: arg.locals,
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: arg.safe_i64_guard_op_sites,
                    masked_index_guard_op_sites: arg.masked_index_guard_op_sites,
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::CallStringFromCharCodeMethod => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::ToNumberIndexOnObject => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::InOwnedStringKeyOnObject => {
                let r = st.pop()?;
                let l = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::Other,
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &l.safe_i64_guard_op_sites,
                        &r.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: merge_masked_guard_sites(
                        &l.masked_index_guard_op_sites,
                        &r.masked_index_guard_op_sites,
                    ),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::StringConcatOwnedResult { .. }
            | ParsedOp::StringConcatLocalValue { .. }
            | ParsedOp::StringConcatLocalValuePreserveRight { .. }
            | ParsedOp::StringConcatOwnedPair
            | ParsedOp::StringConcatOwnedValue
            | ParsedOp::StringConcatValueOwned
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::PrimitiveStringIndexRead { .. } => {
                let r = st.pop()?;
                let l = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    locals: merge_expr_locals(&l.locals, &r.locals),
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &l.safe_i64_guard_op_sites,
                        &r.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: merge_masked_guard_sites(
                        &l.masked_index_guard_op_sites,
                        &r.masked_index_guard_op_sites,
                    ),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::StringBuilderRowLiteralLocalModLiteralLocal {
                accumulator_slot,
                value_slot,
                ..
            } => {
                let _ = st.pop();
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    locals: merge_expr_locals(&[*accumulator_slot], &[*value_slot]),
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: Vec::new(),
                    masked_index_guard_op_sites: Vec::new(),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::StringAppendPrimitiveCodeUnit { .. }
            | ParsedOp::StringAppendPrimitiveAsciiIdentRun { .. }
            | ParsedOp::StringAppendPrimitiveAsciiNonIdentGt32Run { .. } => {
                let index = st.pop()?;
                let receiver = st.pop()?;
                let left = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    locals: merge_expr_locals(
                        &merge_expr_locals(&left.locals, &receiver.locals),
                        &index.locals,
                    ),
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &merge_expr_site_indices(
                            &left.safe_i64_guard_op_sites,
                            &receiver.safe_i64_guard_op_sites,
                        ),
                        &index.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: merge_masked_guard_sites(
                        &merge_masked_guard_sites(
                            &left.masked_index_guard_op_sites,
                            &receiver.masked_index_guard_op_sites,
                        ),
                        &index.masked_index_guard_op_sites,
                    ),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::StringFnv1aUpdateOwnedValue { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::StringLiteralConcatValue { .. } => {
                let r = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    locals: r.locals,
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: r.safe_i64_guard_op_sites,
                    masked_index_guard_op_sites: r.masked_index_guard_op_sites,
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::ArrayPush1LiteralConcatValue { .. }
            | ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. } => {
                let right = st.pop()?;
                let sentinel = st.pop()?;
                let receiver = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::Other,
                    locals: merge_expr_locals(
                        &merge_expr_locals(&receiver.locals, &sentinel.locals),
                        &right.locals,
                    ),
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: merge_expr_site_indices(
                        &merge_expr_site_indices(
                            &receiver.safe_i64_guard_op_sites,
                            &sentinel.safe_i64_guard_op_sites,
                        ),
                        &right.safe_i64_guard_op_sites,
                    ),
                    masked_index_guard_op_sites: merge_masked_guard_sites(
                        &merge_masked_guard_sites(
                            &receiver.masked_index_guard_op_sites,
                            &sentinel.masked_index_guard_op_sites,
                        ),
                        &right.masked_index_guard_op_sites,
                    ),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::CapturedUpvalueStringAdd { .. } => {
                let left = st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    locals: left.locals,
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: left.safe_i64_guard_op_sites,
                    masked_index_guard_op_sites: left.masked_index_guard_op_sites,
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::CapturedUpvalueCall1 { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueCall1Const { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueCall0 { .. } | ParsedOp::CapturedUpvalueCall0ObjRet { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueStringFromCodePoint { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvaluePredicateCall2 { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueAffineCharCodeStrictEq { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueRangeHelperPredicate { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueAffineHelperConstStrictEq { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueAffineHelperConstStrictNe { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueAffineHelperPredicate { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedCommentDirectiveHelper { .. } => {}
            ParsedOp::GetPropStringOnObject(_) => {
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    locals: Default::default(),
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites: Default::default(),
                    masked_index_guard_op_sites: Default::default(),
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::GetPropOnObject(_)
            | ParsedOp::DeadMethodPlaceholder
            | ParsedOp::GetPropTruthyOnObject(_)
            | ParsedOp::StableHelperObjectPropArg { .. } => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod1ObjBool { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::StatusI64,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::CallObjectMethod1MixedBool { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::StatusI64,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::CallObjectMethod1MixedNumRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod1MixedObjRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::IndexedObjectCallee {
                        receiver_slot: None,
                        index_mask: None,
                        index_slot: None,
                    },
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::CallObjectMethod1MixedString { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::CallObjectMethod1MixedVoid { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::StatusI64,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::CallObjectMethod2MixedBool { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod2MixedObjRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod2MixedVoid { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::StatusI64,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::CallObjectMethod3MixedBool { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod3MixedObjRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod5MixedObjRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod4MixedObjRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMethod2Void { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMapStringKeyIncrement { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMapSubstrKeyIncrement { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMapSubstrKeyIncrementBatch { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::DestructuringIterOpenObj { .. } => {}
            ParsedOp::DestructuringIterClose { .. } => {}

            ParsedOp::RegexpLiteralCreate { .. } => st.push(ExprOrigin::default()),
            ParsedOp::CallObjectMethod4MixedBool { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod4MixedVoid { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod6MixedVoid { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::StableFunctionCall3Mixed { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::StableFunctionCall2Mixed { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod1ObjVoid { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod0Void { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod0ObjRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallObjectMethod0NumRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::ForOfFastNext { .. } => {}
            ParsedOp::CwcStringPropLength(_) | ParsedOp::CwcBooleanPropAsNumber(_) => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::StringPropStrictEq { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::EntryThisStringProp(_) => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::EntryThisStringPropConstStrictEq { .. } => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::ObjectStringPropConstStrictEq { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallDirect2PropPredicate { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::AriaParentPredicateFusion { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::SpectralCallReadMulAccumulate { .. } => {}
            ParsedOp::SetThisPropBoolAndPop { .. } => {}
            ParsedOp::SetPropOnObject(_) => {
                let value = st.pop()?;
                st.pop()?;
                st.push(value);
            }
            ParsedOp::SetIndexOnObject => {
                let value = st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(value);
            }
            ParsedOp::BranchJoinedSetIndexOnObject(_) => {
                let value = st.pop()?;
                st.push(value);
            }
            ParsedOp::IcMethodResolve(_) => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::IcMethodCall(idx) => {
                let arity = match crate::ic_table::IC_TABLE
                    .get(*idx as usize)
                    .map(|entry| entry.kind)
                {
                    Some(crate::ic_table::IcEntryKind::MethodCall { arity }) => usize::from(arity),
                    _ => return None,
                };
                let mut consumed = Vec::with_capacity(arity + 2);
                for _ in 0..(arity + 2) {
                    consumed.push(st.pop()?);
                }
                let mut locals = Vec::new();
                let mut safe_i64_guard_op_sites = Vec::new();
                let mut masked_index_guard_op_sites = Vec::new();
                for expr in consumed.iter().rev() {
                    locals = merge_expr_locals(&locals, &expr.locals);
                    safe_i64_guard_op_sites = merge_expr_site_indices(
                        &safe_i64_guard_op_sites,
                        &expr.safe_i64_guard_op_sites,
                    );
                    masked_index_guard_op_sites = merge_masked_guard_sites(
                        &masked_index_guard_op_sites,
                        &expr.masked_index_guard_op_sites,
                    );
                }
                st.push(ExprOrigin {
                    origin: ic_method_result_origin(*idx).unwrap_or(Origin::Other),
                    locals,
                    integer_rooted: false,
                    const_i32: None,
                    const_number: None,
                    const_string_literal: None,
                    safe_i64_guard_op_sites,
                    masked_index_guard_op_sites,
                    bitand_mask: None,
                    affine_index: None,
                    typed_array_length_receiver_slot: None,
                    string_length_receiver_slot: None,
                    string_mod_length_index: None,
                });
            }
            ParsedOp::HostNativeMethod1ObjRet { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
                let object_kind = match op {
                    ParsedOp::HostNativeMethod1ObjRet { object_kind, .. } => *object_kind,
                    _ => unreachable!(),
                };
                st.push(ExprOrigin {
                    origin: Origin::HostNativeObject(object_kind),
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeMethod2ObjRet { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                let object_kind = match op {
                    ParsedOp::HostNativeMethod2ObjRet { object_kind, .. } => *object_kind,
                    _ => unreachable!(),
                };
                st.push(ExprOrigin {
                    origin: Origin::HostNativeObject(object_kind),
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeMethod0NumRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMethod1NumRet { .. }
            | ParsedOp::HostNativeMethod1ObjNumRet { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMethod2TaggedNumRet { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMethod3TaggedNumRet { .. } => {
                for _ in 0..5 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::ArrayIsArrayStatic => {
                for _ in 0..3 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::MathImul => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    integer_rooted: true,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::MathMax => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::StaticMathImul => {
                for _ in 0..2 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    integer_rooted: true,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeMethod1String { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeMethod1OwnedString { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeMethod2String { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeMethod2StringLen { .. }
            | ParsedOp::HostNativeMethod2StringLenConst { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMethod2StringLenDirect { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeMethod4String { .. } => {
                for _ in 0..6 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostGlobalObject {
                object_kind,
                consumes_receiver,
                ..
            } => {
                if *consumes_receiver {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::HostGlobalObject(*object_kind),
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostGlobalObjectProp {
                global_kind,
                prop_idx,
            } => {
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::HostGlobalObjectProperty {
                        global_kind: *global_kind,
                        prop_idx: *prop_idx,
                    },
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostGlobalInstanceof { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeObjectProp { .. } => {
                st.pop()?;
                let (object_kind, prop_idx) = match op {
                    ParsedOp::HostNativeObjectProp {
                        object_kind,
                        prop_idx,
                    } => (*object_kind, *prop_idx),
                    _ => unreachable!(),
                };
                st.push(ExprOrigin {
                    origin: host_native_object_prop_origin(object_kind, prop_idx),
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeObjectMethod0 { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::HostNativeObjectMethod1String { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::OwnedStringResult,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeConstructor0ObjRet { object_kind, .. } => {
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::HostNativeObject(*object_kind),
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeConstructor1ObjRet { object_kind, .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::HostNativeObject(*object_kind),
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::StableConstructor0ObjRet { .. } => {
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::StableConstructedObject,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::StableConstructor1ObjRet { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin {
                    origin: Origin::StableConstructedObject,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::StableConstructor2NumNumObjRet { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::StableConstructedObject,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::StableConstructor3ObjNumNumObjRet { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::StableConstructedObject,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::StableConstructor4ObjMixedNumNumObjRet { .. } => {
                for _ in 0..5 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::StableConstructedObject,
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet { object_kind, .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: Origin::HostNativeObject(*object_kind),
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::GetIndexStableSymbolObject { .. } => {
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::InitIndex { .. } => {
                st.pop()?;
            }
            ParsedOp::CallDirect { arity, .. } => {
                for _ in 0..usize::from(*arity) {
                    st.pop()?;
                }
                st.pop()?;
                let ParsedOp::CallDirect { arity, callee_slot } = op else {
                    unreachable!();
                };
                st.push(ExprOrigin {
                    origin: direct_call_result_origin(*callee_slot, *arity),
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::CallDirect0ValueStoreDead { .. } => {
                st.pop()?;
                st.pop()?;
            }
            ParsedOp::CapturedUpvalueCall0ValueStoreDead { .. } => {}
            ParsedOp::CapturedUpvalueCall0PopTokenReturn { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CapturedUpvalueCall1BoolValueStoreKeep { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallDirect1ValueStoreDead { .. } => {
                for _ in 0..2 {
                    st.pop()?;
                }
            }
            ParsedOp::CallDirect2ValueStoreDead { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
            }
            ParsedOp::CallDirect3ValueStoreDead { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
            }
            ParsedOp::CallDirect3NumRetStoreLocalDead { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
            }
            ParsedOp::CallDirect4ValueStoreDead { .. } => {
                for _ in 0..5 {
                    st.pop()?;
                }
            }
            ParsedOp::CapturedUpvalueNot { .. } => st.push(ExprOrigin::default()),
            ParsedOp::CapturedUpvalueCopyDead { .. } => {}
            ParsedOp::CapturedUpvalueGe { .. } => st.push(ExprOrigin::default()),
            ParsedOp::CapturedUpvalueLt { .. } => st.push(ExprOrigin::default()),
            ParsedOp::LocalCapturedUpvalueLt { .. }
            | ParsedOp::LocalCapturedUpvalueScaledLt { .. } => st.push(ExprOrigin::default()),
            ParsedOp::CapturedUpvalueConstStrictEq { .. }
            | ParsedOp::CapturedUpvalueStringConstStrictEq { .. } => st.push(ExprOrigin::default()),
            ParsedOp::CapturedUpvalueBitmaskTruthy { .. } => st.push(ExprOrigin::default()),
            ParsedOp::CapturedUpvalueNumericTruthyBitmaskKeepChain { .. } => {
                st.push(ExprOrigin::default())
            }
            ParsedOp::CapturedUpvalueBitOrStoreDead { .. } => {}
            ParsedOp::CapturedUpvalueAddStoreDead { .. } => {}
            ParsedOp::CapturedUpvaluePostIncStoreDead { .. } => {}
            ParsedOp::CapturedUpvalueBool { .. } => st.push(ExprOrigin::default()),
            ParsedOp::ValueStoreDead { .. } => {
                st.pop()?;
                st.pop()?;
            }
            ParsedOp::ValueStoreKeep { .. } => {
                st.pop()?;
            }
            ParsedOp::CallIndexedDirect1
            | ParsedOp::CallIndexedDirectLeaf1 { .. }
            | ParsedOp::CallIndexedDirectLeafSwitch1 { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallDirectLeaf { leaf, .. } => {
                for _ in 0..=direct_call_leaf_arity(*leaf) {
                    st.pop()?;
                }
                st.push(ExprOrigin {
                    origin: if *leaf == DirectCallLeaf::StringFromCodePoint {
                        Origin::OwnedStringResult
                    } else {
                        Origin::Other
                    },
                    ..ExprOrigin::default()
                });
            }
            ParsedOp::FunctionCallMethod { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::RegexpMatchMethod { .. } => {
                for _ in 0..3 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::RegexpMatchLengthAdd { .. }
            | ParsedOp::RegexpLiteralMatchLengthAdd { .. } => st.push(ExprOrigin::default()),
            ParsedOp::FunctionCallDirectLeaf { .. } => {
                for _ in 0..4 {
                    st.pop()?;
                }
                st.push(ExprOrigin::default());
            }
            ParsedOp::FunctionCallIgnoredThisArgUpvalue { .. } => {
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallDirectLeafConstI32 { .. } => {
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallDirectLeaf2 { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallDirectLeaf2ConstI32 { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::CallDirectLeaf3 { .. } => {
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.pop()?;
                st.push(ExprOrigin::default());
            }
            ParsedOp::Jump(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfFalseKeep(_)
            | ParsedOp::JumpIfTrueKeep(_)
            | ParsedOp::ColdDynamicMethodCallBranchDeopt { .. }
            | ParsedOp::ColdThrowDeopt { .. }
            | ParsedOp::ThrowValue
            | ParsedOp::ScannerPredicateEnvelope { .. }
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => {
                st.clear();
            }
        }
    }
    Some(st)
}

pub(super) fn simulate_block_stack_with_initial(
    out: &[(usize, ParsedOp)],
    initial_stack: &[Origin],
) -> Option<Vec<Origin>> {
    let mut st = initial_stack.to_vec();
    let mut stable_host_global_slots: std::collections::HashMap<
        u16,
        crate::ic_table::HostGlobalObjectKind,
    > = std::collections::HashMap::new();
    let mut stable_host_object_slots: std::collections::HashMap<
        u16,
        crate::ic_table::HostNativeObjectKind,
    > = std::collections::HashMap::new();
    let mut local_host_native_object_origins: std::collections::HashMap<
        u16,
        crate::ic_table::HostNativeObjectKind,
    > = std::collections::HashMap::new();
    let mut local_aliases: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
    let mut local_fresh_object_literals: std::collections::HashSet<u16> =
        std::collections::HashSet::new();
    for (pc, op) in out {
        if matches!(op, ParsedOp::Add) && st.len() >= 2 {
            let right = st.pop()?;
            let left = st.pop()?;
            st.push(
                if left == Origin::OwnedStringResult || right == Origin::OwnedStringResult {
                    Origin::OwnedStringResult
                } else {
                    Origin::Other
                },
            );
            continue;
        }

        let (pops, push): (usize, Option<Origin>) = match op {
            ParsedOp::LoadLocal(s) => (
                0,
                Some(
                    stable_host_global_slots
                        .get(s)
                        .copied()
                        .map(Origin::HostGlobalObject)
                        .or_else(|| {
                            stable_host_object_slots
                                .get(s)
                                .copied()
                                .map(Origin::HostNativeObject)
                        })
                        .or_else(|| {
                            local_host_native_object_origins
                                .get(s)
                                .copied()
                                .map(Origin::HostNativeObject)
                        })
                        .or_else(|| {
                            local_fresh_object_literals
                                .contains(s)
                                .then_some(Origin::FreshObjectLiteral)
                        })
                        .unwrap_or_else(|| {
                            local_aliases
                                .get(s)
                                .copied()
                                .map(Origin::Local)
                                .unwrap_or(Origin::Local(*s))
                        }),
                ),
            ),
            ParsedOp::LoadArg(_)
            | ParsedOp::PushI32(_)
            | ParsedOp::PushConst(_)
            | ParsedOp::PushUndefined => (0, Some(Origin::Other)),
            ParsedOp::PushBooleanLiteral(_) => (0, Some(Origin::BooleanLiteral)),
            ParsedOp::PushThis => (0, Some(Origin::ThisObject)),
            ParsedOp::PushNull => (0, Some(Origin::Null)),
            ParsedOp::PushStringConst { .. } | ParsedOp::StringCommaIfTruthy { .. } => {
                (0, Some(Origin::OwnedStringResult))
            }
            ParsedOp::GetPropStringOnObject(_) => (1, Some(Origin::OwnedStringResult)),
            ParsedOp::EntryThisStringProp(_) => (1, Some(Origin::Other)),
            ParsedOp::EntryThisStringPropConstStrictEq { .. } => (1, Some(Origin::Other)),
            ParsedOp::ObjectStringPropConstStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::GlobalThis => (0, Some(Origin::GlobalThis)),
            ParsedOp::PendingStringGlobal => (0, Some(Origin::PendingStringGlobal)),
            ParsedOp::PendingNumberGlobal => (
                0,
                Some(Origin::HostGlobalObject(
                    crate::ic_table::HostGlobalObjectKind::Number,
                )),
            ),
            ParsedOp::HostGlobalObject {
                object_kind,
                consumes_receiver,
                ..
            } => (
                usize::from(*consumes_receiver),
                Some(Origin::HostGlobalObject(*object_kind)),
            ),
            ParsedOp::HostGlobalObjectProp {
                global_kind,
                prop_idx,
            } => (
                1,
                Some(Origin::HostGlobalObjectProperty {
                    global_kind: *global_kind,
                    prop_idx: *prop_idx,
                }),
            ),
            ParsedOp::HostGlobalInstanceof { .. } => (2, Some(Origin::Other)),
            ParsedOp::ToNumberIndexOnObject => (3, Some(Origin::Other)),
            ParsedOp::StringFromCharCodeReceiver => (0, Some(Origin::Other)),
            ParsedOp::StringFromCharCodeCallee => (0, Some(Origin::StringFromCharCodeCallee)),
            ParsedOp::PrimitiveNumberMethod { prop_idx } => (
                1,
                Some(Origin::PrimitiveNumberMethod {
                    prop_idx: *prop_idx,
                }),
            ),
            ParsedOp::OwnedStringMethod { prop_idx } => (
                1,
                Some(Origin::OwnedStringMethod {
                    prop_idx: *prop_idx,
                }),
            ),
            ParsedOp::CallStringFromCharCode | ParsedOp::CallStringCtor => {
                (2, Some(Origin::OwnedStringResult))
            }
            ParsedOp::PrimitiveNumberToRadixString { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::CallStringFromCharCodeMethod => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::StringBuilderRowLiteralLocalModLiteralLocal { .. } => {
                (1, Some(Origin::OwnedStringResult))
            }
            ParsedOp::StringAppendPrimitiveCodeUnit { .. }
            | ParsedOp::StringAppendPrimitiveAsciiIdentRun { .. }
            | ParsedOp::StringAppendPrimitiveAsciiNonIdentGt32Run { .. } => {
                (3, Some(Origin::OwnedStringResult))
            }
            ParsedOp::StringFnv1aUpdateOwnedValue { .. } => (2, Some(Origin::Other)),
            ParsedOp::NewObjectLiteral { .. } => (0, Some(Origin::FreshObjectLiteral)),
            ParsedOp::NewArrayEmpty | ParsedOp::NewArrayLiteral { .. } => {
                (0, Some(Origin::FreshArrayLiteral))
            }
            ParsedOp::ForInKeysObject { .. } => (0, Some(Origin::FreshArrayLiteral)),
            ParsedOp::InitPropStaticObject { .. } => (1, None),
            ParsedOp::InitIndex { .. } => (1, None),
            ParsedOp::StableCalleePreload { .. }
            | ParsedOp::StableObjectUpvaluePreload { .. }
            | ParsedOp::StableNumericUpvaluePreload { .. }
            | ParsedOp::StableStringUpvaluePreload { .. }
            | ParsedOp::ScannerAsciiWordPredicate { .. }
            | ParsedOp::ScannerAsciiIdentPredicate { .. }
            | ParsedOp::ScannerAsciiIdentifierStartPredicate { .. }
            | ParsedOp::ScannerAsciiLineBreakPredicate { .. }
            | ParsedOp::Site874TokenFinalizationAggregateProduce { .. }
            | ParsedOp::Site874WordRunContinuationProduce { .. }
            | ParsedOp::IdentifierKeywordContinuationProduce { .. }
            | ParsedOp::NumericLiteralContinuationProduce { .. }
            | ParsedOp::WhitespaceCommentScannerBodyProduce { .. } => (0, None),
            ParsedOp::ScannerAsciiWordPredicatePush { .. } => (0, Some(Origin::Other)),
            ParsedOp::StableStringUpvalueRead { .. } => (0, Some(Origin::OwnedStringResult)),
            ParsedOp::StableHostGlobalObjectPreload {
                local_slot,
                object_kind,
                ..
            } => {
                stable_host_global_slots.insert(*local_slot, *object_kind);
                (0, None)
            }
            ParsedOp::StableHostObjectPreload {
                local_slot,
                object_kind,
                ..
            } => {
                stable_host_object_slots.insert(*local_slot, *object_kind);
                (0, None)
            }
            ParsedOp::StoreLocal(_)
            | ParsedOp::InitLocal(_)
            | ParsedOp::StoreScriptGlobalVar { .. } => (1, None),

            ParsedOp::LocalUpdateNoResult { .. } => (0, None),
            ParsedOp::TdzSeedLocal(_) => (0, None),
            ParsedOp::Pop | ParsedOp::RequireObjectCoercibleLocal(_) => (1, None),
            ParsedOp::ToPropertyKeyLocal(_) => (1, Some(Origin::Other)),
            ParsedOp::Nop
            | ParsedOp::ResetLocalCellNop
            | ParsedOp::ScriptGlobalBindAssign { .. } => (0, None),
            ParsedOp::ToNumeric => (0, None),
            ParsedOp::Void => (1, Some(Origin::Other)),

            ParsedOp::Inc
            | ParsedOp::Dec
            | ParsedOp::IncI64
            | ParsedOp::DecI64
            | ParsedOp::BitNot
            | ParsedOp::Neg
            | ParsedOp::Not
            | ParsedOp::IcPropertyGet(_)
            | ParsedOp::CwcStringPropLength(_)
            | ParsedOp::CwcBooleanPropAsNumber(_) => (1, Some(Origin::Other)),
            ParsedOp::StringPropStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::CallObjectMethod1ObjBool { .. } => (3, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod1MixedBool { .. } => (3, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod1MixedNumRet { .. } => (3, Some(Origin::Other)),
            ParsedOp::CallObjectMethod1MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(3)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    3,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod1MixedString { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::CallObjectMethod1MixedVoid { .. } => (3, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod2MixedBool { .. } => (4, Some(Origin::Other)),
            ParsedOp::CallObjectMethod2MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(4)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    4,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod2MixedVoid { .. } => (4, Some(Origin::StatusI64)),
            ParsedOp::HostNativeMethod2Void { .. } => (4, Some(Origin::StatusI64)),
            ParsedOp::HostNativeMapStringKeyIncrement { .. } => (0, Some(Origin::StatusI64)),
            ParsedOp::HostNativeMapSubstrKeyIncrement { .. } => (2, Some(Origin::StatusI64)),
            ParsedOp::HostNativeMapSubstrKeyIncrementBatch { .. } => (2, Some(Origin::StatusI64)),
            ParsedOp::DestructuringIterOpenObj { .. } => (0, None),
            ParsedOp::DestructuringIterClose { .. } => (0, None),
            ParsedOp::RegexpLiteralCreate { .. } => (0, Some(Origin::Other)),
            ParsedOp::CallObjectMethod3MixedBool { .. } => (5, Some(Origin::Other)),
            ParsedOp::CallObjectMethod3MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(5)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    5,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod5MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(7)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    7,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod4MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(6)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    6,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod4MixedBool { .. } => (6, Some(Origin::Other)),
            ParsedOp::CallObjectMethod4MixedVoid { .. } => (6, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod6MixedVoid { .. } => (8, Some(Origin::StatusI64)),
            ParsedOp::StableFunctionCall3Mixed { .. } => (5, Some(Origin::Other)),
            ParsedOp::StableFunctionCall2Mixed { .. } => (4, Some(Origin::Other)),
            ParsedOp::CallObjectMethod1ObjVoid { .. } => (3, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod0Void { .. } => (2, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod0ObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(2)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    2,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod0NumRet { .. } => (2, Some(Origin::Other)),
            ParsedOp::GetPropOnObject(prop_idx)
            | ParsedOp::GetPropTruthyOnObject(prop_idx)
            | ParsedOp::StableHelperObjectPropArg { prop_idx } => {
                let receiver = st.last().copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                let origin = match receiver {
                    Some(Origin::ThisObject) => Origin::ThisObjectProperty {
                        prop_idx: *prop_idx,
                    },
                    _ => Origin::ObjectProperty {
                        receiver_slot,
                        prop_idx: *prop_idx,
                    },
                };
                (1, Some(origin))
            }
            ParsedOp::DeadMethodPlaceholder => (1, Some(Origin::Other)),
            ParsedOp::StringConcatOwnedResult { .. }
            | ParsedOp::StringConcatLocalValue { .. }
            | ParsedOp::StringConcatLocalValuePreserveRight { .. }
            | ParsedOp::StringConcatOwnedPair
            | ParsedOp::StringConcatOwnedValue
            | ParsedOp::StringConcatValueOwned
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::PrimitiveStringIndexRead { .. } => (2, Some(Origin::OwnedStringResult)),
            ParsedOp::InOwnedStringKeyOnObject => (2, Some(Origin::Other)),
            ParsedOp::StringLiteralConcatValue { .. } => (1, Some(Origin::OwnedStringResult)),
            ParsedOp::ArrayPush1LiteralConcatValue { .. }
            | ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. } => (3, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueStringAdd { .. } => (1, Some(Origin::OwnedStringResult)),

            ParsedOp::Add
            | ParsedOp::AddConstTernaryI32 { .. }
            | ParsedOp::BitOrConstTernaryI32 { .. }
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::UShr
            | ParsedOp::Shl
            | ParsedOp::Shr
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::StringLocalConstStrictEq { .. }
            | ParsedOp::AddI64
            | ParsedOp::SubI64
            | ParsedOp::MulI64
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64 => (2, Some(Origin::Other)),
            ParsedOp::GetIndexOnObject => {
                let receiver = st.get(st.len().saturating_sub(2)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    2,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::GetIndexStableSymbolObject { .. } => {
                (1, Some(Origin::StableSymbolIndexedObject))
            }

            ParsedOp::SetThisPropBoolAndPop { .. } => (0, None),
            ParsedOp::SetPropOnObject(_) => (2, Some(Origin::Other)),
            ParsedOp::SetIndexOnObject => {
                let value_origin = st.last().copied().unwrap_or(Origin::Other);
                (3, Some(value_origin))
            }
            ParsedOp::BranchJoinedSetIndexOnObject(_) => (1, Some(Origin::Other)),
            ParsedOp::CallIndexedDirect1
            | ParsedOp::CallIndexedDirectLeaf1 { .. }
            | ParsedOp::CallIndexedDirectLeafSwitch1 { .. } => (3, Some(Origin::Other)),
            ParsedOp::CallDirect { arity, callee_slot } => (
                usize::from(*arity) + 1,
                Some(direct_call_result_origin(*callee_slot, *arity)),
            ),
            ParsedOp::CapturedUpvalueCall1 { .. }
            | ParsedOp::CapturedUpvalueCall1Const { .. }
            | ParsedOp::CapturedUpvalueCall0 { .. }
            | ParsedOp::CapturedUpvalueCall0ObjRet { .. }
            | ParsedOp::CapturedUpvalueStringFromCodePoint { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvaluePredicateCall2 { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueAffineCharCodeStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueRangeHelperPredicate { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueAffineHelperConstStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueAffineHelperConstStrictNe { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueAffineHelperPredicate { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedCommentDirectiveHelper { .. } => (0, None),
            ParsedOp::CallDirect0ValueStoreDead { .. } => (2, None),
            ParsedOp::CapturedUpvalueCall0ValueStoreDead { .. } => (0, None),
            ParsedOp::CapturedUpvalueCall0PopTokenReturn { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueCall1BoolValueStoreKeep { .. } => (0, Some(Origin::Other)),
            ParsedOp::CallDirect1ValueStoreDead { .. } => (2, None),
            ParsedOp::CallDirect2ValueStoreDead { .. } => (3, None),
            ParsedOp::CallDirect3ValueStoreDead { .. } => (4, None),
            ParsedOp::CallDirect3NumRetStoreLocalDead { .. } => (4, None),
            ParsedOp::CallDirect4ValueStoreDead { .. } => (5, None),
            ParsedOp::CapturedUpvalueNot { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueCopyDead { .. } => (0, None),
            ParsedOp::CapturedUpvalueGe { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueLt { .. } => (0, Some(Origin::Other)),
            ParsedOp::LocalCapturedUpvalueLt { .. }
            | ParsedOp::LocalCapturedUpvalueScaledLt { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueConstStrictEq { .. }
            | ParsedOp::CapturedUpvalueStringConstStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueBitmaskTruthy { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueNumericTruthyBitmaskKeepChain { .. } => {
                (0, Some(Origin::Other))
            }
            ParsedOp::CapturedUpvalueBitOrStoreDead { .. } => (0, None),
            ParsedOp::CapturedUpvalueAddStoreDead { .. } => (0, None),
            ParsedOp::CapturedUpvaluePostIncStoreDead { .. } => (0, None),
            ParsedOp::CapturedUpvalueBool { .. } => (0, Some(Origin::Other)),
            ParsedOp::ValueStoreDead { .. } => (2, None),
            ParsedOp::ValueStoreKeep { .. } => (1, None),
            ParsedOp::CallDirect2PropPredicate { .. } => (0, Some(Origin::Other)),
            ParsedOp::AriaParentPredicateFusion { .. } => (0, Some(Origin::Other)),
            ParsedOp::SpectralCallReadMulAccumulate { .. } => (0, None),
            ParsedOp::CallDirectLeaf { leaf, .. } => (
                usize::from(direct_call_leaf_arity(*leaf)) + 1,
                Some(if *leaf == DirectCallLeaf::StringFromCodePoint {
                    Origin::OwnedStringResult
                } else {
                    Origin::Other
                }),
            ),
            ParsedOp::FunctionCallMethod { .. } => (4, Some(Origin::Other)),
            ParsedOp::RegexpMatchMethod { .. } => (3, Some(Origin::Other)),
            ParsedOp::RegexpMatchLengthAdd { .. } => (0, Some(Origin::Other)),
            ParsedOp::RegexpLiteralMatchLengthAdd { .. } => (1, Some(Origin::Other)),
            ParsedOp::FunctionCallDirectLeaf { .. } => (4, Some(Origin::Other)),
            ParsedOp::FunctionCallIgnoredThisArgUpvalue { .. } => (0, Some(Origin::Other)),
            ParsedOp::CallDirectLeafConstI32 { .. } => (2, Some(Origin::Other)),
            ParsedOp::CallDirectLeaf2 { .. } => (3, Some(Origin::Other)),
            ParsedOp::CallDirectLeaf2ConstI32 { .. } => (3, Some(Origin::Other)),
            ParsedOp::CallDirectLeaf3 { .. } => (4, Some(Origin::Other)),
            ParsedOp::ScannerCharCodeIsDigitPair { .. } => (3, Some(Origin::Other)),
            ParsedOp::IcMethodResolve(_) => (1, Some(Origin::Other)),
            ParsedOp::IcMethodCall(idx) => {
                let arity = match crate::ic_table::IC_TABLE
                    .get(*idx as usize)
                    .map(|entry| entry.kind)
                {
                    Some(crate::ic_table::IcEntryKind::MethodCall { arity }) => usize::from(arity),
                    _ => return None,
                };
                (
                    arity + 2,
                    Some(ic_method_result_origin(*idx).unwrap_or(Origin::Other)),
                )
            }
            ParsedOp::HostNativeMethod1ObjRet { object_kind, .. } => {
                (3, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::HostNativeMethod2ObjRet { object_kind, .. } => {
                (4, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::HostNativeMethod0NumRet { .. } => (2, Some(Origin::Other)),
            ParsedOp::HostNativeMethod1NumRet { .. }
            | ParsedOp::HostNativeMethod1ObjNumRet { .. } => (3, Some(Origin::Other)),
            ParsedOp::HostNativeMethod2TaggedNumRet { .. } => (4, Some(Origin::Other)),
            ParsedOp::HostNativeMethod3TaggedNumRet { .. } => (5, Some(Origin::Other)),
            ParsedOp::ArrayIsArrayStatic => (3, Some(Origin::Other)),
            ParsedOp::MathImul | ParsedOp::MathMax => (4, Some(Origin::Other)),
            ParsedOp::StaticMathImul => (2, Some(Origin::Other)),
            ParsedOp::HostNativeMethod1String { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeMethod1OwnedString { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeMethod2String { .. } => (4, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeMethod2StringLen { .. }
            | ParsedOp::HostNativeMethod2StringLenConst { .. } => (4, Some(Origin::Other)),
            ParsedOp::HostNativeMethod2StringLenDirect { .. } => (4, Some(Origin::Other)),
            ParsedOp::HostNativeMethod4String { .. } => (6, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeObjectProp {
                object_kind,
                prop_idx,
            } => (
                1,
                Some(host_native_object_prop_origin(*object_kind, *prop_idx)),
            ),
            ParsedOp::HostNativeObjectMethod0 { .. } => (2, Some(Origin::Other)),
            ParsedOp::HostNativeObjectMethod1String { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeConstructor0ObjRet { object_kind, .. } => {
                (1, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::HostNativeConstructor1ObjRet { object_kind, .. } => {
                (2, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::StableConstructor0ObjRet { .. } => (1, Some(Origin::StableConstructedObject)),
            ParsedOp::StableConstructor1ObjRet { .. } => (2, Some(Origin::StableConstructedObject)),
            ParsedOp::StableConstructor2NumNumObjRet { .. } => {
                (3, Some(Origin::StableConstructedObject))
            }
            ParsedOp::StableConstructor3ObjNumNumObjRet { .. } => {
                (4, Some(Origin::StableConstructedObject))
            }
            ParsedOp::StableConstructor4ObjMixedNumNumObjRet { .. } => {
                (5, Some(Origin::StableConstructedObject))
            }
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet { object_kind, .. } => {
                (4, Some(Origin::HostNativeObject(*object_kind)))
            }

            ParsedOp::Dup => {
                let top = st.last().copied().unwrap_or(Origin::Other);
                (0, Some(top))
            }

            ParsedOp::JumpIfFalseKeep(_) | ParsedOp::JumpIfTrueKeep(_) => (0, None),

            ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::ColdDynamicMethodCallBranchDeopt { .. } => (1, None),
            ParsedOp::Jump(_)
            | ParsedOp::ForOfFastNext { .. }
            | ParsedOp::ColdThrowDeopt { .. }
            | ParsedOp::ThrowValue
            | ParsedOp::ScannerPredicateEnvelope { .. }
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => {
                st.clear();
                continue;
            }
        };
        if st.len() < pops {
            if osr_empty_stack_admission_trace_enabled() {
                let recent_ops = out
                    .iter()
                    .rev()
                    .take(10)
                    .map(|(pc, op)| format!("{pc}:{op:?}"))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>();
                eprintln!(
                    "[osr-empty-stack-admission] underflow pc={} op={:?} stack_len={} required_pops={} parsed_len={} recent_ops={recent_ops:?} action=refuse next=P-WEBTOOLING-ACORN-MICRO-WHITESPACE-COMMENT-OSR-ENTRY-SELECTION-EMPTY-STACK-2026-09-10",
                    pc,
                    op,
                    st.len(),
                    pops,
                    out.len()
                );
            }
            return None;
        }
        if let ParsedOp::StoreLocal(dst) | ParsedOp::InitLocal(dst) = op {
            match st.last().copied() {
                Some(Origin::HostNativeObject(object_kind)) => {
                    local_host_native_object_origins.insert(*dst, object_kind);
                    local_aliases.remove(dst);
                    local_fresh_object_literals.remove(dst);
                }
                Some(Origin::FreshObjectLiteral) => {
                    local_fresh_object_literals.insert(*dst);
                    local_aliases.remove(dst);
                    local_host_native_object_origins.remove(dst);
                }
                Some(Origin::Local(src)) => {
                    local_aliases.insert(*dst, src);
                    local_host_native_object_origins.remove(dst);
                    local_fresh_object_literals.remove(dst);
                }
                Some(Origin::ThisObject) => {
                    local_aliases.insert(*dst, 0);
                    local_host_native_object_origins.remove(dst);
                    local_fresh_object_literals.remove(dst);
                }
                _ => {
                    local_aliases.remove(dst);
                    local_host_native_object_origins.remove(dst);
                    local_fresh_object_literals.remove(dst);
                }
            }
        }
        st.truncate(st.len() - pops);
        if let Some(o) = push {
            st.push(o);
        }
    }
    Some(st)
}

pub(super) fn simulate_block_stack(out: &[(usize, ParsedOp)]) -> Option<Vec<Origin>> {
    simulate_block_stack_with_initial(out, &[])
}

pub(super) fn simulate_current_block_stack_suffix(
    out: &[(usize, ParsedOp)],
) -> Option<Vec<Origin>> {
    let start = out
        .iter()
        .rposition(|(_, op)| {
            matches!(
                op,
                ParsedOp::Jump(_)
                    | ParsedOp::JumpIfTrue(_)
                    | ParsedOp::JumpIfFalse(_)
                    | ParsedOp::ScannerPredicateEnvelope { .. }
                    | ParsedOp::Return
                    | ParsedOp::ReturnUndef
            )
        })
        .map(|idx| idx + 1)
        .unwrap_or(0);
    simulate_block_stack(&out[start..]).or_else(|| {
        out[start..]
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(offset, (_, op))| {
                matches!(
                    op,
                    ParsedOp::Pop
                        | ParsedOp::RequireObjectCoercibleLocal(_)
                        | ParsedOp::JumpIfFalseKeep(_)
                        | ParsedOp::JumpIfTrueKeep(_)
                )
                .then_some(start + offset + 1)
            })
            .find_map(|retry_start| simulate_block_stack(&out[retry_start..]))
    })
}

pub(super) fn simulate_array_method_stack(out: &[(usize, ParsedOp)]) -> Option<Vec<Origin>> {
    let mut st: Vec<Origin> = Vec::new();
    let mut local_value_origins: std::collections::HashMap<u16, Origin> =
        std::collections::HashMap::new();
    let mut stable_host_global_slots: std::collections::HashMap<
        u16,
        crate::ic_table::HostGlobalObjectKind,
    > = std::collections::HashMap::new();
    let mut stable_host_object_slots: std::collections::HashMap<
        u16,
        crate::ic_table::HostNativeObjectKind,
    > = std::collections::HashMap::new();
    for (_, op) in out {
        if matches!(op, ParsedOp::IcMethodResolve(_)) {
            let receiver = st.pop()?;
            st.push(receiver);
            continue;
        }
        let (pops, push): (usize, Option<Origin>) = match op {
            ParsedOp::LoadLocal(s) => (
                0,
                Some(
                    stable_host_global_slots
                        .get(s)
                        .copied()
                        .map(Origin::HostGlobalObject)
                        .or_else(|| {
                            stable_host_object_slots
                                .get(s)
                                .copied()
                                .map(Origin::HostNativeObject)
                        })
                        .or_else(|| local_value_origins.get(s).copied())
                        .unwrap_or(Origin::Local(*s)),
                ),
            ),
            ParsedOp::LoadArg(_)
            | ParsedOp::PushI32(_)
            | ParsedOp::PushBooleanLiteral(_)
            | ParsedOp::PushConst(_)
            | ParsedOp::PushUndefined
            | ParsedOp::ScannerAsciiWordPredicatePush { .. } => (0, Some(Origin::Other)),
            ParsedOp::PushThis => (0, Some(Origin::ThisObject)),
            ParsedOp::PushNull => (0, Some(Origin::Null)),
            ParsedOp::PushStringConst { .. } | ParsedOp::StringCommaIfTruthy { .. } => {
                (0, Some(Origin::OwnedStringResult))
            }
            ParsedOp::GetPropStringOnObject(_) => (1, Some(Origin::OwnedStringResult)),
            ParsedOp::EntryThisStringProp(_) => (1, Some(Origin::Other)),
            ParsedOp::EntryThisStringPropConstStrictEq { .. } => (1, Some(Origin::Other)),
            ParsedOp::ObjectStringPropConstStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::GlobalThis => (0, Some(Origin::GlobalThis)),
            ParsedOp::PendingStringGlobal => (0, Some(Origin::PendingStringGlobal)),
            ParsedOp::PendingNumberGlobal => (
                0,
                Some(Origin::HostGlobalObject(
                    crate::ic_table::HostGlobalObjectKind::Number,
                )),
            ),
            ParsedOp::HostGlobalObject {
                object_kind,
                consumes_receiver,
                ..
            } => (
                usize::from(*consumes_receiver),
                Some(Origin::HostGlobalObject(*object_kind)),
            ),
            ParsedOp::HostGlobalObjectProp {
                global_kind,
                prop_idx,
            } => (
                1,
                Some(Origin::HostGlobalObjectProperty {
                    global_kind: *global_kind,
                    prop_idx: *prop_idx,
                }),
            ),
            ParsedOp::HostGlobalInstanceof { .. } => (2, Some(Origin::Other)),
            ParsedOp::ToNumberIndexOnObject => (3, Some(Origin::Other)),
            ParsedOp::StringFromCharCodeReceiver => (0, Some(Origin::Other)),
            ParsedOp::StringFromCharCodeCallee => (0, Some(Origin::StringFromCharCodeCallee)),
            ParsedOp::PrimitiveNumberMethod { prop_idx } => (
                1,
                Some(Origin::PrimitiveNumberMethod {
                    prop_idx: *prop_idx,
                }),
            ),
            ParsedOp::OwnedStringMethod { prop_idx } => (
                1,
                Some(Origin::OwnedStringMethod {
                    prop_idx: *prop_idx,
                }),
            ),
            ParsedOp::CallStringFromCharCode | ParsedOp::CallStringCtor => {
                (2, Some(Origin::OwnedStringResult))
            }
            ParsedOp::PrimitiveNumberToRadixString { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::CallStringFromCharCodeMethod => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::StringBuilderRowLiteralLocalModLiteralLocal { .. } => {
                (1, Some(Origin::OwnedStringResult))
            }
            ParsedOp::StringAppendPrimitiveCodeUnit { .. }
            | ParsedOp::StringAppendPrimitiveAsciiIdentRun { .. }
            | ParsedOp::StringAppendPrimitiveAsciiNonIdentGt32Run { .. } => {
                (3, Some(Origin::OwnedStringResult))
            }
            ParsedOp::StringFnv1aUpdateOwnedValue { .. } => (2, Some(Origin::Other)),
            ParsedOp::NewObjectLiteral { .. } => (0, Some(Origin::FreshObjectLiteral)),
            ParsedOp::NewArrayEmpty | ParsedOp::NewArrayLiteral { .. } => {
                (0, Some(Origin::FreshArrayLiteral))
            }
            ParsedOp::ForInKeysObject { .. } => (0, Some(Origin::FreshArrayLiteral)),
            ParsedOp::InitPropStaticObject { .. } => (1, None),
            ParsedOp::InitIndex { .. } => (1, None),
            ParsedOp::StableCalleePreload { .. }
            | ParsedOp::StableObjectUpvaluePreload { .. }
            | ParsedOp::StableNumericUpvaluePreload { .. }
            | ParsedOp::StableStringUpvaluePreload { .. }
            | ParsedOp::ScannerAsciiWordPredicate { .. }
            | ParsedOp::ScannerAsciiIdentPredicate { .. }
            | ParsedOp::ScannerAsciiIdentifierStartPredicate { .. }
            | ParsedOp::ScannerAsciiLineBreakPredicate { .. }
            | ParsedOp::Site874TokenFinalizationAggregateProduce { .. }
            | ParsedOp::Site874WordRunContinuationProduce { .. }
            | ParsedOp::IdentifierKeywordContinuationProduce { .. }
            | ParsedOp::NumericLiteralContinuationProduce { .. }
            | ParsedOp::WhitespaceCommentScannerBodyProduce { .. } => (0, None),
            ParsedOp::StableStringUpvalueRead { .. } => (0, Some(Origin::OwnedStringResult)),
            ParsedOp::StableHostGlobalObjectPreload {
                local_slot,
                object_kind,
                ..
            } => {
                stable_host_global_slots.insert(*local_slot, *object_kind);
                (0, None)
            }
            ParsedOp::StableHostObjectPreload {
                local_slot,
                object_kind,
                ..
            } => {
                stable_host_object_slots.insert(*local_slot, *object_kind);
                (0, None)
            }
            ParsedOp::StoreLocal(_)
            | ParsedOp::InitLocal(_)
            | ParsedOp::StoreScriptGlobalVar { .. } => (1, None),
            ParsedOp::LocalUpdateNoResult { .. } => (0, None),
            ParsedOp::TdzSeedLocal(_) => (0, None),
            ParsedOp::Pop | ParsedOp::RequireObjectCoercibleLocal(_) => (1, None),
            ParsedOp::ToPropertyKeyLocal(_) => (1, Some(Origin::Other)),
            ParsedOp::Nop
            | ParsedOp::ResetLocalCellNop
            | ParsedOp::ScriptGlobalBindAssign { .. } => (0, None),
            ParsedOp::ToNumeric => (0, None),
            ParsedOp::Void => (1, Some(Origin::Other)),
            ParsedOp::Inc
            | ParsedOp::Dec
            | ParsedOp::IncI64
            | ParsedOp::DecI64
            | ParsedOp::BitNot
            | ParsedOp::Neg
            | ParsedOp::Not
            | ParsedOp::IcPropertyGet(_)
            | ParsedOp::DeadMethodPlaceholder
            | ParsedOp::GetPropTruthyOnObject(_)
            | ParsedOp::StableHelperObjectPropArg { .. }
            | ParsedOp::CwcStringPropLength(_)
            | ParsedOp::CwcBooleanPropAsNumber(_) => (1, Some(Origin::Other)),
            ParsedOp::GetPropOnObject(prop_idx) => {
                let receiver = st.last().copied();
                (
                    1,
                    Some(match receiver {
                        Some(Origin::ThisObject) => Origin::ThisObjectProperty {
                            prop_idx: *prop_idx,
                        },
                        _ => Origin::Other,
                    }),
                )
            }
            ParsedOp::StringPropStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::CallObjectMethod1ObjBool { .. } => (3, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod1MixedBool { .. } => (3, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod1MixedNumRet { .. } => (3, Some(Origin::Other)),
            ParsedOp::CallObjectMethod1MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(3)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    3,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod1MixedString { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::CallObjectMethod1MixedVoid { .. } => (3, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod2MixedBool { .. } => (4, Some(Origin::Other)),
            ParsedOp::CallObjectMethod2MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(4)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    4,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod2MixedVoid { .. } => (4, Some(Origin::StatusI64)),
            ParsedOp::HostNativeMethod2Void { .. } => (4, Some(Origin::StatusI64)),
            ParsedOp::HostNativeMapStringKeyIncrement { .. } => (0, Some(Origin::StatusI64)),
            ParsedOp::HostNativeMapSubstrKeyIncrement { .. } => (2, Some(Origin::StatusI64)),
            ParsedOp::HostNativeMapSubstrKeyIncrementBatch { .. } => (2, Some(Origin::StatusI64)),
            ParsedOp::DestructuringIterOpenObj { .. } => (0, None),
            ParsedOp::DestructuringIterClose { .. } => (0, None),
            ParsedOp::RegexpLiteralCreate { .. } => (0, Some(Origin::Other)),
            ParsedOp::CallObjectMethod3MixedBool { .. } => (5, Some(Origin::Other)),
            ParsedOp::CallObjectMethod3MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(5)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    5,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod5MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(7)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    7,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod4MixedObjRet { .. } => {
                let receiver = st.get(st.len().saturating_sub(6)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    6,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::CallObjectMethod4MixedBool { .. } => (6, Some(Origin::Other)),
            ParsedOp::CallObjectMethod4MixedVoid { .. } => (6, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod6MixedVoid { .. } => (8, Some(Origin::StatusI64)),
            ParsedOp::StableFunctionCall3Mixed { .. } => (5, Some(Origin::Other)),
            ParsedOp::StableFunctionCall2Mixed { .. } => (4, Some(Origin::Other)),
            ParsedOp::CallObjectMethod1ObjVoid { .. } => (3, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod0Void { .. } => (2, Some(Origin::StatusI64)),
            ParsedOp::CallObjectMethod0ObjRet { .. } => (2, Some(Origin::Other)),
            ParsedOp::CallObjectMethod0NumRet { .. } => (2, Some(Origin::Other)),
            ParsedOp::ForOfFastNext { .. } => (0, None),
            ParsedOp::CallDirect2PropPredicate { .. } => (0, Some(Origin::Other)),
            ParsedOp::AriaParentPredicateFusion { .. } => (0, Some(Origin::Other)),
            ParsedOp::IcMethodResolve(_) => unreachable!("handled before stack-effect match"),
            ParsedOp::StringConcatOwnedResult { .. }
            | ParsedOp::StringConcatLocalValue { .. }
            | ParsedOp::StringConcatLocalValuePreserveRight { .. }
            | ParsedOp::StringConcatOwnedPair
            | ParsedOp::StringConcatOwnedValue
            | ParsedOp::StringConcatValueOwned
            | ParsedOp::GetIndexStringOnObject
            | ParsedOp::PrimitiveStringIndexRead { .. } => (2, Some(Origin::OwnedStringResult)),
            ParsedOp::InOwnedStringKeyOnObject => (2, Some(Origin::Other)),
            ParsedOp::StringLiteralConcatValue { .. } => (1, Some(Origin::OwnedStringResult)),
            ParsedOp::ArrayPush1LiteralConcatValue { .. }
            | ParsedOp::ArrayPush1LiteralConcatValueNoStore { .. } => (3, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueStringAdd { .. } => (1, Some(Origin::OwnedStringResult)),
            ParsedOp::CapturedUpvalueCall0 { .. } | ParsedOp::CapturedUpvalueCall0ObjRet { .. } => {
                (0, Some(Origin::Other))
            }
            ParsedOp::Add
            | ParsedOp::AddConstTernaryI32 { .. }
            | ParsedOp::BitOrConstTernaryI32 { .. }
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::UShr
            | ParsedOp::Shl
            | ParsedOp::Shr
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
            | ParsedOp::Eq
            | ParsedOp::Ne
            | ParsedOp::StrictEq
            | ParsedOp::StrictNe
            | ParsedOp::StringLocalConstStrictEq { .. }
            | ParsedOp::AddI64
            | ParsedOp::SubI64
            | ParsedOp::MulI64
            | ParsedOp::LtI64
            | ParsedOp::LeI64
            | ParsedOp::GtI64
            | ParsedOp::GeI64
            | ParsedOp::EqI64
            | ParsedOp::NeI64 => (2, Some(Origin::Other)),
            ParsedOp::GetIndexOnObject => {
                let receiver = st.get(st.len().saturating_sub(2)).copied();
                let receiver_slot = match receiver {
                    Some(Origin::Local(slot)) => Some(slot),
                    _ => None,
                };
                (
                    2,
                    Some(Origin::IndexedObjectCallee {
                        receiver_slot,
                        index_mask: None,
                        index_slot: None,
                    }),
                )
            }
            ParsedOp::GetIndexStableSymbolObject { .. } => {
                (1, Some(Origin::StableSymbolIndexedObject))
            }
            ParsedOp::SetThisPropBoolAndPop { .. } => (0, None),
            ParsedOp::SetPropOnObject(_) => (2, Some(Origin::Other)),
            ParsedOp::SetIndexOnObject => {
                let value_origin = st.last().copied().unwrap_or(Origin::Other);
                (3, Some(value_origin))
            }
            ParsedOp::BranchJoinedSetIndexOnObject(_) => (1, Some(Origin::Other)),
            ParsedOp::CallIndexedDirect1
            | ParsedOp::CallIndexedDirectLeaf1 { .. }
            | ParsedOp::CallIndexedDirectLeafSwitch1 { .. } => (3, Some(Origin::Other)),
            ParsedOp::IcMethodCall(idx) => {
                let arity = match crate::ic_table::IC_TABLE
                    .get(*idx as usize)
                    .map(|entry| entry.kind)
                {
                    Some(crate::ic_table::IcEntryKind::MethodCall { arity }) => usize::from(arity),
                    _ => return None,
                };
                (
                    arity + 2,
                    Some(ic_method_result_origin(*idx).unwrap_or(Origin::Other)),
                )
            }
            ParsedOp::HostNativeMethod1ObjRet { object_kind, .. } => {
                (3, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::HostNativeMethod2ObjRet { object_kind, .. } => {
                (4, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::HostNativeMethod0NumRet { .. } => (2, Some(Origin::Other)),
            ParsedOp::HostNativeMethod1NumRet { .. }
            | ParsedOp::HostNativeMethod1ObjNumRet { .. } => (3, Some(Origin::Other)),
            ParsedOp::HostNativeMethod2TaggedNumRet { .. } => (4, Some(Origin::Other)),
            ParsedOp::HostNativeMethod3TaggedNumRet { .. } => (5, Some(Origin::Other)),
            ParsedOp::ArrayIsArrayStatic => (3, Some(Origin::Other)),
            ParsedOp::MathImul | ParsedOp::MathMax => (4, Some(Origin::Other)),
            ParsedOp::StaticMathImul => (2, Some(Origin::Other)),
            ParsedOp::HostNativeMethod1String { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeMethod1OwnedString { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeMethod2String { .. } => (4, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeMethod2StringLen { .. }
            | ParsedOp::HostNativeMethod2StringLenConst { .. } => (4, Some(Origin::Other)),
            ParsedOp::HostNativeMethod2StringLenDirect { .. } => (4, Some(Origin::Other)),
            ParsedOp::HostNativeMethod4String { .. } => (6, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeObjectProp {
                object_kind,
                prop_idx,
            } => (
                1,
                Some(host_native_object_prop_origin(*object_kind, *prop_idx)),
            ),
            ParsedOp::HostNativeObjectMethod0 { .. } => (2, Some(Origin::Other)),
            ParsedOp::HostNativeObjectMethod1String { .. } => (3, Some(Origin::OwnedStringResult)),
            ParsedOp::HostNativeConstructor0ObjRet { object_kind, .. } => {
                (1, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::HostNativeConstructor1ObjRet { object_kind, .. } => {
                (2, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::StableConstructor0ObjRet { .. } => (1, Some(Origin::StableConstructedObject)),
            ParsedOp::StableConstructor1ObjRet { .. } => (2, Some(Origin::StableConstructedObject)),
            ParsedOp::StableConstructor2NumNumObjRet { .. } => {
                (3, Some(Origin::StableConstructedObject))
            }
            ParsedOp::StableConstructor3ObjNumNumObjRet { .. } => {
                (4, Some(Origin::StableConstructedObject))
            }
            ParsedOp::StableConstructor4ObjMixedNumNumObjRet { .. } => {
                (5, Some(Origin::StableConstructedObject))
            }
            ParsedOp::HostNativeConstructor3ObjNumNumObjRet { object_kind, .. } => {
                (4, Some(Origin::HostNativeObject(*object_kind)))
            }
            ParsedOp::CallDirect { arity, callee_slot } => (
                usize::from(*arity) + 1,
                Some(direct_call_result_origin(*callee_slot, *arity)),
            ),
            ParsedOp::CapturedUpvalueCall1 { .. }
            | ParsedOp::CapturedUpvalueCall1Const { .. }
            | ParsedOp::CapturedUpvalueStringFromCodePoint { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvaluePredicateCall2 { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueAffineCharCodeStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueRangeHelperPredicate { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueAffineHelperConstStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueAffineHelperConstStrictNe { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueAffineHelperPredicate { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedCommentDirectiveHelper { .. } => (0, None),
            ParsedOp::CallDirect0ValueStoreDead { .. } => (2, None),
            ParsedOp::CapturedUpvalueCall0ValueStoreDead { .. } => (0, None),
            ParsedOp::CapturedUpvalueCall0PopTokenReturn { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueCall1BoolValueStoreKeep { .. } => (0, Some(Origin::Other)),
            ParsedOp::CallDirect1ValueStoreDead { .. } => (2, None),
            ParsedOp::CallDirect2ValueStoreDead { .. } => (3, None),
            ParsedOp::CallDirect3ValueStoreDead { .. } => (4, None),
            ParsedOp::CallDirect3NumRetStoreLocalDead { .. } => (4, None),
            ParsedOp::CallDirect4ValueStoreDead { .. } => (5, None),
            ParsedOp::CapturedUpvalueNot { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueCopyDead { .. } => (0, None),
            ParsedOp::CapturedUpvalueGe { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueLt { .. } => (0, Some(Origin::Other)),
            ParsedOp::LocalCapturedUpvalueLt { .. }
            | ParsedOp::LocalCapturedUpvalueScaledLt { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueConstStrictEq { .. }
            | ParsedOp::CapturedUpvalueStringConstStrictEq { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueBitmaskTruthy { .. } => (0, Some(Origin::Other)),
            ParsedOp::CapturedUpvalueNumericTruthyBitmaskKeepChain { .. } => {
                (0, Some(Origin::Other))
            }
            ParsedOp::CapturedUpvalueBitOrStoreDead { .. } => (0, None),
            ParsedOp::CapturedUpvalueAddStoreDead { .. } => (0, None),
            ParsedOp::CapturedUpvaluePostIncStoreDead { .. } => (0, None),
            ParsedOp::CapturedUpvalueBool { .. } => (0, Some(Origin::Other)),
            ParsedOp::ValueStoreDead { .. } => (2, None),
            ParsedOp::ValueStoreKeep { .. } => (1, None),
            ParsedOp::CallDirectLeaf { leaf, .. } => (
                usize::from(direct_call_leaf_arity(*leaf)) + 1,
                Some(if *leaf == DirectCallLeaf::StringFromCodePoint {
                    Origin::OwnedStringResult
                } else {
                    Origin::Other
                }),
            ),
            ParsedOp::FunctionCallMethod { .. } => (4, Some(Origin::Other)),
            ParsedOp::RegexpMatchMethod { .. } => (3, Some(Origin::Other)),
            ParsedOp::RegexpMatchLengthAdd { .. } => (0, Some(Origin::Other)),
            ParsedOp::RegexpLiteralMatchLengthAdd { .. } => (1, Some(Origin::Other)),
            ParsedOp::FunctionCallDirectLeaf { .. } => (4, Some(Origin::Other)),
            ParsedOp::FunctionCallIgnoredThisArgUpvalue { .. } => (0, Some(Origin::Other)),
            ParsedOp::CallDirectLeafConstI32 { .. } => (2, Some(Origin::Other)),
            ParsedOp::CallDirectLeaf2 { .. } => (3, Some(Origin::Other)),
            ParsedOp::CallDirectLeaf2ConstI32 { .. } => (3, Some(Origin::Other)),
            ParsedOp::SpectralCallReadMulAccumulate { .. } => (0, None),
            ParsedOp::CallDirectLeaf3 { .. } => (4, Some(Origin::Other)),
            ParsedOp::ScannerCharCodeIsDigitPair { .. } => (3, Some(Origin::Other)),
            ParsedOp::Dup => {
                let top = st.last().copied().unwrap_or(Origin::Other);
                (0, Some(top))
            }
            ParsedOp::Jump(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfFalseKeep(_)
            | ParsedOp::JumpIfTrueKeep(_)
            | ParsedOp::ColdDynamicMethodCallBranchDeopt { .. }
            | ParsedOp::ColdThrowDeopt { .. }
            | ParsedOp::ThrowValue
            | ParsedOp::ScannerPredicateEnvelope { .. }
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => {
                st.clear();
                continue;
            }
        };
        if st.len() < pops {
            return None;
        }
        let stored_local = match op {
            ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
            _ => None,
        };
        let stored_origin = stored_local.and_then(|_| st.last().copied());
        st.truncate(st.len() - pops);
        if let Some(slot) = stored_local {
            match stored_origin {
                Some(
                    origin @ (Origin::FreshObjectLiteral
                    | Origin::StableConstructedObject
                    | Origin::FreshArrayLiteral),
                ) => {
                    local_value_origins.insert(slot, origin);
                }
                _ => {
                    local_value_origins.remove(&slot);
                }
            }
        }
        if let Some(o) = push {
            st.push(o);
        }
    }
    Some(st)
}

pub(super) fn simulate_block_stack_with_args_as_locals(
    out: &[(usize, ParsedOp)],
) -> Option<Vec<Origin>> {
    let rewritten;
    let slice = if out.iter().any(|(_, op)| matches!(op, ParsedOp::LoadArg(_))) {
        rewritten = out
            .iter()
            .map(|(pc, op)| {
                (
                    *pc,
                    match op {
                        ParsedOp::LoadArg(slot) => ParsedOp::LoadLocal(*slot),
                        _ => op.clone(),
                    },
                )
            })
            .collect::<Vec<_>>();
        rewritten.as_slice()
    } else {
        out
    };
    simulate_block_stack(slice)
}
