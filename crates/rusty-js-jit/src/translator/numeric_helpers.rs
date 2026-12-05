pub(super) fn finite_integral_f64_to_i64(value: f64) -> Option<i64> {
    if value.is_finite()
        && value.fract() == 0.0
        && value >= i64::MIN as f64
        && value <= i64::MAX as f64
    {
        Some(value as i64)
    } else {
        None
    }
}

pub(super) fn u32_const_i64(value: f64) -> Option<i64> {
    let int_value = finite_integral_f64_to_i64(value)?;
    if (0..=u32::MAX as i64).contains(&int_value) {
        Some(int_value)
    } else {
        None
    }
}

pub(super) fn nonnegative_i64_const(value: f64) -> Option<i64> {
    let int_value = finite_integral_f64_to_i64(value)?;
    if int_value >= 0 {
        Some(int_value)
    } else {
        None
    }
}

pub(super) fn positive_i32_const(value: f64) -> Option<i32> {
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let as_i32 = value as i32;
    (as_i32 as f64 == value).then_some(as_i32)
}

pub(super) fn livein_const_safe_i64(value: f64) -> Option<i64> {
    if !value.is_finite() || value.fract() != 0.0 || value.abs() > 9_007_199_254_740_991.0 {
        return None;
    }
    Some(value as i64)
}

pub(super) fn mul_mod_period_constants(mul: i64, modulus: i64, step: i64) -> Option<(i64, i64)> {
    if mul <= 0 || modulus <= 0 || step <= 0 || modulus > 4096 {
        return None;
    }

    fn gcd_i64(mut a: i64, mut b: i64) -> i64 {
        while b != 0 {
            let r = a % b;
            a = b;
            b = r;
        }
        a.abs()
    }

    let stride = mul.checked_mul(step)?;
    let gcd = gcd_i64(stride, modulus);
    if gcd <= 0 {
        return None;
    }
    let period = modulus / gcd;
    if period <= 0 || period > 4096 {
        return None;
    }

    let mut sum: i128 = 0;
    for j in 0..period {
        let product = (j as i128)
            .checked_mul(step as i128)?
            .checked_mul(mul as i128)?;
        sum += product.rem_euclid(modulus as i128);
    }
    if sum > i64::MAX as i128 {
        return None;
    }
    Some((period, sum as i64))
}
