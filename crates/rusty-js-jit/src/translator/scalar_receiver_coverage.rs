use super::direct_call_facts::OsrScalarStorebackContract;

pub(super) fn entry_string_carriers(
    direct_carriers: &[u16],
    contract: &OsrScalarStorebackContract,
) -> Vec<u16> {
    let mut carriers = direct_carriers.to_vec();
    carriers.extend(
        contract
            .string_payload_slots
            .iter()
            .filter_map(|slot| u16::try_from(*slot).ok()),
    );
    carriers.sort_unstable();
    carriers.dedup();
    carriers
}

pub(super) fn validate(
    entry_receivers: &[u16],
    contract: &OsrScalarStorebackContract,
    string_direct_carriers: &[u16],
    has_preload: impl Fn(u16) -> bool,
) -> Result<(), String> {

    for &slot in entry_receivers {
        let slot_index = usize::from(slot);
        let object_argument = contract.payload_slots.contains(&slot_index)
            && contract.object_payload_slots.contains(&slot_index);
        let direct_string_argument = contract.payload_slots.contains(&slot_index)
            && contract.string_payload_slots.contains(&slot_index)
            && string_direct_carriers.contains(&slot);
        if !object_argument && !direct_string_argument && !has_preload(slot) {
            return Err(format!(
                "scalar receiver slot {slot} has no object entry carrier"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string_contract() -> OsrScalarStorebackContract {
        OsrScalarStorebackContract {
            payload_slots: vec![0, 1],
            i64_payload_slots: Vec::new(),
            object_payload_slots: Vec::new(),
            string_payload_slots: vec![0],
            storeback_slots: Some(vec![1]),
            storeback_suffix_literals: Vec::new(),
        }
    }

    #[test]
    fn direct_string_payload_carrier_satisfies_entry_receiver_coverage() {
        assert!(validate(&[0], &string_contract(), &[0], |_| false).is_ok());
    }

    #[test]
    fn mixed_scalar_string_payloads_publish_entry_carriers() {
        let contract = string_contract();
        let carriers = entry_string_carriers(&[], &contract);

        assert_eq!(carriers, vec![0]);
        assert!(validate(&[0], &contract, &carriers, |_| false).is_ok());
    }

    #[test]
    fn string_payload_without_direct_carrier_remains_refused() {
        assert_eq!(
            validate(&[0], &string_contract(), &[], |_| false),
            Err("scalar receiver slot 0 has no object entry carrier".to_string())
        );
    }

    #[test]
    fn direct_string_carrier_must_also_be_a_string_payload_slot() {
        assert_eq!(
            validate(&[1], &string_contract(), &[1], |_| false),
            Err("scalar receiver slot 1 has no object entry carrier".to_string())
        );
    }
}
