
use super::admission_types::ParsedOp;
use super::direct_call_facts::TaggedNormalReturnTlsRequirements;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaggedNormalReturnHelperRequirement {
    pub(super) helper: &'static str,
    pub(super) tls: TaggedNormalReturnTlsRequirements,
}

fn conservative(helper: &'static str) -> TaggedNormalReturnHelperRequirement {
    TaggedNormalReturnHelperRequirement {
        helper,

        tls: TaggedNormalReturnTlsRequirements::conservative(),
    }
}

fn requirement_for_helper(
    helper: &'static str,
    string_payload_receiver: bool,
) -> TaggedNormalReturnHelperRequirement {
    let tls = match helper {

        "ic_string_len" if string_payload_receiver => TaggedNormalReturnTlsRequirements::none(),
        "ic_string_len" => TaggedNormalReturnTlsRequirements {
            runtime: true,
            proto: false,
            deopt: false,
            may_synthetic_deopt: false,
        },

        "ic_string_char_code_at" => TaggedNormalReturnTlsRequirements::none(),
        _ => return conservative(helper),
    };
    TaggedNormalReturnHelperRequirement { helper, tls }
}

fn tls_free_generated_op(op: &ParsedOp) -> bool {
    matches!(
        op,
        ParsedOp::LoadLocal(_)
            | ParsedOp::PushI32(_)
            | ParsedOp::StoreLocal(_)
            | ParsedOp::InitLocal(_)
            | ParsedOp::ResetLocalCellNop
            | ParsedOp::ToNumeric
            | ParsedOp::Inc
            | ParsedOp::Add
            | ParsedOp::Mul
            | ParsedOp::BitXor
            | ParsedOp::StaticMathImul
            | ParsedOp::Lt
            | ParsedOp::Le
            | ParsedOp::Ge
            | ParsedOp::StrictEq
            | ParsedOp::UShr
            | ParsedOp::Dup
            | ParsedOp::Pop
            | ParsedOp::Jump(_)
            | ParsedOp::JumpIfFalse(_)
            | ParsedOp::JumpIfTrue(_)
            | ParsedOp::IcMethodResolve(_)

            | ParsedOp::ScriptGlobalBindAssign { .. }
            | ParsedOp::Return
            | ParsedOp::ReturnUndef
    )
}

fn helper_inventory_if_fully_classified(
    parsed: &[(usize, ParsedOp)],
    string_payload_slots: &[usize],
) -> Option<Vec<TaggedNormalReturnHelperRequirement>> {
    let mut requirements = Vec::new();
    for (parsed_index, (_, op)) in parsed.iter().enumerate() {
        let helper = match op {
            ParsedOp::IcPropertyGet(index) | ParsedOp::IcMethodCall(index) => {
                crate::ic_table::IC_TABLE
                    .get(*index as usize)
                    .map(|entry| entry.extern_name)?
            }
            ParsedOp::StoreScriptGlobalVar { .. } => "jit_setglobal_var",
            _ if tls_free_generated_op(op) => continue,
            _ => return None,
        };
        if !requirements
            .iter()
            .any(|requirement: &TaggedNormalReturnHelperRequirement| requirement.helper == helper)
        {
            let string_payload_receiver = helper == "ic_string_len"
                && matches!(
                    parsed_index
                        .checked_sub(1)
                        .and_then(|index| parsed.get(index)),
                    Some((_, ParsedOp::LoadLocal(slot)))
                        if string_payload_slots.contains(&usize::from(*slot))
                );
            requirements.push(requirement_for_helper(helper, string_payload_receiver));
        }
    }
    Some(requirements)
}

pub(super) fn tagged_normal_return_helper_requirements(
    parsed: &[(usize, ParsedOp)],
    string_payload_slots: &[usize],
) -> Vec<TaggedNormalReturnHelperRequirement> {
    helper_inventory_if_fully_classified(parsed, string_payload_slots).unwrap_or_default()
}

pub(super) fn tagged_normal_return_tls_requirements(
    parsed: &[(usize, ParsedOp)],
    string_payload_slots: &[usize],
) -> TaggedNormalReturnTlsRequirements {
    helper_inventory_if_fully_classified(parsed, string_payload_slots)
        .map(|requirements| {
            requirements.into_iter().fold(
                TaggedNormalReturnTlsRequirements::none(),
                |aggregate, requirement| aggregate.union(requirement.tls),
            )
        })
        .unwrap_or_else(TaggedNormalReturnTlsRequirements::conservative)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventories_ic_and_script_global_helper_leaves() {
        let parsed = [
            (0, ParsedOp::IcPropertyGet(0)),
            (1, ParsedOp::IcMethodResolve(1)),
            (2, ParsedOp::IcMethodCall(1)),
            (
                3,
                ParsedOp::StoreScriptGlobalVar {
                    slot: 4,
                    name_idx: 7,
                },
            ),
            (4, ParsedOp::IcMethodCall(1)),
        ];
        let inventory = tagged_normal_return_helper_requirements(&parsed, &[]);
        assert_eq!(
            inventory
                .iter()
                .map(|requirement| requirement.helper)
                .collect::<Vec<_>>(),
            vec![
                "ic_string_len",
                "ic_string_char_code_at",
                "jit_setglobal_var"
            ]
        );
        assert_eq!(inventory[0].tls.runtime, true);
        assert_eq!(inventory[0].tls.proto, false);
        assert_eq!(inventory[0].tls.deopt, false);
        assert!(!inventory[0].tls.may_synthetic_deopt);
        assert_eq!(inventory[1].tls, TaggedNormalReturnTlsRequirements::none());
        assert_eq!(
            inventory[2].tls,
            TaggedNormalReturnTlsRequirements::conservative()
        );
    }

    #[test]
    fn classifies_tagged_bundle_without_proto_or_deopt_tls() {
        let parsed = [
            (0, ParsedOp::LoadLocal(10)),
            (3, ParsedOp::LoadLocal(5)),
            (6, ParsedOp::IcPropertyGet(0)),
            (9, ParsedOp::Lt),
            (10, ParsedOp::JumpIfFalse(71)),
            (15, ParsedOp::LoadLocal(4)),
            (18, ParsedOp::LoadLocal(5)),
            (21, ParsedOp::Dup),
            (22, ParsedOp::IcMethodResolve(1)),
            (25, ParsedOp::LoadLocal(10)),
            (28, ParsedOp::IcMethodCall(1)),
            (33, ParsedOp::PushI32(17)),
            (38, ParsedOp::Add),
            (39, ParsedOp::Mul),
            (40, ParsedOp::Add),
            (41, ParsedOp::PushI32(0)),
            (46, ParsedOp::UShr),
            (47, ParsedOp::Dup),
            (48, ParsedOp::StoreLocal(4)),
            (51, ParsedOp::Pop),
            (52, ParsedOp::LoadLocal(10)),
            (55, ParsedOp::ToNumeric),
            (56, ParsedOp::Inc),
            (57, ParsedOp::StoreLocal(10)),
            (
                60,
                ParsedOp::ScriptGlobalBindAssign {
                    slot: 10,
                    name_idx: 73,
                },
            ),
            (66, ParsedOp::Jump(0)),
            (71, ParsedOp::ReturnUndef),
        ];
        assert_eq!(
            tagged_normal_return_tls_requirements(&parsed, &[5]),
            TaggedNormalReturnTlsRequirements::none()
        );
    }

    #[test]
    fn classifies_generated_token_scan_control_without_synthetic_deopt() {
        let parsed = [
            (0, ParsedOp::LoadLocal(5)),
            (3, ParsedOp::LoadLocal(0)),
            (6, ParsedOp::IcPropertyGet(0)),
            (9, ParsedOp::Lt),
            (10, ParsedOp::JumpIfFalse(199)),
            (15, ParsedOp::LoadLocal(0)),
            (18, ParsedOp::Dup),
            (19, ParsedOp::IcMethodResolve(1)),
            (22, ParsedOp::LoadLocal(5)),
            (25, ParsedOp::IcMethodCall(1)),
            (27, ParsedOp::InitLocal(6)),
            (30, ParsedOp::LoadLocal(6)),
            (33, ParsedOp::PushI32(48)),
            (38, ParsedOp::Ge),
            (39, ParsedOp::JumpIfFalse(180)),
            (45, ParsedOp::LoadLocal(6)),
            (48, ParsedOp::PushI32(57)),
            (53, ParsedOp::Le),
            (54, ParsedOp::JumpIfTrue(134)),
            (120, ParsedOp::LoadLocal(6)),
            (123, ParsedOp::PushI32(95)),
            (128, ParsedOp::StrictEq),
            (129, ParsedOp::JumpIfFalse(180)),
            (155, ParsedOp::LoadLocal(2)),
            (158, ParsedOp::LoadLocal(6)),
            (161, ParsedOp::BitXor),
            (162, ParsedOp::PushI32(16_777_619)),
            (167, ParsedOp::StaticMathImul),
            (175, ParsedOp::Dup),
            (176, ParsedOp::StoreLocal(2)),
            (179, ParsedOp::Pop),
            (180, ParsedOp::LoadLocal(5)),
            (183, ParsedOp::ToNumeric),
            (184, ParsedOp::Inc),
            (185, ParsedOp::StoreLocal(5)),
            (
                188,
                ParsedOp::ScriptGlobalBindAssign {
                    slot: 5,
                    name_idx: 70,
                },
            ),
            (194, ParsedOp::Jump(0)),
            (199, ParsedOp::ReturnUndef),
        ];

        assert_eq!(
            tagged_normal_return_tls_requirements(&parsed, &[0]),
            TaggedNormalReturnTlsRequirements::none()
        );
    }
}
