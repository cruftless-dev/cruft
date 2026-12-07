use super::{
    intrinsic_preserving_math_imul_direct_calls_ready, test_effect_descriptor,
    CalleeBytecodeEffectKind, ParsedOp,
};
use std::collections::HashMap;

#[test]
fn math_imul_direct_calls_require_exact_pure_numeric_effects() {
    let parsed = vec![
        (0, ParsedOp::MathImul),
        (
            1,
            ParsedOp::CallDirect {
                arity: 2,
                callee_slot: 3,
            },
        ),
    ];
    assert!(!intrinsic_preserving_math_imul_direct_calls_ready(
        &parsed,
        &HashMap::new(),
    ));

    let descriptors = HashMap::from([(
        3,
        test_effect_descriptor(CalleeBytecodeEffectKind::PureNumericImulClosure),
    )]);
    assert!(intrinsic_preserving_math_imul_direct_calls_ready(
        &parsed,
        &descriptors,
    ));

    let descriptors = HashMap::from([(
        3,
        test_effect_descriptor(CalleeBytecodeEffectKind::ObjectFieldNumericRmw),
    )]);
    assert!(!intrinsic_preserving_math_imul_direct_calls_ready(
        &parsed,
        &descriptors,
    ));
}
