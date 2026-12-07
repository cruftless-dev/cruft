use crate::value::Value;

pub(super) fn intl_string_locale_key(locales: &Value) -> Option<String> {
    match locales {
        Value::String(s) => Some(
            s.as_str()
                .split('-')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase(),
        ),
        _ => None,
    }
}

fn intl_combining_class_for_special_casing(ch: char) -> u8 {
    match ch {
        '\u{0300}' | '\u{0301}' | '\u{0303}' | '\u{0307}' | '\u{1D185}' => 230,
        '\u{0323}' | '\u{0325}' | '\u{101FD}' => 220,
        _ => 0,
    }
}

pub(super) fn intl_has_turkic_dot_above(chars: &[char], start: usize) -> Option<usize> {
    let mut idx = start;
    while idx < chars.len() {
        let ch = chars[idx];
        if ch == '\u{0307}' {
            return Some(idx);
        }
        match intl_combining_class_for_special_casing(ch) {
            0 | 230 => return None,
            _ => idx += 1,
        }
    }
    None
}

pub(super) fn intl_lithuanian_has_above(chars: &[char], start: usize) -> bool {
    let mut idx = start;
    while idx < chars.len() {
        match intl_combining_class_for_special_casing(chars[idx]) {
            0 => return false,
            230 => return true,
            _ => idx += 1,
        }
    }
    false
}

fn intl_is_lithuanian_soft_dotted(ch: char) -> bool {
    matches!(
        ch,
        '\u{0069}'
            | '\u{006A}'
            | '\u{012F}'
            | '\u{0249}'
            | '\u{0268}'
            | '\u{029D}'
            | '\u{02B2}'
            | '\u{03F3}'
            | '\u{0456}'
            | '\u{0458}'
            | '\u{1D62}'
            | '\u{1D96}'
            | '\u{1DA4}'
            | '\u{1DA8}'
            | '\u{1E2D}'
            | '\u{1ECB}'
            | '\u{2071}'
            | '\u{2148}'
            | '\u{2149}'
            | '\u{2C7C}'
            | '\u{1D422}'
            | '\u{1D423}'
            | '\u{1D456}'
            | '\u{1D457}'
            | '\u{1D48A}'
            | '\u{1D48B}'
            | '\u{1D4BE}'
            | '\u{1D4BF}'
            | '\u{1D4F2}'
            | '\u{1D4F3}'
            | '\u{1D526}'
            | '\u{1D527}'
            | '\u{1D55A}'
            | '\u{1D55B}'
            | '\u{1D58E}'
            | '\u{1D58F}'
            | '\u{1D5C2}'
            | '\u{1D5C3}'
            | '\u{1D5F6}'
            | '\u{1D5F7}'
            | '\u{1D62A}'
            | '\u{1D62B}'
            | '\u{1D65E}'
            | '\u{1D65F}'
            | '\u{1D692}'
            | '\u{1D693}'
    )
}

pub(super) fn intl_string_to_locale_lower(s: &str, locale: Option<&str>) -> String {
    let chars: Vec<char> = s.chars().collect();
    match locale {
        Some("tr" | "az") => {
            let mut out = String::new();
            let mut skip_dot: Option<usize> = None;
            for (idx, ch) in chars.iter().copied().enumerate() {
                if Some(idx) == skip_dot {
                    continue;
                }
                match ch {
                    '\u{0130}' => out.push('i'),
                    'I' => {
                        if let Some(dot_idx) = intl_has_turkic_dot_above(&chars, idx + 1) {
                            out.push('i');
                            skip_dot = Some(dot_idx);
                        } else {
                            out.push('\u{0131}');
                        }
                    }
                    _ => push_lower_with_final_sigma(&mut out, &chars, idx, ch),
                }
            }
            out
        }
        Some("lt") => {
            let mut out = String::new();
            for (idx, ch) in chars.iter().copied().enumerate() {
                match ch {
                    'I' | 'J' | '\u{012E}' if intl_lithuanian_has_above(&chars, idx + 1) => {
                        out.extend(ch.to_lowercase());
                        out.push('\u{0307}');
                    }
                    '\u{00CC}' => out.push_str("i\u{0307}\u{0300}"),
                    '\u{00CD}' => out.push_str("i\u{0307}\u{0301}"),
                    '\u{0128}' => out.push_str("i\u{0307}\u{0303}"),
                    _ => push_lower_with_final_sigma(&mut out, &chars, idx, ch),
                }
            }
            out
        }

        _ => s.to_lowercase(),
    }
}

pub(super) fn push_lower_with_final_sigma(out: &mut String, chars: &[char], idx: usize, ch: char) {
    if ch == '\u{03A3}' && intl_is_final_sigma_context(chars, idx) {
        out.push('\u{03C2}');
    } else {
        out.extend(ch.to_lowercase());
    }
}

fn intl_is_final_sigma_context(chars: &[char], idx: usize) -> bool {
    let mut i = idx;
    while i > 0 && intl_is_case_ignorable(chars[i - 1]) {
        i -= 1;
    }
    let has_prior_cased = i > 0 && intl_is_cased(chars[i - 1]);
    if !has_prior_cased {
        return false;
    }
    let mut j = idx + 1;
    while j < chars.len() && intl_is_case_ignorable(chars[j]) {
        j += 1;
    }
    j >= chars.len() || !intl_is_cased(chars[j])
}

fn intl_is_cased(ch: char) -> bool {
    !intl_is_case_ignorable(ch) && (ch.is_uppercase() || ch.is_lowercase())
}

fn intl_is_case_ignorable(ch: char) -> bool {
    matches!(
        ch,
        '.'
            | '\u{00AD}'
            | '\u{0345}'
            | '\u{180E}'
            | '\u{1D242}'
            | '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

pub(super) fn intl_lithuanian_dot_above_preceded_by_soft_dotted(
    chars: &[char],
    dot_idx: usize,
) -> bool {
    let mut idx = dot_idx;
    while idx > 0 {
        idx -= 1;
        let ch = chars[idx];
        if intl_is_lithuanian_soft_dotted(ch) {
            return true;
        }
        let class = intl_combining_class_for_special_casing(ch);
        if class == 0 || class == 230 {
            return false;
        }
    }
    false
}

pub(super) fn intl_string_to_locale_upper(s: &str, locale: Option<&str>) -> String {
    let chars: Vec<char> = s.chars().collect();
    match locale {
        Some("tr" | "az") => {
            let mut out = String::new();
            for ch in chars {
                match ch {
                    'i' => out.push('\u{0130}'),
                    '\u{0131}' => out.push('I'),
                    _ => out.extend(ch.to_uppercase()),
                }
            }
            out
        }
        Some("lt") => {
            let mut out = String::new();
            for (idx, ch) in chars.iter().copied().enumerate() {
                if ch == '\u{0307}'
                    && intl_lithuanian_dot_above_preceded_by_soft_dotted(&chars, idx)
                {
                    continue;
                }
                out.extend(ch.to_uppercase());
            }
            out
        }
        _ => s.chars().flat_map(|ch| ch.to_uppercase()).collect(),
    }
}
