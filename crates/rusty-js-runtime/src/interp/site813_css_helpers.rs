
use super::runtime_env::cruft_env_var;
use crate::value::Value;

pub(super) fn css_site813_expected_suffix_state(pre: &[Value], post: &[Value]) -> Option<String> {
    let css = match pre.get(0)? {
        Value::String(s) => s.as_str().to_string(),
        _ => return None,
    };
    let mut expected_out = match pre.get(1)? {
        Value::String(s) => s.as_str().to_string(),
        _ => return None,
    };
    let mut ident = match pre.get(2)? {
        Value::String(s) => s.as_str().to_string(),
        _ => return None,
    };
    let mut hash = match pre.get(3)? {
        Value::Number(n) => *n as u32,
        _ => return None,
    };
    let mut p = match pre.get(5)? {
        Value::Number(n) if n.is_finite() && *n >= 0.0 => *n as usize,
        _ => return None,
    };
    let start_p = p;
    let bytes = css.as_bytes();
    let mut mapped_appends = 0usize;
    let mut delimiter_appends = 0usize;
    let mut hash_units = 0usize;
    let mut mapped_units = Vec::new();
    while p < bytes.len() {
        let ch = bytes[p];
        if ch.is_ascii_digit()
            || ch.is_ascii_uppercase()
            || ch.is_ascii_lowercase()
            || ch == b'-'
            || ch == b'_'
        {
            ident.push(ch as char);
        } else {
            if !ident.is_empty() {
                let mapped = if ident == "color" {
                    "c"
                } else if ident == "margin" {
                    "m"
                } else {
                    ident.as_str()
                };
                expected_out.push_str(mapped);
                mapped_appends += 1;
                for unit in mapped.bytes() {
                    hash = (hash ^ u32::from(unit)).wrapping_mul(16_777_619);
                    mapped_units.push(unit);
                    hash_units += 1;
                }
                ident.clear();
            }
            if ch > 32 {
                expected_out.push(ch as char);
                delimiter_appends += 1;
            }
        }
        p += 1;
    }
    let actual_out = match post.get(1)? {
        Value::String(s) => s.as_str().to_string(),
        _ => return None,
    };
    let actual_ident = match post.get(2)? {
        Value::String(s) => s.as_str().to_string(),
        _ => return None,
    };
    let actual_hash = match post.get(3)? {
        Value::Number(n) => *n as u32,
        _ => return None,
    };
    let actual_p = match post.get(5)? {
        Value::Number(n) if n.is_finite() && *n >= 0.0 => *n as usize,
        _ => return None,
    };
    let first_diff = expected_out
        .as_bytes()
        .iter()
        .zip(actual_out.as_bytes().iter())
        .position(|(expected, actual)| expected != actual)
        .or_else(|| {
            (expected_out.len() != actual_out.len())
                .then_some(expected_out.len().min(actual_out.len()))
        });
    let hash_variant_detail = if cruft_env_var("CRUFT_LEJIT_CSS_SITE813_HASH_VARIANT_PROBE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        let start_hash = match pre.get(3)? {
            Value::Number(n) => *n as u32,
            _ => return None,
        };
        let mut signed_imul_no_step_ushr = start_hash as i32;
        let mut double_mul_u32 = start_hash;
        let mut add_then_imul = start_hash;
        let mut xor_after_imul = start_hash;
        let mut low16_units = start_hash;
        for unit in &mapped_units {
            signed_imul_no_step_ushr =
                (signed_imul_no_step_ushr ^ i32::from(*unit)).wrapping_mul(16_777_619);
            double_mul_u32 =
                ((f64::from(double_mul_u32 ^ u32::from(*unit)) * 16_777_619.0) as u64) as u32;
            add_then_imul = add_then_imul
                .wrapping_add(u32::from(*unit))
                .wrapping_mul(16_777_619);
            xor_after_imul = xor_after_imul.wrapping_mul(16_777_619) ^ u32::from(*unit);
            low16_units = (low16_units ^ u32::from(*unit & 0x0f)).wrapping_mul(16_777_619);
        }
        format!(
            " hash_variants=start_hash:{start_hash} signed_no_step_ushr:{} double_mul_u32:{} add_then_imul:{} xor_after_imul:{} low16_units:{} actual_matches={}",
            signed_imul_no_step_ushr as u32,
            double_mul_u32,
            add_then_imul,
            xor_after_imul,
            low16_units,
            [
                ("expected", hash),
                ("signed_no_step_ushr", signed_imul_no_step_ushr as u32),
                ("double_mul_u32", double_mul_u32),
                ("add_then_imul", add_then_imul),
                ("xor_after_imul", xor_after_imul),
                ("low16_units", low16_units),
            ]
            .iter()
            .filter_map(|(name, value)| (*value == actual_hash).then_some(*name))
            .collect::<Vec<_>>()
            .join("|")
        )
    } else {
        String::new()
    };
    let preview = |text: &str, at: usize| -> String {
        let start = at.saturating_sub(16);
        let end = (at + 16).min(text.len());
        text.get(start..end)
            .unwrap_or("")
            .escape_debug()
            .to_string()
    };
    let diff_detail = first_diff
        .map(|idx| {
            format!(
                "first_diff={idx} expected_byte={:?} actual_byte={:?} expected_preview={:?} actual_preview={:?}",
                expected_out.as_bytes().get(idx).copied(),
                actual_out.as_bytes().get(idx).copied(),
                preview(&expected_out, idx),
                preview(&actual_out, idx)
            )
        })
        .unwrap_or_else(|| "first_diff=None".to_string());
    Some(format!(
        "start_p={start_p} expected_out_len={} actual_out_len={} expected_hash={} actual_hash={} expected_p={} actual_p={} expected_ident_len={} actual_ident_len={} mapped_appends={mapped_appends} delimiter_appends={delimiter_appends} hash_units={hash_units}{hash_variant_detail} {diff_detail}",
        expected_out.len(),
        actual_out.len(),
        hash,
        actual_hash,
        p,
        actual_p,
        ident.len(),
        actual_ident.len(),
    ))
}
