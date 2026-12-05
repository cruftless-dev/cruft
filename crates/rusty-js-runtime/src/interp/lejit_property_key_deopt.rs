
use crate::value::{JsString, Value};
use std::rc::Rc;

pub(super) fn materialize_canonical_numeric_property_key(
    recovery: rusty_js_jit::deopt::CanonicalNumericPropertyKeyRecovery,
) -> (u16, Value) {
    (
        recovery.interp_slot,
        Value::String(Rc::new(JsString::from(recovery.decimal_text()))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_materializes_a_string_not_a_number() {
        let recovery = rusty_js_jit::deopt::CanonicalNumericPropertyKeyRecovery::new(4, 28)
            .expect("bounded numeric key");
        let (slot, value) = materialize_canonical_numeric_property_key(recovery);
        assert_eq!(slot, 4);
        assert!(matches!(value, Value::String(text) if text.as_str() == "28"));
    }
}
