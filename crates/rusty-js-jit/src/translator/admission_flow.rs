use super::ParsedOp;

pub(super) fn getprop_result_flows_to_numeric_use(
    parsed: &[(usize, ParsedOp)],
    getprop_idx: usize,
) -> bool {
    if !matches!(
        parsed.get(getprop_idx).map(|(_, op)| op),
        Some(ParsedOp::GetPropOnObject(_))
    ) {
        return false;
    }

    let next = parsed.get(getprop_idx + 1).map(|(_, op)| op);
    let after_next = parsed.get(getprop_idx + 2).map(|(_, op)| op);
    if matches!(
        next,
        Some(ParsedOp::GetPropOnObject(_) | ParsedOp::GetPropTruthyOnObject(_))
    ) || (matches!(
        next,
        Some(
            ParsedOp::PushI32(_)
                | ParsedOp::PushConst(_)
                | ParsedOp::LoadLocal(_)
                | ParsedOp::LoadArg(_)
        )
    ) && matches!(after_next, Some(ParsedOp::GetIndexOnObject)))
    {
        return false;
    }
    match next {
        Some(
            ParsedOp::ToNumeric
            | ParsedOp::Neg
            | ParsedOp::Inc
            | ParsedOp::Dec
            | ParsedOp::Add
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge,
        ) => return true,
        _ => {}
    }
    if getprop_result_flows_to_paired_numeric_getprop_use(parsed, getprop_idx) {
        return true;
    }
    for (_, op) in parsed.iter().skip(getprop_idx + 1).take(8) {
        match op {
            ParsedOp::Add
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge => return true,
            ParsedOp::StoreLocal(_)
            | ParsedOp::InitLocal(_)
            | ParsedOp::SetPropOnObject(_)
            | ParsedOp::GetPropOnObject(_)
            | ParsedOp::GetPropTruthyOnObject(_)
            | ParsedOp::CallObjectMethod0Void { .. }
            | ParsedOp::CallObjectMethod0ObjRet { .. }
            | ParsedOp::CallObjectMethod1ObjBool { .. }
            | ParsedOp::CallObjectMethod1ObjVoid { .. }
            | ParsedOp::CallObjectMethod1MixedBool { .. }
            | ParsedOp::CallObjectMethod1MixedNumRet { .. }
            | ParsedOp::CallObjectMethod1MixedObjRet { .. }
            | ParsedOp::CallObjectMethod1MixedVoid { .. }
            | ParsedOp::CallObjectMethod2MixedBool { .. }
            | ParsedOp::CallObjectMethod2MixedObjRet { .. }
            | ParsedOp::CallObjectMethod2MixedVoid { .. }
            | ParsedOp::CallObjectMethod3MixedBool { .. }
            | ParsedOp::CallObjectMethod3MixedObjRet { .. }
            | ParsedOp::CallObjectMethod4MixedBool { .. }
            | ParsedOp::CallObjectMethod4MixedVoid { .. }
            | ParsedOp::ForOfFastNext { .. }
            | ParsedOp::IcMethodCall(_)
            | ParsedOp::FunctionCallMethod { .. }
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => break,
            _ => {}
        }
    }
    let Some(slot) = parsed.get(getprop_idx + 1).and_then(|(_, op)| match op {
        ParsedOp::StoreLocal(slot) | ParsedOp::InitLocal(slot) => Some(*slot),
        _ => None,
    }) else {
        return false;
    };
    let mut saw_tracked_load = false;
    for (_, op) in parsed.iter().skip(getprop_idx + 2) {
        match op {
            ParsedOp::StoreLocal(overwrite) | ParsedOp::InitLocal(overwrite)
                if *overwrite == slot =>
            {
                return false;
            }
            ParsedOp::LoadLocal(load) if *load == slot => {
                saw_tracked_load = true;
                continue;
            }
            ParsedOp::Add
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
                if saw_tracked_load =>
            {
                return true;
            }
            ParsedOp::SetPropOnObject(_)
            | ParsedOp::GetPropOnObject(_)
            | ParsedOp::GetPropTruthyOnObject(_)
                if saw_tracked_load =>
            {
                return false;
            }
            ParsedOp::CallObjectMethod0Void { .. }
            | ParsedOp::CallObjectMethod0ObjRet { .. }
            | ParsedOp::CallObjectMethod1ObjBool { .. }
            | ParsedOp::CallObjectMethod1ObjVoid { .. }
            | ParsedOp::CallObjectMethod1MixedBool { .. }
            | ParsedOp::CallObjectMethod1MixedNumRet { .. }
            | ParsedOp::CallObjectMethod1MixedObjRet { .. }
            | ParsedOp::CallObjectMethod1MixedVoid { .. }
            | ParsedOp::CallObjectMethod2MixedBool { .. }
            | ParsedOp::CallObjectMethod2MixedObjRet { .. }
            | ParsedOp::CallObjectMethod2MixedVoid { .. }
            | ParsedOp::CallObjectMethod3MixedBool { .. }
            | ParsedOp::CallObjectMethod3MixedObjRet { .. }
            | ParsedOp::CallObjectMethod4MixedBool { .. }
            | ParsedOp::CallObjectMethod4MixedVoid { .. }
            | ParsedOp::ForOfFastNext { .. }
            | ParsedOp::IcMethodCall(_)
            | ParsedOp::FunctionCallMethod { .. }
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => return false,
            _ => {}
        }
    }
    false
}

pub(super) fn getprop_result_flows_to_string_const_compare(
    parsed: &[(usize, ParsedOp)],
    getprop_idx: usize,
) -> bool {
    if !matches!(
        parsed.get(getprop_idx).map(|(_, op)| op),
        Some(ParsedOp::GetPropOnObject(_))
    ) {
        return false;
    }
    matches!(
        (
            parsed.get(getprop_idx + 1).map(|(_, op)| op),
            parsed.get(getprop_idx + 2).map(|(_, op)| op),
        ),
        (
            Some(ParsedOp::PushStringConst { .. }),
            Some(ParsedOp::StrictEq | ParsedOp::Eq)
        )
    )
}

fn getprop_result_flows_to_paired_numeric_getprop_use(
    parsed: &[(usize, ParsedOp)],
    getprop_idx: usize,
) -> bool {
    if !matches!(
        parsed.get(getprop_idx).map(|(_, op)| op),
        Some(ParsedOp::GetPropOnObject(_))
    ) {
        return false;
    }

    let mut saw_second_getprop = false;
    for (_, op) in parsed.iter().skip(getprop_idx + 1).take(6) {
        match op {
            ParsedOp::GetPropOnObject(_) => {
                saw_second_getprop = true;
            }
            ParsedOp::Add
            | ParsedOp::Sub
            | ParsedOp::Mul
            | ParsedOp::Div
            | ParsedOp::Mod
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Gt
            | ParsedOp::Ge
                if saw_second_getprop =>
            {
                return true;
            }
            ParsedOp::StoreLocal(_)
            | ParsedOp::InitLocal(_)
            | ParsedOp::SetPropOnObject(_)
            | ParsedOp::GetPropTruthyOnObject(_)
            | ParsedOp::CallObjectMethod0Void { .. }
            | ParsedOp::CallObjectMethod0ObjRet { .. }
            | ParsedOp::CallObjectMethod1ObjBool { .. }
            | ParsedOp::CallObjectMethod1ObjVoid { .. }
            | ParsedOp::CallObjectMethod1MixedBool { .. }
            | ParsedOp::CallObjectMethod1MixedNumRet { .. }
            | ParsedOp::CallObjectMethod1MixedObjRet { .. }
            | ParsedOp::CallObjectMethod1MixedVoid { .. }
            | ParsedOp::CallObjectMethod2MixedBool { .. }
            | ParsedOp::CallObjectMethod2MixedVoid { .. }
            | ParsedOp::CallObjectMethod3MixedBool { .. }
            | ParsedOp::CallObjectMethod3MixedObjRet { .. }
            | ParsedOp::CallObjectMethod4MixedBool { .. }
            | ParsedOp::CallObjectMethod4MixedVoid { .. }
            | ParsedOp::ForOfFastNext { .. }
            | ParsedOp::IcMethodCall(_)
            | ParsedOp::FunctionCallMethod { .. }
            | ParsedOp::Return
            | ParsedOp::ReturnUndef => return false,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_getprop_string_const_compare_flow() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(0)),
            (3, ParsedOp::GetPropOnObject(66)),
            (6, ParsedOp::PushStringConst { ptr: 1, len: 5 }),
            (9, ParsedOp::StrictEq),
        ];
        assert!(getprop_result_flows_to_string_const_compare(&parsed, 1));
    }

    #[test]
    fn string_const_compare_flow_does_not_match_numeric_use() {
        let parsed = vec![
            (0, ParsedOp::LoadLocal(0)),
            (3, ParsedOp::GetPropOnObject(66)),
            (6, ParsedOp::PushStringConst { ptr: 1, len: 5 }),
            (9, ParsedOp::StrictEq),
        ];
        assert!(!getprop_result_flows_to_numeric_use(&parsed, 1));
    }
}
