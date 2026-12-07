use super::{Runtime, RuntimeError};
use crate::value::Value;

impl Runtime {

    pub fn math_imul_intrinsic_pristine(&self) -> bool {
        let orig = match self.math_orig_fns {
            Some(orig) => orig[5],
            None => return false,
        };
        let math = match self.global_get("Math") {
            Value::Object(id) => id,
            _ => return false,
        };
        matches!(self.object_get(math, "imul"), Value::Object(id) if id == orig)
    }

    pub fn math_intrinsics_pristine(&self) -> bool {
        let orig = match self.math_orig_fns {
            Some(o) => o,
            None => return false,
        };
        let math = match self.global_get("Math") {
            Value::Object(id) => id,
            _ => return false,
        };
        const NAMES: [&str; 7] = ["sqrt", "abs", "floor", "ceil", "trunc", "imul", "max"];
        for (i, n) in NAMES.iter().enumerate() {
            match self.object_get(math, n) {
                Value::Object(id) if id == orig[i] => {}
                _ => return false,
            }
        }
        true
    }

    pub(super) fn number_this_value(
        &self,
        this: &Value,
        method_name: &'static str,
    ) -> Result<f64, RuntimeError> {
        match self.unwrap_primitive(this) {
            Value::Number(n) => Ok(n),
            _ => Err(RuntimeError::TypeError(format!(
                "Number.prototype.{method_name}: this is not a Number"
            ))),
        }
    }

    pub fn number_proto_to_string_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let this = self.current_this();
        let n = self.number_this_value(&this, "toString")?;
        let radix = match args.first().cloned() {
            None | Some(Value::Undefined) => 10,
            Some(v) => {
                let n = self.coerce_to_number(&v)? as i32;
                if n < 2 || n > 36 {
                    return Err(RuntimeError::RangeError(
                        "toString() radix must be between 2 and 36".into(),
                    ));
                }
                n
            }
        };
        if radix == 10 {
            Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(crate::abstract_ops::number_to_string(n)),
            )))
        } else if (2..=36).contains(&radix)
            && n.is_finite()
            && n.fract() == 0.0
            && (n as i64) as f64 == n
        {

            Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(integer_to_radix_string(n as i64, radix)),
            )))
        } else if (2..=36).contains(&radix) && n.is_finite() {
            Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(number_to_radix_string(n, radix as u32)),
            )))
        } else {
            Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(crate::abstract_ops::number_to_string(n)),
            )))
        }
    }

    pub fn number_proto_to_locale_string_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {

        let this = self.current_this();
        let n = self.number_this_value(&this, "toLocaleString")?;
        let locales = args.first().cloned().unwrap_or(Value::Undefined);
        let options = args.get(1).cloned().unwrap_or(Value::Undefined);
        let nf_ctor = match self.global_get("Intl") {
            Value::Object(id) => self.object_get(id, "NumberFormat"),
            _ => Value::Undefined,
        };
        if !self.is_callable(&nf_ctor) {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(crate::abstract_ops::number_to_string(n)),
            )));
        }
        let nf = self.construct(nf_ctor, vec![locales, options])?;
        let format_fn = self.get_via(
            &nf,
            &Value::String(std::rc::Rc::new(crate::value::JsString::from("format"))),
        )?;
        self.call_function(format_fn, nf, vec![Value::Number(n)])
    }

    pub fn number_proto_value_of_via(&self, this: &Value) -> Result<Value, RuntimeError> {
        Ok(Value::Number(self.number_this_value(this, "valueOf")?))
    }

    pub fn number_proto_to_exponential_via(
        &mut self,
        this: &Value,
        digits_arg: &Value,
    ) -> Result<Value, RuntimeError> {
        let n = self.number_this_value(this, "toExponential")?;

        let digits = match digits_arg {
            Value::Undefined => None,
            v => {
                let raw = self.coerce_to_number(v)?;
                let dn = if raw.is_nan() { 0.0 } else { raw.trunc() };
                Some(dn)
            }
        };

        if n.is_nan() {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("NaN"),
            )));
        }

        if !n.is_finite() {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(if n > 0.0 { "Infinity" } else { "-Infinity" }),
            )));
        }

        let digits: Option<usize> = match digits {
            Some(dn) => {
                if !dn.is_finite() || dn < 0.0 || dn > 100.0 {
                    return Err(RuntimeError::RangeError(
                        "toExponential() digits argument must be between 0 and 100".into(),
                    ));
                }
                Some(dn as usize)
            }
            None => None,
        };

        let n = if n == 0.0 { 0.0 } else { n };
        let s = match digits {
            Some(d) => {
                if n == 0.0 {
                    if d == 0 {
                        "0e+0".to_string()
                    } else {
                        format!("0.{}e+0", "0".repeat(d))
                    }
                } else {

                    let body = exponential_with_digits_ties_away(n.abs(), d);
                    if n < 0.0 {
                        format!("-{body}")
                    } else {
                        body
                    }
                }
            }
            None => format!("{:e}", n),
        };

        let mut out = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            out.push(c);
            if c == 'e' {
                if let Some(&next) = chars.peek() {
                    if next != '-' && next != '+' {
                        out.push('+');
                    }
                }
            }
        }
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(out),
        )))
    }

    pub fn number_proto_to_precision_via(
        &mut self,
        this: &Value,
        precision_arg: &Value,
    ) -> Result<Value, RuntimeError> {
        let n = self.number_this_value(this, "toPrecision")?;
        match precision_arg {
            Value::Undefined => Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(crate::abstract_ops::number_to_string(n)),
            ))),
            v => {

                let raw = self.coerce_to_number(v)?;
                let pn = if raw.is_nan() { 0.0 } else { raw.trunc() };

                if n.is_nan() {
                    return Ok(Value::String(std::rc::Rc::new(
                        crate::value::JsString::from("NaN"),
                    )));
                }

                if !n.is_finite() {
                    return Ok(Value::String(std::rc::Rc::new(
                        crate::value::JsString::from(if n > 0.0 {
                            "Infinity"
                        } else {
                            "-Infinity"
                        }),
                    )));
                }
                if !pn.is_finite() || pn < 1.0 || pn > 100.0 {
                    return Err(RuntimeError::RangeError(
                        "toPrecision() argument must be between 1 and 100".into(),
                    ));
                }
                let p = pn as usize;

                let s = number_to_precision_string(n, p);
                Ok(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from(s),
                )))
            }
        }
    }

    pub fn number_proto_to_fixed_via(
        &mut self,
        this: &Value,
        digits_arg: &Value,
    ) -> Result<Value, RuntimeError> {
        let n = self.number_this_value(this, "toFixed")?;

        if matches!(digits_arg, Value::BigInt(_)) {
            return Err(RuntimeError::TypeError(
                "Number.prototype.toFixed: fractionDigits must not be a BigInt".into(),
            ));
        }

        let raw = match digits_arg {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        let digits_n = if raw.is_nan() { 0.0 } else { raw.trunc() };
        if !digits_n.is_finite() || digits_n < 0.0 || digits_n > 100.0 {
            return Err(RuntimeError::RangeError(
                "toFixed() digits argument must be between 0 and 100".into(),
            ));
        }
        let digits = digits_n as usize;
        if n.is_nan() {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("NaN"),
            )));
        }
        if !n.is_finite() {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(if n > 0.0 { "Infinity" } else { "-Infinity" }),
            )));
        }

        if n.abs() >= 1.0e21 {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(crate::abstract_ops::number_to_string(n)),
            )));
        }

        let s = number_to_fixed_string(n, digits);
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(s),
        )))
    }

    pub fn global_is_nan_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let n = self.coerce_to_number(v)?;
        Ok(Value::Boolean(n.is_nan()))
    }

    pub fn global_is_finite_via(&mut self, v: &Value) -> Result<Value, RuntimeError> {
        let n = self.coerce_to_number(v)?;
        Ok(Value::Boolean(n.is_finite()))
    }

    pub fn number_is_integer_via(&self, v: &Value) -> Result<Value, RuntimeError> {
        let n = match v {
            Value::Number(n) => *n,
            _ => return Ok(Value::Boolean(false)),
        };
        Ok(Value::Boolean(n.is_finite() && n.floor() == n))
    }

    pub fn number_is_finite_via(&self, v: &Value) -> Result<Value, RuntimeError> {
        let n = match v {
            Value::Number(n) => *n,
            _ => return Ok(Value::Boolean(false)),
        };
        Ok(Value::Boolean(n.is_finite()))
    }

    pub fn number_is_nan_via(&self, v: &Value) -> Result<Value, RuntimeError> {
        let n = match v {
            Value::Number(n) => *n,
            _ => return Ok(Value::Boolean(false)),
        };
        Ok(Value::Boolean(n.is_nan()))
    }

    pub fn number_is_safe_integer_via(&self, v: &Value) -> Result<Value, RuntimeError> {
        let n = match v {
            Value::Number(n) => *n,
            _ => return Ok(Value::Boolean(false)),
        };
        Ok(Value::Boolean(
            n.is_finite() && n.floor() == n && n.abs() <= 9007199254740991.0,
        ))
    }

    pub(super) fn math_v8_payload_nan_result(op_name: &str, input: f64, result: f64) -> f64 {
        let v8_payload_nan = result.is_nan()
            && ((!input.is_nan()
                && matches!(
                    op_name,
                    "acos" | "acosh" | "asin" | "atanh" | "log" | "log1p" | "log2"
                ))
                || (input.is_nan() && matches!(op_name, "acos" | "asin" | "atanh")));
        if v8_payload_nan {

            f64::from_bits(0x7ff4_0000_0000_0000)
        } else {
            result
        }
    }

    pub fn math_unary_op_via(&mut self, op: &Value, x: &Value) -> Result<Value, RuntimeError> {
        let op_name = match op {
            Value::String(s) => s.as_str(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "math_unary_op_via: op must be a string".into(),
                ))
            }
        };
        self.math_unary_op_named(op_name, x)
    }

    pub fn math_unary_op_named(&mut self, op_name: &str, x: &Value) -> Result<Value, RuntimeError> {
        let n = self.coerce_to_number(x)?;
        let r = match op_name {
            "abs" => n.abs(),
            "floor" => n.floor(),
            "ceil" => n.ceil(),

            "round" => {
                if n.is_nan() || n.is_infinite() || n == 0.0 {
                    n
                } else if n > 0.0 && n < 0.5 {

                    0.0
                } else if n < 0.0 && n >= -0.5 {

                    -0.0
                } else {

                    let r = (n + 0.5).floor();
                    if r - n > 0.5 {
                        r - 1.0
                    } else {
                        r
                    }
                }
            }
            "trunc" => n.trunc(),
            "sqrt" => n.sqrt(),
            "cbrt" => n.cbrt(),

            "exp" => n.exp(),
            "expm1" => n.exp_m1(),
            "log" => n.ln(),
            "log1p" => n.ln_1p(),
            "log2" => n.log2(),
            "log10" => n.log10(),

            "sin" => n.sin(),
            "cos" => n.cos(),
            "tan" => n.tan(),
            "asin" => n.asin(),
            "acos" => n.acos(),
            "atan" => n.atan(),

            "sinh" => n.sinh(),
            "cosh" => n.cosh(),
            "tanh" => n.tanh(),

            "asinh" => {
                if n.is_finite() && n.abs() > 1.0e150 {
                    (n.abs().ln() + std::f64::consts::LN_2).copysign(n)
                } else {
                    n.asinh()
                }
            }
            "acosh" => {
                if n.is_finite() && n > 1.0e150 {
                    n.ln() + std::f64::consts::LN_2
                } else if n > 1.0 && n < 2.0 {

                    ((n - 1.0) + ((n - 1.0) * (n + 1.0)).sqrt()).ln_1p()
                } else {
                    n.acosh()
                }
            }

            "atanh" => {
                let ax = n.abs();
                let t = if ax < 0.5 {
                    let t2 = ax + ax;
                    0.5 * (t2 + t2 * ax / (1.0 - ax)).ln_1p()
                } else {
                    0.5 * ((ax + ax) / (1.0 - ax)).ln_1p()
                };
                t.copysign(n)
            }
            "sign" => {
                if n.is_nan() {
                    f64::NAN
                } else if n > 0.0 {
                    1.0
                } else if n < 0.0 {
                    -1.0
                } else {
                    n
                }
            }
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "math_unary_op_via: unknown op '{}'",
                    op_name
                )))
            }
        };
        let r = Self::math_v8_payload_nan_result(op_name, n, r);
        Ok(Value::Number(r))
    }

    pub fn math_imul_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let a = match args.first() {
            Some(v) => self.coerce_to_number(v)?,
            None => 0.0,
        };
        let b = match args.get(1) {
            Some(v) => self.coerce_to_number(v)?,
            None => 0.0,
        };
        Ok(Value::Number(math_imul_result(a, b)))
    }

    pub fn math_fround_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let n = match args.first() {
            Some(v) => self.coerce_to_number(v)?,
            None => f64::NAN,
        };
        Ok(Value::Number(math_fround_result(n)))
    }

    pub fn math_f16round_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let n = match args.first() {
            Some(v) => self.coerce_to_number(v)?,
            None => f64::NAN,
        };
        Ok(Value::Number(math_f16round_result(n)))
    }

    pub fn math_clz32_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {

        let f = match args.first() {
            Some(v) => self.coerce_to_number(v)?,
            None => 0.0,
        };
        Ok(Value::Number(math_clz32_result(f)))
    }

    pub fn math_binary_op_via(
        &mut self,
        op: &Value,
        x: &Value,
        y: &Value,
    ) -> Result<Value, RuntimeError> {
        let op_name = match op {
            Value::String(s) => s.as_str().to_string(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "math_binary_op_via: op must be a string".into(),
                ))
            }
        };
        let nx = self.coerce_to_number(x)?;
        let ny = self.coerce_to_number(y)?;
        let Some(r) = math_binary_result(op_name.as_str(), nx, ny) else {
            return Err(RuntimeError::TypeError(format!(
                "math_binary_op_via: unknown op '{}'",
                op_name
            )));
        };
        Ok(Value::Number(r))
    }

    pub fn math_max_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let mut coerced = Vec::with_capacity(args.len());
        for v in args {
            coerced.push(self.coerce_to_number(v)?);
        }
        Ok(Value::Number(math_max_result(coerced)))
    }

    pub fn math_min_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let mut coerced = Vec::with_capacity(args.len());
        for v in args {
            coerced.push(self.coerce_to_number(v)?);
        }
        Ok(Value::Number(math_min_result(coerced)))
    }

    pub fn math_hypot_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let mut coerced = Vec::with_capacity(args.len());
        for v in args {
            coerced.push(self.coerce_to_number(v)?);
        }
        Ok(Value::Number(math_hypot_result(coerced)))
    }
}

pub(super) fn decimal_digits_i32(n: i32) -> i32 {
    if n >= 1000 {
        4
    } else if n >= 100 {
        3
    } else if n >= 10 {
        2
    } else {
        1
    }
}

pub(super) fn integer_to_radix_string(mut x: i64, radix: i32) -> String {
    debug_assert!((2..=36).contains(&radix));
    if x == 0 {
        return "0".to_string();
    }
    let neg = x < 0;
    if neg {
        x = -x;
    }
    let mut digits = Vec::new();
    while x > 0 {
        let d = (x % radix as i64) as u32;
        digits.push(radix_digit(d));
        x /= radix as i64;
    }
    if neg {
        digits.push('-');
    }
    digits.reverse();
    digits.into_iter().collect()
}

pub(super) fn parse_int_radix_to_int32(n: f64) -> i32 {
    if !n.is_finite() {
        return 0;
    }
    let modulus = 4_294_967_296f64;
    let rem = n.trunc().rem_euclid(modulus);
    (if rem >= 2_147_483_648f64 {
        rem - modulus
    } else {
        rem
    }) as i32
}

pub(super) fn parse_int_radix_digit_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        'a'..='z' => Some(c as u32 - 'a' as u32 + 10),
        'A'..='Z' => Some(c as u32 - 'A' as u32 + 10),
        _ => None,
    }
}

pub(super) fn math_imul_result(a: f64, b: f64) -> f64 {
    let a = crate::abstract_ops::to_int32(a);
    let b = crate::abstract_ops::to_int32(b);
    a.wrapping_mul(b) as f64
}

pub(super) fn math_fround_result(n: f64) -> f64 {
    n as f32 as f64
}

pub(super) fn math_f16round_result(n: f64) -> f64 {
    crate::intrinsics::round_to_float16_as_f64(n)
}

pub(super) fn math_clz32_result(f: f64) -> f64 {
    let n = if f.is_finite() {
        f.trunc().rem_euclid(4_294_967_296.0) as u32
    } else {
        0u32
    };
    n.leading_zeros() as f64
}

pub(super) fn math_binary_result(op_name: &str, nx: f64, ny: f64) -> Option<f64> {
    match op_name {
        "pow" => Some(crate::abstract_ops::number_exponentiate(nx, ny)),
        "atan2" => Some(nx.atan2(ny)),
        _ => None,
    }
}

pub(super) fn math_max_result(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut m = f64::NEG_INFINITY;
    for n in values {
        if n.is_nan() {
            return f64::NAN;
        }
        if n > m || (n == 0.0 && m == 0.0 && n.is_sign_positive()) {
            m = n;
        }
    }
    m
}

pub(super) fn math_min_result(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut m = f64::INFINITY;
    for n in values {
        if n.is_nan() {
            return f64::NAN;
        }
        if n < m || (n == 0.0 && m == 0.0 && n.is_sign_negative()) {
            m = n;
        }
    }
    m
}

pub(super) fn math_hypot_result(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut max = 0.0_f64;
    let mut scaled_sum = 0.0_f64;
    let mut any_inf = false;
    let mut any_nan = false;
    for n in values {
        if n.is_infinite() {
            any_inf = true;
        } else if n.is_nan() {
            any_nan = true;
        } else {
            let a = n.abs();
            if a > max {
                let r = if a == 0.0 { 0.0 } else { max / a };
                scaled_sum = scaled_sum * r * r + 1.0;
                max = a;
            } else if a != 0.0 {
                let r = a / max;
                scaled_sum += r * r;
            }
        }
    }
    if any_inf {
        f64::INFINITY
    } else if any_nan {
        f64::NAN
    } else if max == 0.0 {
        0.0
    } else {
        max * scaled_sum.sqrt()
    }
}

fn radix_digit(d: u32) -> char {
    if d < 10 {
        (b'0' + d as u8) as char
    } else {
        (b'a' + (d - 10) as u8) as char
    }
}

fn radix_digit_value(c: char) -> u32 {
    if c.is_ascii_digit() {
        c as u32 - '0' as u32
    } else {
        c as u32 - 'a' as u32 + 10
    }
}

fn next_double_up(x: f64) -> f64 {
    if x == 0.0 {
        return f64::from_bits(1);
    }
    f64::from_bits(x.to_bits() + 1)
}

fn radix_round_up(frac: &mut Vec<char>, int_digits: &mut Vec<char>, radix: u32) {
    while let Some(c) = frac.pop() {
        let d = radix_digit_value(c);
        if d + 1 < radix {
            frac.push(radix_digit(d + 1));
            return;
        }

    }

    let mut i = int_digits.len();
    loop {
        if i == 0 {
            int_digits.insert(0, '1');
            return;
        }
        i -= 1;
        let d = radix_digit_value(int_digits[i]);
        if d + 1 < radix {
            int_digits[i] = radix_digit(d + 1);
            return;
        }
        int_digits[i] = radix_digit(0);
    }
}

pub(super) fn number_to_radix_string(n: f64, radix: u32) -> String {
    debug_assert!((2..=36).contains(&radix));
    if n.is_nan() || n.is_infinite() || radix == 10 {
        return crate::abstract_ops::number_to_string(n);
    }
    if n == 0.0 {
        return "0".to_string();
    }

    let neg = n < 0.0;
    let mut x = n.abs();
    let mut int = x.trunc();
    x -= int;

    let mut int_digits = Vec::new();
    if int == 0.0 {
        int_digits.push('0');
    } else {
        let r = radix as f64;
        while int > 0.0 {
            let q = (int / r).floor();
            let rem = (int - q * r).round() as u32;
            int_digits.push(radix_digit(rem.min(radix - 1)));
            int = q;
        }
        int_digits.reverse();
    }

    if x != 0.0 {
        let value = n.abs();
        let mut fraction = x;
        let mut delta = (0.5 * (next_double_up(value) - value)).max(f64::from_bits(1));
        if fraction >= delta {
            let r = radix as f64;
            let mut frac_digits: Vec<char> = Vec::new();
            loop {
                fraction *= r;
                delta *= r;
                let digit = fraction.floor() as u32;
                fraction -= digit as f64;
                frac_digits.push(radix_digit(digit.min(radix - 1)));
                if (fraction > 0.5 || (fraction == 0.5 && (digit & 1) == 1))
                    && fraction + delta > 1.0
                {
                    radix_round_up(&mut frac_digits, &mut int_digits, radix);
                    break;
                }
                if fraction < delta {
                    break;
                }
            }
            let mut out = String::new();
            if neg {
                out.push('-');
            }
            out.extend(&int_digits);
            if !frac_digits.is_empty() {
                out.push('.');
                out.extend(&frac_digits);
            }
            return out;
        }
    }

    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.extend(&int_digits);
    out
}

pub(super) fn number_to_precision_string(n: f64, p: usize) -> String {
    if n == 0.0 {
        return if p == 1 {
            "0".to_string()
        } else {
            format!("0.{}", "0".repeat(p - 1))
        };
    }
    let neg = n < 0.0;
    let x = n.abs();

    let sci = exponential_with_digits_ties_away(x, p - 1);
    let (mant, exp_str) = match sci.split_once('e') {
        Some(t) => t,
        None => return format!("{n}"),
    };
    let e: i32 = exp_str.parse().unwrap_or(0);
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let body = if e < -6 || e >= p as i32 {
        let mut m = String::new();
        m.push(digits.as_bytes()[0] as char);
        if p > 1 {
            m.push('.');
            m.push_str(&digits[1..]);
        }
        let sign = if e >= 0 { "+" } else { "-" };
        format!("{m}e{sign}{}", e.abs())
    } else if e >= 0 {
        let ip = e as usize + 1;
        if ip >= p {
            format!("{}{}", digits, "0".repeat(ip - p))
        } else {
            format!("{}.{}", &digits[..ip], &digits[ip..])
        }
    } else {
        format!("0.{}{}", "0".repeat((-e - 1) as usize), digits)
    };
    if neg {
        format!("-{body}")
    } else {
        body
    }
}

pub(super) fn exponential_with_digits_ties_away(x_abs: f64, d: usize) -> String {
    let (mut digs, mut e) = exact_decimal_digits_and_exponent(x_abs);
    let keep = d + 1;
    if digs.len() > keep {
        let round_up = digs[keep] >= 5;
        digs.truncate(keep);
        if round_up {
            let mut i = keep;
            loop {
                if i == 0 {
                    digs.insert(0, 1);
                    e += 1;
                    digs.truncate(keep);
                    break;
                }
                i -= 1;
                if digs[i] == 9 {
                    digs[i] = 0;
                } else {
                    digs[i] += 1;
                    break;
                }
            }
        }
    } else {
        while digs.len() < keep {
            digs.push(0);
        }
    }
    let mut m = String::new();
    m.push((b'0' + digs[0]) as char);
    if d > 0 {
        m.push('.');
        for &dd in &digs[1..=d] {
            m.push((b'0' + dd) as char);
        }
    }
    let sign = if e >= 0 { "+" } else { "-" };
    format!("{m}e{sign}{}", e.abs())
}

fn exact_decimal_digits_and_exponent(x_abs: f64) -> (Vec<u8>, i64) {
    debug_assert!(x_abs.is_finite() && x_abs > 0.0);
    let bits = x_abs.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    let (mantissa, shift) = if biased == 0 {
        (frac, -1074)
    } else {
        (frac | (1u64 << 52), biased - 1075)
    };
    let decimal;
    let decimal_point: i64;
    if shift >= 0 {
        let mut n = crate::bigint::JsBigInt::from_u64(mantissa);
        n = n
            .shl(&crate::bigint::JsBigInt::from_i64(shift as i64))
            .unwrap_or(n);
        decimal = n.to_decimal();
        decimal_point = decimal.len() as i64;
    } else {
        let k = (-shift) as usize;
        let mut n = crate::bigint::JsBigInt::from_u64(mantissa);
        let five = crate::bigint::JsBigInt::from_u64(5);
        for _ in 0..k {
            n = n.mul(&five);
        }
        decimal = n.to_decimal();
        decimal_point = decimal.len() as i64 - k as i64;
    }
    let digits: Vec<u8> = decimal.bytes().map(|b| b - b'0').collect();
    (digits, decimal_point - 1)
}

pub(super) fn number_to_fixed_string(n: f64, digits: usize) -> String {
    let neg = n < 0.0;

    let full = format!("{:.*}", digits + 30, n.abs());
    let (int_part, frac_part) = full.split_once('.').unwrap_or((full.as_str(), ""));
    let mut int_digs: Vec<u8> = int_part.bytes().map(|b| b - b'0').collect();
    let mut frac_digs: Vec<u8> = frac_part.bytes().map(|b| b - b'0').collect();
    if frac_digs.len() > digits {
        let round_up = frac_digs[digits] >= 5;
        frac_digs.truncate(digits);
        if round_up {
            let mut carry = true;
            for d in frac_digs.iter_mut().rev() {
                if !carry {
                    break;
                }
                if *d == 9 {
                    *d = 0;
                } else {
                    *d += 1;
                    carry = false;
                }
            }
            if carry {
                for d in int_digs.iter_mut().rev() {
                    if *d == 9 {
                        *d = 0;
                    } else {
                        *d += 1;
                        carry = false;
                        break;
                    }
                }
                if carry {
                    int_digs.insert(0, 1);
                }
            }
        }
    } else {
        while frac_digs.len() < digits {
            frac_digs.push(0);
        }
    }
    let int_s: String = int_digs.iter().map(|&d| (b'0' + d) as char).collect();
    let body = if digits == 0 {
        int_s
    } else {
        let frac_s: String = frac_digs.iter().map(|&d| (b'0' + d) as char).collect();
        format!("{int_s}.{frac_s}")
    };

    if neg {
        format!("-{body}")
    } else {
        body
    }
}
