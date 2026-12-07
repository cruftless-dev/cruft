
use crate::{Runtime, Value};

pub fn message_number(n: f64) -> String {
    crate::abstract_ops::number_to_string(n)
}

pub fn inspect_string(s: &str) -> String {
    let quote = if !s.contains('\'') {
        '\''
    } else if !s.contains('"') {
        '"'
    } else if !s.contains('`') && !s.contains("${") {
        '`'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\u{b}' => out.push_str("\\v"),
            '\\' => out.push_str("\\\\"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02X}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn symbol_description(s: &str) -> String {
    let body = s.strip_prefix("@@sym:").unwrap_or(s);
    if body
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
    {
        body.split_once(':')
            .map(|(_, d)| d)
            .unwrap_or("")
            .to_string()
    } else {
        body.to_string()
    }
}

pub fn specific_type(rt: &Runtime, value: &Value) -> String {
    let typed = |ty: &str, inspected: String| -> String {
        let inspected = if inspected.chars().count() > 28 {
            let cut: String = inspected.chars().take(25).collect();
            format!("{cut}...")
        } else {
            inspected
        };
        format!("type {ty} ({inspected})")
    };
    match value {
        Value::Null => "null".to_string(),
        Value::Undefined => "undefined".to_string(),
        Value::Number(n) => {
            let shown = if *n == 0.0 && n.is_sign_negative() {
                "-0".to_string()
            } else {
                message_number(*n)
            };
            typed("number", shown)
        }
        Value::Boolean(b) => typed("boolean", b.to_string()),
        Value::BigInt(b) => typed("bigint", format!("{}n", b.to_decimal())),
        Value::String(s) => {

            let raw = s.as_str();
            let shown = if raw.chars().count() > 28 {
                format!("{}...", raw.chars().take(25).collect::<String>())
            } else {
                raw.to_string()
            };
            format!("type string ({})", inspect_string(&shown))
        }
        Value::Symbol(s) => typed(
            "symbol",
            format!("Symbol({})", symbol_description(s.as_str())),
        ),
        Value::Object(id) => {
            let id = *id;
            if rt.is_callable(value) {
                let name = match rt.object_get(id, "name") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => String::new(),
                };
                return format!("function {name}");
            }
            if let Value::Object(ctor) = rt.object_get(id, "constructor") {
                if let Value::String(name) = rt.object_get(ctor, "name") {
                    if !name.as_str().is_empty() {
                        return format!("an instance of {}", name.as_str());
                    }
                }
            }
            if rt.obj(id).proto.is_none() {
                "[Object: null prototype] {}".to_string()
            } else {
                "[Object]".to_string()
            }
        }
        #[allow(unreachable_patterns)]
        _ => String::new(),
    }
}

pub fn received_suffix(rt: &Runtime, value: Option<&Value>) -> String {
    let v = value.cloned().unwrap_or(Value::Undefined);
    format!(" Received {}", specific_type(rt, &v))
}

fn add_numeric_separator(plain: &str) -> String {
    let (sign, digits) = plain.strip_prefix('-').map_or(("", plain), |d| ("-", d));
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('_');
        }
        out.push(ch);
    }
    format!("{sign}{out}")
}

pub fn out_of_range_number(n: f64) -> String {
    if n == 0.0 && n.is_sign_negative() {
        return "-0".to_string();
    }
    let plain = message_number(n);
    if n.is_finite() && n.fract() == 0.0 && n.abs() > 4294967296.0 && !plain.contains('e') {
        return add_numeric_separator(&plain);
    }
    plain
}

pub fn out_of_range_received(rt: &Runtime, value: &Value) -> String {
    match value {
        Value::Number(n) => out_of_range_number(*n),
        Value::BigInt(b) => {
            let plain = b.to_decimal();
            let digits = plain.trim_start_matches('-');
            let big = digits.len() > 10 || (digits.len() == 10 && digits > "4294967296");
            let shown = if big {
                add_numeric_separator(&plain)
            } else {
                plain.to_string()
            };
            format!("{shown}n")
        }
        Value::String(s) => inspect_string(s.as_str()),
        other => specific_type(rt, other),
    }
}

pub fn arg_value_received(rt: &Runtime, value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Undefined => "undefined".to_string(),
        Value::Boolean(b) => b.to_string(),
        Value::Number(n) if *n == 0.0 && n.is_sign_negative() => "-0".to_string(),
        Value::Number(n) => message_number(*n),
        Value::BigInt(b) => format!("{}n", b.to_decimal()),
        Value::String(s) => inspect_string(s.as_str()),
        Value::Symbol(s) => format!("Symbol({})", symbol_description(s.as_str())),
        other => specific_type(rt, other),
    }
}
