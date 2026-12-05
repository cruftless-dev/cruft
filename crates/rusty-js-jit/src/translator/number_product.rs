
use super::{admission_types::ParsedOp, domain::LocalDomain, domain_value_to_f64};
use cranelift_codegen::ir::{InstBuilder, Value};
use cranelift_frontend::FunctionBuilder;

fn bitwise(op: &ParsedOp) -> bool {
    matches!(
        op,
        ParsedOp::BitOr
            | ParsedOp::BitAnd
            | ParsedOp::BitXor
            | ParsedOp::Shl
            | ParsedOp::Shr
            | ParsedOp::UShr
    )
}

pub(super) fn emit_number_product_for_bitwise(
    parsed: &[(usize, ParsedOp)],
    index: usize,
    stack: &mut Vec<Value>,
    domains: &mut Vec<LocalDomain>,
    builder: &mut FunctionBuilder,
) -> bool {
    let consumed = match parsed.get(index + 1).map(|(_, op)| op) {
        Some(ParsedOp::BitNot) => true,
        Some(op) if bitwise(op) => true,
        Some(ParsedOp::PushI32(_) | ParsedOp::PushConst(_)) => {
            parsed.get(index + 2).is_some_and(|(_, op)| bitwise(op))
        }
        _ => false,
    };
    if !consumed || stack.len() < 2 || domains.len() < 2 {
        return false;
    }
    let right_domain = domains[domains.len() - 1];
    let left_domain = domains[domains.len() - 2];
    if ![left_domain, right_domain]
        .iter()
        .all(|domain| matches!(domain, LocalDomain::SafeI64 | LocalDomain::NumberF64))
    {
        return false;
    }
    let right = stack.pop().unwrap();
    let left = stack.pop().unwrap();
    domains.truncate(domains.len() - 2);
    let left = domain_value_to_f64(builder, left, left_domain);
    let right = domain_value_to_f64(builder, right, right_domain);
    stack.push(builder.ins().fmul(left, right));
    domains.push(LocalDomain::NumberF64);
    true
}
