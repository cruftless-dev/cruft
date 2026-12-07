
pub(crate) const STRING_LENGTH_PRACTICAL_CAP: usize = 536_870_888;

use super::eval_helpers::native_tostring_name_is_renderable_property_name;
use super::string_case::{
    intl_has_turkic_dot_above, intl_lithuanian_dot_above_preceded_by_soft_dotted,
    intl_lithuanian_has_above, intl_string_locale_key, push_lower_with_final_sigma,
};
use super::{Runtime, RuntimeError};
use crate::value::Value;

impl Runtime {

    fn string_find_interruptible(
        &mut self,
        subject: &str,
        needle: &str,
        start: usize,
    ) -> Result<Option<usize>, RuntimeError> {
        debug_assert!(!needle.is_empty());
        debug_assert!(subject.is_char_boundary(start));

        const POLL_BYTES: usize = 8 * 1024;
        let pattern = needle.as_bytes();
        let mut failure = Vec::new();
        failure.push(0);
        let mut matched = 0usize;
        for (index, byte) in pattern.iter().copied().enumerate().skip(1) {
            if index % POLL_BYTES == 0 {
                self.native_loop_safepoint()?;
            }
            while matched > 0 && byte != pattern[matched] {
                matched = failure[matched - 1];
            }
            if byte == pattern[matched] {
                matched += 1;
            }
            failure.push(matched);
        }

        matched = 0;
        for (relative, byte) in subject.as_bytes()[start..].iter().copied().enumerate() {
            if relative % POLL_BYTES == 0 {
                self.native_loop_safepoint()?;
            }
            while matched > 0 && byte != pattern[matched] {
                matched = failure[matched - 1];
            }
            if byte == pattern[matched] {
                matched += 1;
                if matched == pattern.len() {

                    return Ok(Some(start + relative + 1 - pattern.len()));
                }
            }
        }
        Ok(None)
    }

    fn string_last_find_interruptible(
        &mut self,
        subject: &str,
        needle: &str,
    ) -> Result<Option<usize>, RuntimeError> {
        debug_assert!(!needle.is_empty());

        const POLL_BYTES: usize = 8 * 1024;
        let pattern = needle.as_bytes();
        let mut failure = Vec::new();
        failure.push(0);
        let mut matched = 0usize;
        for (index, byte) in pattern.iter().copied().enumerate().skip(1) {
            if index % POLL_BYTES == 0 {
                self.native_loop_safepoint()?;
            }
            while matched > 0 && byte != pattern[matched] {
                matched = failure[matched - 1];
            }
            if byte == pattern[matched] {
                matched += 1;
            }
            failure.push(matched);
        }

        let mut last = None;
        matched = 0;
        for (offset, byte) in subject.as_bytes().iter().copied().enumerate() {
            if offset % POLL_BYTES == 0 {
                self.native_loop_safepoint()?;
            }
            while matched > 0 && byte != pattern[matched] {
                matched = failure[matched - 1];
            }
            if byte == pattern[matched] {
                matched += 1;
                if matched == pattern.len() {
                    last = Some(offset + 1 - pattern.len());
                    matched = failure[matched - 1];
                }
            }
        }
        Ok(last)
    }

    fn string_equal_interruptible(
        &mut self,
        left: &str,
        right: &str,
    ) -> Result<bool, RuntimeError> {
        if left.len() != right.len() {
            return Ok(false);
        }
        const POLL_BYTES: usize = 8 * 1024;
        for (offset, (left, right)) in left
            .as_bytes()
            .iter()
            .copied()
            .zip(right.as_bytes().iter().copied())
            .enumerate()
        {
            if offset % POLL_BYTES == 0 {
                self.native_loop_safepoint()?;
            }
            if left != right {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn string_code_units_equal_interruptible(
        &mut self,
        left: &[u16],
        right: &[u16],
    ) -> Result<bool, RuntimeError> {
        if left.len() != right.len() {
            return Ok(false);
        }
        const POLL_UNITS: usize = 8 * 1024;
        for (offset, (left, right)) in left.iter().zip(right.iter()).enumerate() {
            if offset % POLL_UNITS == 0 {
                self.native_loop_safepoint()?;
            }
            if left != right {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn string_uppercase_wellformed_interruptible(
        &mut self,
        js: &crate::value::JsString,
    ) -> Option<Result<crate::value::JsString, RuntimeError>> {
        let source = js.as_wellformed()?;
        let mut out = String::with_capacity(source.len());
        for (offset, ch) in source.char_indices() {
            if offset & 0x1FFF == 0 {
                if let Err(error) = self.native_loop_safepoint() {
                    return Some(Err(error));
                }
            }
            out.extend(ch.to_uppercase());
        }
        Some(Ok(crate::value::JsString::from(out)))
    }

    fn string_lowercase_wellformed_interruptible(
        &mut self,
        js: &crate::value::JsString,
    ) -> Option<Result<crate::value::JsString, RuntimeError>> {
        let source = js.as_wellformed()?;
        let mut chars = Vec::new();
        for (offset, ch) in source.char_indices() {
            if offset & 0x1FFF == 0 {
                if let Err(error) = self.native_loop_safepoint() {
                    return Some(Err(error));
                }
            }
            chars.push(ch);
        }
        let mut out = String::with_capacity(source.len());
        for (index, ch) in chars.iter().copied().enumerate() {
            if index & 0x1FFF == 0 {
                if let Err(error) = self.native_loop_safepoint() {
                    return Some(Err(error));
                }
            }
            push_lower_with_final_sigma(&mut out, &chars, index, ch);
        }
        Some(Ok(crate::value::JsString::from(out)))
    }

    fn string_case_wtf16_interruptible(
        &mut self,
        js: &crate::value::JsString,
        upper: bool,
    ) -> Result<crate::value::JsString, RuntimeError> {
        debug_assert!(js.as_wellformed().is_none());
        let units = js.code_units();
        let mut out = Vec::with_capacity(units.len());
        let mut run = Vec::new();

        let flush_run = |runtime: &mut Self,
                         run: &mut Vec<char>,
                         out: &mut Vec<u16>|
         -> Result<(), RuntimeError> {
            if upper {
                for (index, ch) in run.iter().copied().enumerate() {
                    if index & 0x1FFF == 0 {
                        runtime.native_loop_safepoint()?;
                    }
                    for mapped in ch.to_uppercase() {
                        let mut encoded = [0; 2];
                        out.extend(mapped.encode_utf16(&mut encoded).iter().copied());
                    }
                }
            } else {
                let mut mapped = String::new();
                for (index, ch) in run.iter().copied().enumerate() {
                    if index & 0x1FFF == 0 {
                        runtime.native_loop_safepoint()?;
                    }
                    push_lower_with_final_sigma(&mut mapped, run, index, ch);
                }
                for (index, unit) in mapped.encode_utf16().enumerate() {
                    if index & 0x1FFF == 0 {
                        runtime.native_loop_safepoint()?;
                    }
                    out.push(unit);
                }
            }
            run.clear();
            Ok(())
        };

        let mut index = 0;
        while index < units.len() {
            if index & 0x1FFF == 0 {
                self.native_loop_safepoint()?;
            }
            let unit = units[index];
            if (0xD800..=0xDBFF).contains(&unit) {
                if let Some(&low) = units.get(index + 1) {
                    if (0xDC00..=0xDFFF).contains(&low) {
                        let scalar =
                            0x10000 + (((unit as u32) - 0xD800) << 10) + ((low as u32) - 0xDC00);
                        if let Some(ch) = char::from_u32(scalar) {
                            run.push(ch);
                            index += 2;
                            continue;
                        }
                    }
                }
                flush_run(self, &mut run, &mut out)?;
                out.push(unit);
                index += 1;
                continue;
            }
            if (0xDC00..=0xDFFF).contains(&unit) {
                flush_run(self, &mut run, &mut out)?;
                out.push(unit);
                index += 1;
                continue;
            }
            if let Some(ch) = char::from_u32(unit as u32) {
                run.push(ch);
            } else {
                flush_run(self, &mut run, &mut out)?;
                out.push(unit);
            }
            index += 1;
        }
        flush_run(self, &mut run, &mut out)?;
        Ok(crate::value::JsString::from_code_units(out))
    }

    fn string_locale_case_interruptible(
        &mut self,
        source: &str,
        locale: Option<&str>,
        upper: bool,
    ) -> Result<String, RuntimeError> {
        let mut chars = Vec::new();
        for (offset, ch) in source.char_indices() {
            if offset & 0x1FFF == 0 {
                self.native_loop_safepoint()?;
            }
            chars.push(ch);
        }
        let mut out = String::with_capacity(source.len());
        let mut skip_dot = None;
        for (index, ch) in chars.iter().copied().enumerate() {
            if index & 0x1FFF == 0 {
                self.native_loop_safepoint()?;
            }
            if upper {
                match locale {
                    Some("tr" | "az") => match ch {
                        'i' => out.push('\u{0130}'),
                        '\u{0131}' => out.push('I'),
                        _ => out.extend(ch.to_uppercase()),
                    },
                    Some("lt")
                        if ch == '\u{0307}'
                            && intl_lithuanian_dot_above_preceded_by_soft_dotted(&chars, index) => {
                    }
                    _ => out.extend(ch.to_uppercase()),
                }
            } else {
                if Some(index) == skip_dot {
                    continue;
                }
                match locale {
                    Some("tr" | "az") => match ch {
                        '\u{0130}' => out.push('i'),
                        'I' => {
                            if let Some(dot) = intl_has_turkic_dot_above(&chars, index + 1) {
                                out.push('i');
                                skip_dot = Some(dot);
                            } else {
                                out.push('\u{0131}');
                            }
                        }
                        _ => push_lower_with_final_sigma(&mut out, &chars, index, ch),
                    },
                    Some("lt") => match ch {
                        'I' | 'J' | '\u{012E}' if intl_lithuanian_has_above(&chars, index + 1) => {
                            out.extend(ch.to_lowercase());
                            out.push('\u{0307}');
                        }
                        '\u{00CC}' => out.push_str("i\u{0307}\u{0300}"),
                        '\u{00CD}' => out.push_str("i\u{0307}\u{0301}"),
                        '\u{0128}' => out.push_str("i\u{0307}\u{0303}"),
                        _ => push_lower_with_final_sigma(&mut out, &chars, index, ch),
                    },
                    _ => push_lower_with_final_sigma(&mut out, &chars, index, ch),
                }
            }
        }
        Ok(out)
    }

    fn string_is_well_formed_interruptible(&mut self, units: &[u16]) -> Result<bool, RuntimeError> {
        let mut index = 0;
        while index < units.len() {
            if index & 0x1FFF == 0 {
                self.native_loop_safepoint()?;
            }
            let unit = units[index];
            if (0xD800..=0xDBFF).contains(&unit) {
                if index + 1 >= units.len() || !(0xDC00..=0xDFFF).contains(&units[index + 1]) {
                    return Ok(false);
                }
                index += 2;
            } else if (0xDC00..=0xDFFF).contains(&unit) {
                return Ok(false);
            } else {
                index += 1;
            }
        }
        Ok(true)
    }

    fn string_to_well_formed_interruptible(
        &mut self,
        units: &[u16],
    ) -> Result<crate::value::JsString, RuntimeError> {
        let mut out = Vec::with_capacity(units.len());
        let mut index = 0;
        while index < units.len() {
            if index & 0x1FFF == 0 {
                self.native_loop_safepoint()?;
            }
            let unit = units[index];
            if (0xD800..=0xDBFF).contains(&unit)
                && index + 1 < units.len()
                && (0xDC00..=0xDFFF).contains(&units[index + 1])
            {
                out.push(unit);
                out.push(units[index + 1]);
                index += 2;
            } else {
                out.push(if (0xD800..=0xDFFF).contains(&unit) {
                    0xFFFD
                } else {
                    unit
                });
                index += 1;
            }
        }
        Ok(crate::value::JsString::from_code_units(out))
    }

    fn string_append_interruptible(
        &mut self,
        out: &mut String,
        source: &str,
    ) -> Result<(), RuntimeError> {
        const CHUNK_BYTES: usize = 8 * 1024;
        let mut start = 0;
        while start < source.len() {
            self.native_loop_safepoint()?;
            let mut end = (start + CHUNK_BYTES).min(source.len());
            while end > start && !source.is_char_boundary(end) {
                end -= 1;
            }
            debug_assert!(end > start);
            out.push_str(&source[start..end]);
            start = end;
        }
        Ok(())
    }

    fn string_utf16_length_interruptible(&mut self, source: &str) -> Result<usize, RuntimeError> {
        const POLL_BYTES: usize = 8 * 1024;
        let mut units = 0usize;
        for (offset, ch) in source.char_indices() {
            if offset % POLL_BYTES == 0 {
                self.native_loop_safepoint()?;
            }
            units += ch.len_utf16();
        }
        Ok(units)
    }

    fn string_native_owner_admission(&mut self, source: &str) -> Result<(), RuntimeError> {
        const POLL_BYTES: usize = 8 * 1024;
        for _ in (0..source.len()).step_by(POLL_BYTES) {
            self.native_loop_safepoint()?;
        }
        Ok(())
    }

    pub(super) fn symbol_display_description(symbol_storage: &str) -> String {
        let body = symbol_storage
            .strip_prefix("@@sym:")
            .unwrap_or(symbol_storage);
        let starts_with_digit = body
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false);
        if starts_with_digit {
            match body.split_once(':') {
                Some((_, d)) => d.to_string(),
                None => String::new(),
            }
        } else {
            body.to_string()
        }
    }

    pub(super) fn native_function_to_string_result(name: &str) -> Value {
        let text = if native_tostring_name_is_renderable_property_name(name) {
            format!("function {}() {{ [native code] }}", name)
        } else {
            "function () { [native code] }".to_string()
        };
        Value::String(std::rc::Rc::new(crate::value::JsString::from(text)))
    }

    pub fn function_proto_to_string_via(&mut self) -> Result<Value, RuntimeError> {
        let this = self.current_this();

        let mut id = match &this {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Function.prototype.toString: not a function".into(),
                ))
            }
        };
        let proxy_to_string = matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::Proxy(_)
        );
        let mut hops = 0;
        while let crate::value::InternalKind::Proxy(p) = &self.obj(id).internal_kind {
            id = p.target;
            hops += 1;
            if hops > 32 {
                return Err(RuntimeError::TypeError(
                    "Function.prototype.toString: proxy chain too deep".into(),
                ));
            }
        }
        if proxy_to_string {
            if !self.is_callable(&Value::Object(id)) {
                return Err(RuntimeError::TypeError(
                    "Function.prototype.toString: not a function".into(),
                ));
            }
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from("function () { [native code] }".to_string()),
            )));
        }

        if let Value::String(source) = self.object_get(id, "__cruft_source_text") {
            return Ok(Value::String(source));
        }

        if let crate::value::InternalKind::Closure(c) = &self.obj(id).internal_kind {
            if let Some(src) = &c.proto.proto_rc().source_text {
                return Ok(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from(src.clone()),
                )));
            }
        }
        let name = match &self.obj(id).internal_kind {
            crate::value::InternalKind::Function(f) => f.name.clone(),
            crate::value::InternalKind::Closure(c) => c.proto.metadata().display_name,
            crate::value::InternalKind::BoundFunction(_) => String::new(),
            _ => {
                return Err(RuntimeError::TypeError(
                    "Function.prototype.toString: not a function".into(),
                ))
            }
        };
        Ok(Self::native_function_to_string_result(&name))
    }

    pub fn string_proto_split_via(
        &mut self,
        this: &Value,
        separator: &Value,
        limit: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        if let Value::Object(rx_id) = separator {
            let split_method = self.read_property(*rx_id, "@@split")?;
            if matches!(split_method, Value::Object(_)) {
                let s = self.to_string_strict(this)?;
                return self.call_function(
                    split_method,
                    separator.clone(),
                    vec![
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(s))),
                        limit.clone(),
                    ],
                );
            }
        }
        let s = self.to_string_strict(this)?;
        let limit_n = match limit {
            Value::Undefined => u32::MAX,
            v => {
                let n = self.coerce_to_number(v)?;
                if n.is_nan() || n <= 0.0 {
                    0
                } else {
                    n as u32
                }
            }
        };
        let out = self.alloc_object(crate::value::Object::new_array());
        if limit_n == 0 {
            self.object_set(out, "length".into(), Value::Number(0.0));
            return Ok(Value::Object(out));
        }
        let mut parts: Vec<String> = match separator {
            Value::Undefined => vec![s.clone()],
            _ => {
                let sep = self.to_string_strict(separator)?;
                if sep.is_empty() {
                    if s.is_empty() {
                        self.object_set(out, "length".into(), Value::Number(0.0));
                        return Ok(Value::Object(out));
                    }

                    let js = self.to_js_string_strict(this)?;
                    let units = js.code_units();
                    let n = (units.len() as u32).min(limit_n) as usize;
                    for (i, u) in units.iter().take(n).enumerate() {
                        self.native_loop_safepoint()?;
                        let us = crate::value::JsString::from_code_units(vec![*u]);
                        self.object_set(out, i.to_string(), Value::String(std::rc::Rc::new(us)));
                    }
                    self.object_set(out, "length".into(), Value::Number(n as f64));
                    return Ok(Value::Object(out));
                } else if s.is_empty() {
                    vec![s.clone()]
                } else {
                    let mut count = 0usize;
                    for part in s.split(&sep).take(limit_n as usize) {
                        self.native_loop_safepoint()?;
                        self.object_set(
                            out,
                            count.to_string(),
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(part))),
                        );
                        count += 1;
                    }
                    self.object_set(out, "length".into(), Value::Number(count as f64));
                    return Ok(Value::Object(out));
                }
            }
        };
        if (parts.len() as u32) > limit_n {
            parts.truncate(limit_n as usize);
        }
        for (i, p) in parts.iter().enumerate() {
            self.native_loop_safepoint()?;
            self.object_set(
                out,
                i.to_string(),
                Value::String(std::rc::Rc::new(crate::value::JsString::from(p.clone()))),
            );
        }
        self.object_set(out, "length".into(), Value::Number(parts.len() as f64));
        Ok(Value::Object(out))
    }

    pub fn string_proto_replace_via(
        &mut self,
        this: &Value,
        search: &Value,
        replacement: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let s = self.to_string_strict(this)?;
        if let Value::Object(rx_id) = search {
            let replace_method = self.read_property(*rx_id, "@@replace")?;
            if matches!(replace_method, Value::Object(_)) {
                return self.call_function(
                    replace_method,
                    search.clone(),
                    vec![
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(s))),
                        replacement.clone(),
                    ],
                );
            }
        }
        let needle = self.to_string_strict(search)?;
        if self.is_callable(replacement) {
            let match_offset = if needle.is_empty() {
                Some(0)
            } else {
                self.string_find_interruptible(&s, &needle, 0)?
            };
            return match match_offset {
                Some(byte_off) => {
                    let pos = self.string_utf16_length_interruptible(&s[..byte_off])? as f64;
                    let r = self.call_function(
                        replacement.clone(),
                        Value::Undefined,
                        vec![
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                                needle.clone(),
                            ))),
                            Value::Number(pos),
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                                s.clone(),
                            ))),
                        ],
                    )?;
                    let repl_str = self.to_string_strict(&r)?;
                    let mut out = String::with_capacity(s.len());
                    self.string_append_interruptible(&mut out, &s[..byte_off])?;
                    self.string_append_interruptible(&mut out, &repl_str)?;
                    self.string_append_interruptible(&mut out, &s[byte_off + needle.len()..])?;
                    Ok(Value::String(std::rc::Rc::new(
                        crate::value::JsString::from(out),
                    )))
                }
                None => Ok(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from(s),
                ))),
            };
        }
        let repl = self.to_string_strict(replacement)?;

        let match_offset = if needle.is_empty() {
            Some(0)
        } else {
            self.string_find_interruptible(&s, &needle, 0)?
        };
        match match_offset {
            Some(byte_off) => {
                let before = &s[..byte_off];
                let after = &s[byte_off + needle.len()..];
                let substituted = process_replacement_substitution(&repl, &needle, before, after);
                let mut out = String::with_capacity(s.len() + substituted.len());
                self.string_append_interruptible(&mut out, before)?;
                self.string_append_interruptible(&mut out, &substituted)?;
                self.string_append_interruptible(&mut out, after)?;
                Ok(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from(out),
                )))
            }
            None => Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(s),
            ))),
        }
    }

    pub fn string_proto_replace_all_via(
        &mut self,
        this: &Value,
        search: &Value,
        replacement: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let s = self.to_string_strict(this)?;
        if let Value::Object(rx_id) = search {
            let replace_method = self.read_property(*rx_id, "@@replace")?;
            if matches!(replace_method, Value::Object(_)) {
                return self.call_function(
                    replace_method,
                    search.clone(),
                    vec![
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(s))),
                        replacement.clone(),
                    ],
                );
            }
        }
        let needle = self.to_string_strict(search)?;
        if self.is_callable(replacement) {
            let mut out = String::with_capacity(s.len());
            if needle.is_empty() {

                let source =
                    Value::String(std::rc::Rc::new(crate::value::JsString::from(s.clone())));
                let mut cur = 0usize;
                let mut utf16_pos = 0usize;
                loop {
                    self.native_loop_safepoint()?;
                    let r = self.call_function(
                        replacement.clone(),
                        Value::Undefined,
                        vec![
                            Value::String(std::rc::Rc::new(crate::value::JsString::from(""))),
                            Value::Number(utf16_pos as f64),
                            source.clone(),
                        ],
                    )?;
                    let repl_str = self.to_string_strict(&r)?;
                    self.string_append_interruptible(&mut out, &repl_str)?;
                    if cur == s.len() {
                        break;
                    }
                    let next = s[cur..]
                        .chars()
                        .next()
                        .map(|ch| cur + ch.len_utf8())
                        .expect("nonempty suffix has a character");
                    self.string_append_interruptible(&mut out, &s[cur..next])?;
                    utf16_pos += s[cur..next].chars().next().unwrap().len_utf16();
                    cur = next;
                }
                return Ok(Value::String(std::rc::Rc::new(
                    crate::value::JsString::from(out),
                )));
            }
            let mut cur = 0usize;
            while let Some(byte_off) = self.string_find_interruptible(&s, &needle, cur)? {
                self.string_append_interruptible(&mut out, &s[cur..byte_off])?;
                let pos = self.string_utf16_length_interruptible(&s[..byte_off])? as f64;
                let r = self.call_function(
                    replacement.clone(),
                    Value::Undefined,
                    vec![
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(
                            needle.clone(),
                        ))),
                        Value::Number(pos),
                        Value::String(std::rc::Rc::new(crate::value::JsString::from(s.clone()))),
                    ],
                )?;
                let repl_str = self.to_string_strict(&r)?;
                self.string_append_interruptible(&mut out, &repl_str)?;
                cur = byte_off + needle.len();
            }
            self.string_append_interruptible(&mut out, &s[cur..])?;
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(out),
            )));
        }
        let repl = self.to_string_strict(replacement)?;
        if needle.is_empty() {

            let mut out = String::with_capacity(s.len().saturating_add(repl.len()));
            let mut cur = 0usize;
            loop {
                self.native_loop_safepoint()?;
                if repl.contains('$') {
                    let substituted =
                        process_replacement_substitution(&repl, "", &s[..cur], &s[cur..]);
                    self.string_append_interruptible(&mut out, &substituted)?;
                } else {
                    self.string_append_interruptible(&mut out, &repl)?;
                }
                if cur == s.len() {
                    break;
                }
                let next = s[cur..]
                    .chars()
                    .next()
                    .map(|ch| cur + ch.len_utf8())
                    .expect("nonempty suffix has a character");
                self.string_append_interruptible(&mut out, &s[cur..next])?;
                cur = next;
            }
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(out),
            )));
        }

        let mut out = String::with_capacity(s.len());
        let mut cur = 0usize;
        while let Some(byte_off) = self.string_find_interruptible(&s, &needle, cur)? {
            let before = &s[..byte_off];
            let after = &s[byte_off + needle.len()..];
            self.string_append_interruptible(&mut out, &s[cur..byte_off])?;
            let substituted = process_replacement_substitution(&repl, &needle, before, after);
            self.string_append_interruptible(&mut out, &substituted)?;
            cur = byte_off + needle.len();
        }
        self.string_append_interruptible(&mut out, &s[cur..])?;
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(out),
        )))
    }

    pub fn string_proto_code_point_at_via(
        &mut self,
        this: &Value,
        pos: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        let i_n = match pos {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        Ok(code_point_at_number_arg(&js, i_n))
    }

    pub fn string_proto_at_via(
        &mut self,
        this: &Value,
        index: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        let len = js.len_utf16() as i64;
        let i_n = match index {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        let i = i_n as i64;
        let idx = if i < 0 { len + i } else { i };
        if idx < 0 || idx >= len {
            return Ok(Value::Undefined);
        }
        Ok(Value::String(std::rc::Rc::new(
            js.code_unit_as_string(idx as usize).unwrap(),
        )))
    }

    pub fn string_proto_normalize_via(
        &mut self,
        this: &Value,
        form: &Value,
    ) -> Result<Value, RuntimeError> {

        self.require_object_coercible(this)?;

        let s = self.to_string_strict(this)?;

        let f = if matches!(form, Value::Undefined) {
            "NFC".to_string()
        } else {
            self.to_string_strict(form)?
        };

        let form = match rusty_js_ucd_tables::NormalizationForm::parse(f.as_str()) {
            Some(form) => form,
            None => {
                return Err(RuntimeError::RangeError(
                    "The normalization form should be one of NFC, NFD, NFKC, NFKD.".into(),
                ));
            }
        };

        for _ in (0..s.len()).step_by(8192) {
            self.native_loop_safepoint()?;
        }
        let normalized = rusty_js_ucd_tables::normalize_str(&s, form);

        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(normalized),
        )))
    }

    pub fn string_proto_locale_compare_via(
        &mut self,
        this: &Value,
        that: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let a = self.to_string_strict(this)?;
        let b = self.to_string_strict(that)?;
        self.string_native_owner_admission(&a)?;
        self.string_native_owner_admission(&b)?;
        Ok(Value::Number(match a.cmp(&b) {
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Equal => 0.0,
            std::cmp::Ordering::Greater => 1.0,
        }))
    }

    pub fn is_regexp_like_via(&mut self, v: &Value) -> Result<bool, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => return Ok(false),
        };
        let match_key = match self.global_get("Symbol") {
            Value::Object(sym) => match self.object_get(sym, "match") {
                Value::Symbol(rc) => crate::value::PropertyKey::Symbol(rc),
                _ => crate::value::PropertyKey::String("@@match".to_string()),
            },
            _ => crate::value::PropertyKey::String("@@match".to_string()),
        };
        let matcher = self.spec_get_pk(id, &match_key)?;
        match matcher {
            Value::Undefined => Ok(matches!(
                self.obj(id).internal_kind,
                crate::value::InternalKind::RegExp(_)
            )),
            _ => Ok(crate::abstract_ops::to_boolean(&matcher)),
        }
    }

    pub fn string_proto_slice_via(
        &mut self,
        this: &Value,
        start: &Value,
        end: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;

        let js = self.to_js_string_strict(this)?;
        let len = js.len_utf16() as i64;
        let start_n = match start {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        let end_n = match end {
            Value::Undefined => len as f64,
            v => self.coerce_to_number(v)?,
        };
        let from = {
            let i = start_n as i64;
            if i < 0 {
                (len + i).max(0)
            } else {
                i.min(len)
            }
        };
        let to = {
            let i = end_n as i64;
            if i < 0 {
                (len + i).max(0)
            } else {
                i.min(len)
            }
        };
        if to <= from {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(String::new()),
            )));
        }
        let out = string_code_unit_range(&js, from as usize, to as usize);
        Ok(Value::String(std::rc::Rc::new(out)))
    }

    pub fn string_proto_substring_via(
        &mut self,
        this: &Value,
        a: &Value,
        b: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;

        let js = self.to_js_string_strict(this)?;
        let len = js.code_unit_len() as i64;
        let a_n = match a {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        let b_n = match b {
            Value::Undefined => len as f64,
            v => self.coerce_to_number(v)?,
        };
        let mut lo = (a_n as i64).clamp(0, len);
        let mut hi = (b_n as i64).clamp(0, len);
        if lo > hi {
            std::mem::swap(&mut lo, &mut hi);
        }
        if lo == hi {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(String::new()),
            )));
        }
        let out = string_code_unit_range(&js, lo as usize, hi as usize);
        Ok(Value::String(std::rc::Rc::new(out)))
    }

    pub fn string_proto_substr_via(
        &mut self,
        this: &Value,
        start: &Value,
        count: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        let len = js.code_unit_len() as i64;
        let mut from = match start {
            Value::Undefined => 0,
            v => self.coerce_to_number(v)? as i64,
        };
        if from < 0 {
            from = (len + from).max(0);
        }
        let from = from.min(len) as usize;
        let count_n = match count {
            Value::Undefined => (len - from as i64) as f64,
            v => self.coerce_to_number(v)?,
        };
        let n = (count_n as i64).max(0) as usize;
        let to = (from + n).min(len as usize);
        if from == to {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(String::new()),
            )));
        }
        let out = string_code_unit_range(&js, from, to);
        Ok(Value::String(std::rc::Rc::new(out)))
    }

    pub fn string_proto_index_of_via(
        &mut self,
        this: &Value,
        search: &Value,
        position: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        let needle_js = self.to_js_string_strict(search)?;

        if js.is_ascii() && needle_js.is_ascii() {
            let s = js.as_bytes();
            let needle = needle_js.as_bytes();
            let start = if matches!(position, Value::Undefined) {
                0usize
            } else {
                let n = self.coerce_to_number(position)?;
                if n.is_nan() || n <= 0.0 {
                    0
                } else if n >= s.len() as f64 {
                    s.len()
                } else {
                    n as usize
                }
            };
            if needle.is_empty() {
                return Ok(Value::Number(start as f64));
            }
            if needle.len() > s.len().saturating_sub(start) {
                return Ok(Value::Number(-1.0));
            }
            return Ok(
                match self.string_find_interruptible(js.as_str(), needle_js.as_str(), start)? {
                    Some(offset) => Value::Number(offset as f64),
                    None => Value::Number(-1.0),
                },
            );
        }
        let s = js.as_str();
        let needle = needle_js.as_str();
        let code_unit_count = utf16_code_unit_len(s);
        let start_char = if matches!(position, Value::Undefined) {
            0usize
        } else {
            let n = self.coerce_to_number(position)?;
            if n.is_nan() || n <= 0.0 {
                0
            } else if n >= code_unit_count as f64 {
                code_unit_count
            } else {
                n as usize
            }
        };

        let mut start_byte = s.len();
        let mut units_seen = 0usize;
        for (byte, ch) in s.char_indices() {
            self.native_loop_safepoint()?;
            if units_seen >= start_char {
                start_byte = byte;
                break;
            }
            units_seen += ch.len_utf16();
            if units_seen > start_char {
                start_byte = byte + ch.len_utf8();
                break;
            }
        }
        match self.string_find_interruptible(s, needle, start_byte)? {
            Some(abs_byte) => Ok(Value::Number(utf16_code_unit_len(&s[..abs_byte]) as f64)),
            None => Ok(Value::Number(-1.0)),
        }
    }

    pub fn string_proto_last_index_of_via(
        &mut self,
        this: &Value,
        search: &Value,
        position: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let s = self.to_string_strict(this)?;
        let needle = self.to_string_strict(search)?;
        let len = utf16_code_unit_len(&s);

        let num = match position {
            Value::Undefined => f64::NAN,
            v => self.coerce_to_number(v)?,
        };
        let end_char = if num.is_nan() {
            len
        } else {
            let p = num.trunc();
            if p <= 0.0 {
                0
            } else {
                (p as usize).min(len)
            }
        };
        let needle_len = utf16_code_unit_len(&needle);
        if needle_len == 0 {
            return Ok(Value::Number(end_char as f64));
        }
        let window_end_char = (end_char + needle_len).min(len);
        let window_end_byte = string_byte_offset_at_utf16(&s, window_end_char);
        match self.string_last_find_interruptible(&s[..window_end_byte], &needle)? {
            Some(byte_off) => Ok(Value::Number(utf16_code_unit_len(&s[..byte_off]) as f64)),
            None => Ok(Value::Number(-1.0)),
        }
    }

    pub fn string_proto_includes_via(
        &mut self,
        this: &Value,
        search: &Value,
        position: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        if self.is_regexp_like_via(search)? {
            return Err(RuntimeError::TypeError(
                "String.prototype.includes: searchString cannot be a RegExp".into(),
            ));
        }
        let s = self.to_string_strict(this)?;
        let needle = self.to_string_strict(search)?;
        let len = utf16_code_unit_len(&s);
        let start_char =
            string_position_clamped(position, len, 0, |value| self.coerce_to_number(value))?;
        let start_byte = string_byte_offset_at_utf16(&s, start_char);
        if needle.is_empty() {
            return Ok(Value::Boolean(true));
        }
        Ok(Value::Boolean(
            self.string_find_interruptible(&s, &needle, start_byte)?
                .is_some(),
        ))
    }

    pub fn string_proto_starts_with_via(
        &mut self,
        this: &Value,
        search: &Value,
        position: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        if self.is_regexp_like_via(search)? {
            return Err(RuntimeError::TypeError(
                "String.prototype.startsWith: searchString cannot be a RegExp".into(),
            ));
        }
        let subject = self.to_js_string_strict(this)?;
        let needle = self.to_js_string_strict(search)?;
        let len = subject.code_unit_len();
        let start_unit =
            string_position_clamped(position, len, 0, |value| self.coerce_to_number(value))?;
        let subject_units = subject.code_units();
        let needle_units = needle.code_units();
        let Some(end_unit) = start_unit.checked_add(needle_units.len()) else {
            return Ok(Value::Boolean(false));
        };
        if end_unit > subject_units.len() {
            return Ok(Value::Boolean(false));
        }
        Ok(Value::Boolean(self.string_code_units_equal_interruptible(
            &subject_units[start_unit..end_unit],
            needle_units.as_ref(),
        )?))
    }

    pub fn string_proto_ends_with_via(
        &mut self,
        this: &Value,
        search: &Value,
        position: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        if self.is_regexp_like_via(search)? {
            return Err(RuntimeError::TypeError(
                "String.prototype.endsWith: searchString cannot be a RegExp".into(),
            ));
        }
        let s = self.to_string_strict(this)?;
        let needle = self.to_string_strict(search)?;
        let len = utf16_code_unit_len(&s);
        let end_char =
            string_position_clamped(position, len, len, |value| self.coerce_to_number(value))?;
        let end_byte = string_byte_offset_at_utf16(&s, end_char);
        let Some(start_byte) = end_byte.checked_sub(needle.len()) else {
            return Ok(Value::Boolean(false));
        };
        if !s.is_char_boundary(start_byte) {
            return Ok(Value::Boolean(false));
        }
        Ok(Value::Boolean(self.string_equal_interruptible(
            &s[start_byte..end_byte],
            &needle,
        )?))
    }

    fn es_trim_bounds_interruptible(
        &mut self,
        subject: &str,
        trim_start: bool,
        trim_end: bool,
    ) -> Result<(usize, usize), RuntimeError> {
        let mut start = 0;
        if trim_start {
            for (index, ch) in subject.char_indices() {
                if index & 0x1FFF == 0 {
                    self.native_loop_safepoint()?;
                }
                if !is_es_whitespace_or_lineterm(ch) {
                    start = index;
                    break;
                }
                start = subject.len();
            }
        }
        let mut end = subject.len();
        if trim_end {
            for (index, ch) in subject.char_indices().rev() {
                if index & 0x1FFF == 0 {
                    self.native_loop_safepoint()?;
                }
                if !is_es_whitespace_or_lineterm(ch) {
                    end = index + ch.len_utf8();
                    break;
                }
                end = 0;
            }
        }
        Ok((start.min(end), end.max(start.min(end))))
    }

    pub fn string_proto_trim_via(&mut self, this: &Value) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        if js.is_well_formed() {
            let (start, end) = self.es_trim_bounds_interruptible(js.as_str(), true, true)?;
            let result = crate::value::JsString::slice_wellformed(js, start, end)
                .expect("well-formed trim bounds preserve UTF-8 boundaries");
            return Ok(Value::String(std::rc::Rc::new(result)));
        }
        let s = self.to_string_strict(this)?;
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(es_trim(s.as_str())),
        )))
    }

    pub fn string_proto_trim_start_via(&mut self, this: &Value) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        if js.is_well_formed() {
            let (start, end) = self.es_trim_bounds_interruptible(js.as_str(), true, false)?;
            let result = crate::value::JsString::slice_wellformed(js, start, end)
                .expect("well-formed trim bounds preserve UTF-8 boundaries");
            return Ok(Value::String(std::rc::Rc::new(result)));
        }
        let s = self.to_string_strict(this)?;
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(es_trim_start(s.as_str()).to_string()),
        )))
    }

    pub fn string_proto_trim_end_via(&mut self, this: &Value) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        if js.is_well_formed() {
            let (start, end) = self.es_trim_bounds_interruptible(js.as_str(), false, true)?;
            let result = crate::value::JsString::slice_wellformed(js, start, end)
                .expect("well-formed trim bounds preserve UTF-8 boundaries");
            return Ok(Value::String(std::rc::Rc::new(result)));
        }
        let s = self.to_string_strict(this)?;
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(es_trim_end(s.as_str()).to_string()),
        )))
    }

    pub fn string_proto_is_well_formed_via(&mut self, this: &Value) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        Ok(Value::Boolean(self.string_is_well_formed_interruptible(
            js.code_units().as_ref(),
        )?))
    }

    pub fn string_proto_to_well_formed_via(&mut self, this: &Value) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        Ok(Value::String(std::rc::Rc::new(
            self.string_to_well_formed_interruptible(js.code_units().as_ref())?,
        )))
    }

    pub fn string_proto_to_lower_case_via(&mut self, this: &Value) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        if let Some(mapped) = self.string_lowercase_wellformed_interruptible(&js) {
            return Ok(Value::String(std::rc::Rc::new(mapped?)));
        }
        Ok(Value::String(std::rc::Rc::new(
            self.string_case_wtf16_interruptible(&js, false)?,
        )))
    }

    pub fn string_proto_to_upper_case_via(&mut self, this: &Value) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        if let Some(mapped) = self.string_uppercase_wellformed_interruptible(&js) {
            return Ok(Value::String(std::rc::Rc::new(mapped?)));
        }
        Ok(Value::String(std::rc::Rc::new(
            self.string_case_wtf16_interruptible(&js, true)?,
        )))
    }

    pub fn string_proto_to_locale_lower_case_via(
        &mut self,
        this: &Value,
        locales: &Value,
    ) -> Result<Value, RuntimeError> {
        self.validate_intl_locale_list(locales)?;
        self.require_object_coercible(this)?;
        let s = self.to_string_strict(this)?;
        let locale = intl_string_locale_key(locales);
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(self.string_locale_case_interruptible(
                &s,
                locale.as_deref(),
                false,
            )?),
        )))
    }

    pub fn string_proto_to_locale_upper_case_via(
        &mut self,
        this: &Value,
        locales: &Value,
    ) -> Result<Value, RuntimeError> {
        self.validate_intl_locale_list(locales)?;
        self.require_object_coercible(this)?;
        let s = self.to_string_strict(this)?;
        let locale = intl_string_locale_key(locales);
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(self.string_locale_case_interruptible(
                &s,
                locale.as_deref(),
                true,
            )?),
        )))
    }

    pub fn string_proto_locale_compare_intl_via(
        &mut self,
        this: &Value,
        that: &Value,
        locales: &Value,
        options: &Value,
    ) -> Result<Value, RuntimeError> {
        self.validate_intl_locale_list(locales)?;
        self.validate_intl_format_options(options)?;
        self.require_object_coercible(this)?;
        let a = self.to_string_strict(this)?;
        let b = self.to_string_strict(that)?;
        self.string_native_owner_admission(&a)?;
        self.string_native_owner_admission(&b)?;
        let locale = match locales {
            Value::String(s) => s.as_str().to_string(),
            Value::Object(id) => match self.object_get(*id, "0") {
                Value::String(s) => s.as_str().to_string(),
                _ => "en-US".to_string(),
            },
            _ => "en-US".to_string(),
        };
        let (sensitivity, usage, ignore_punct, collation, numeric) = match options {
            Value::Object(id) => {
                let sensitivity = match self.object_get(*id, "sensitivity") {
                    Value::String(s)
                        if matches!(s.as_str(), "base" | "accent" | "case" | "variant") =>
                    {
                        s.as_str().to_string()
                    }
                    _ => "variant".to_string(),
                };
                let usage = match self.object_get(*id, "usage") {
                    Value::String(s) if matches!(s.as_str(), "sort" | "search") => {
                        s.as_str().to_string()
                    }
                    _ => "sort".to_string(),
                };
                let ignore_punct = match self.object_get(*id, "ignorePunctuation") {
                    Value::Boolean(b) => b,
                    Value::String(s) => s.as_str() == "true",
                    _ => false,
                };
                let collation = match self.object_get(*id, "collation") {
                    Value::String(s) => Some(s.as_str().to_string()),
                    _ => None,
                };
                let numeric = match self.object_get(*id, "numeric") {
                    Value::Boolean(b) => b,
                    Value::String(s) => s.as_str() == "true",
                    _ => false,
                };
                (sensitivity, usage, ignore_punct, collation, numeric)
            }
            _ => (
                "variant".to_string(),
                "sort".to_string(),
                false,
                None,
                false,
            ),
        };
        let (a_strip, b_strip);
        let (a_cmp, b_cmp) = if ignore_punct {
            let strip = |s: &str| -> String {
                s.chars()
                    .filter(|c| {
                        !c.is_whitespace()
                            && !c.is_ascii_punctuation()
                            && !matches!(*c, '\u{2000}'..='\u{206F}')
                    })
                    .collect()
            };
            a_strip = strip(a.as_str());
            b_strip = strip(b.as_str());
            (a_strip.as_str(), b_strip.as_str())
        } else {
            (a.as_str(), b.as_str())
        };

        if numeric {
            if let Some(ordering) = crate::intrinsics::intl_collator_numeric_cmp(a_cmp, b_cmp) {
                return Ok(Value::Number(match ordering {
                    std::cmp::Ordering::Less => -1.0,
                    std::cmp::Ordering::Equal => 0.0,
                    std::cmp::Ordering::Greater => 1.0,
                }));
            }
        }
        let profile =
            crate::intl_locale_data::intl_collation_profile(&locale, &usage, collation.as_deref());
        let ordering = crate::intl_locale_data::intl_collator_compare_level(
            a_cmp,
            b_cmp,
            sensitivity.as_str(),
            profile,
        );
        Ok(Value::Number(match ordering {
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Equal => 0.0,
            std::cmp::Ordering::Greater => 1.0,
        }))
    }

    pub fn string_proto_char_at_via(
        &mut self,
        this: &Value,
        pos: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        let i_n = match pos {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };

        let pos_int = if i_n.is_nan() { 0.0 } else { i_n.trunc() };
        if pos_int < 0.0 {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from(String::new()),
            )));
        }

        let out = js
            .code_unit_as_string(pos_int as usize)
            .unwrap_or_else(|| crate::value::JsString::from(String::new()));
        Ok(Value::String(std::rc::Rc::new(out)))
    }

    pub fn string_proto_char_code_at_via(
        &mut self,
        this: &Value,
        pos: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let js = self.to_js_string_strict(this)?;
        let i_n = match pos {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        Ok(Value::Number(char_code_at_number_arg(&js, i_n)))
    }

    pub fn string_proto_concat_via(
        &mut self,
        this: &Value,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let mut s = self.to_string_strict(this)?;
        for a in args {
            self.native_loop_safepoint()?;
            s.push_str(&self.to_string_strict(a)?);
        }

        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(s),
        )))
    }

    pub(super) fn string_from_char_code_single_number_fast(
        &mut self,
        arg: &Value,
    ) -> Option<Value> {
        let Value::Number(n) = arg else {
            return None;
        };
        let unit = if !n.is_finite() || *n == 0.0 {
            0
        } else {
            let int = n.signum() * n.abs().floor();
            int.rem_euclid(65536.0) as u16
        };
        Some(Value::String(std::rc::Rc::new(
            crate::value::JsString::from_code_units(vec![unit]),
        )))
    }

    pub(super) fn string_from_char_code_two_numbers_fast(
        &mut self,
        args: &[Value],
    ) -> Option<Value> {
        let [Value::Number(first), Value::Number(second)] = args else {
            return None;
        };
        let to_unit = |n: f64| {
            if !n.is_finite() || n == 0.0 {
                0
            } else {
                let int = n.signum() * n.abs().floor();
                int.rem_euclid(65536.0) as u16
            }
        };
        Some(Value::String(std::rc::Rc::new(
            crate::value::JsString::from_code_units(vec![to_unit(*first), to_unit(*second)]),
        )))
    }

    pub fn string_from_char_code_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let mut units = Vec::with_capacity(args.len());
        for v in args {
            self.native_loop_safepoint()?;
            if matches!(v, Value::BigInt(_)) {
                return Err(RuntimeError::TypeError(
                    "Cannot convert a BigInt value to a number".into(),
                ));
            }
            let n = self.coerce_to_number(v)?;
            let unit = if !n.is_finite() || n == 0.0 {
                0
            } else {
                let int = n.signum() * n.abs().floor();
                int.rem_euclid(65536.0) as u16
            };
            units.push(unit);
        }
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from_code_units(units),
        )))
    }

    pub fn string_from_code_point_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let mut out = String::with_capacity(args.len());
        let mut units: Option<Vec<u16>> = None;
        for v in args {
            self.native_loop_safepoint()?;
            let n = self.coerce_to_number(v)?;
            if !n.is_finite() || n.fract() != 0.0 || n < 0.0 || n > 0x10FFFF as f64 {
                return Err(RuntimeError::RangeError(format!(
                    "Invalid code point {}",
                    n
                )));
            }
            let cp = n as u32;
            if let Some(units) = &mut units {
                if cp <= 0xFFFF {
                    units.push(cp as u16);
                } else {
                    let scalar = cp - 0x10000;
                    units.push(0xD800 | ((scalar >> 10) as u16));
                    units.push(0xDC00 | ((scalar as u16) & 0x03FF));
                }
                continue;
            }
            if (0xD800..=0xDFFF).contains(&cp) {
                let mut raw: Vec<u16> = out.encode_utf16().collect();
                raw.push(cp as u16);
                units = Some(raw);
            } else {
                let ch = char::from_u32(cp)
                    .ok_or_else(|| RuntimeError::RangeError(format!("Invalid code point {}", n)))?;
                out.push(ch);
            }
        }
        if let Some(units) = units {
            return Ok(Value::String(std::rc::Rc::new(
                crate::value::JsString::from_code_units(units),
            )));
        }
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::wellformed(out),
        )))
    }

    pub fn string_from_code_point_apply_packed_array_like(
        &mut self,
        v: &Value,
    ) -> Result<Option<Value>, RuntimeError> {
        let len = self.length_of_array_like(v)?;
        let Value::Object(id) = v else {
            return Ok(None);
        };
        let packed_dense = {
            let o = self.obj(*id);
            matches!(o.internal_kind, crate::value::InternalKind::Array)
                && o.array_dense
                && o.array_packed
                && o.array_store_len() == len
        };
        if !packed_dense {
            return Ok(None);
        }

        let mut out = String::with_capacity(len);
        let mut units: Option<Vec<u16>> = None;
        for index in 0..len {
            self.native_loop_safepoint()?;
            let n = self.obj(*id).dense_doubles[index];
            if !n.is_finite() || n.fract() != 0.0 || n < 0.0 || n > 0x10FFFF as f64 {
                return Err(RuntimeError::RangeError(format!(
                    "Invalid code point {}",
                    n
                )));
            }
            let cp = n as u32;
            if let Some(units) = &mut units {
                if cp <= 0xFFFF {
                    units.push(cp as u16);
                } else {
                    let scalar = cp - 0x10000;
                    units.push(0xD800 | ((scalar >> 10) as u16));
                    units.push(0xDC00 | ((scalar as u16) & 0x03FF));
                }
                continue;
            }
            if (0xD800..=0xDFFF).contains(&cp) {
                let mut raw: Vec<u16> = out.encode_utf16().collect();
                raw.push(cp as u16);
                units = Some(raw);
            } else {
                let ch = char::from_u32(cp)
                    .ok_or_else(|| RuntimeError::RangeError(format!("Invalid code point {}", n)))?;
                out.push(ch);
            }
        }
        if let Some(units) = units {
            return Ok(Some(Value::String(std::rc::Rc::new(
                crate::value::JsString::from_code_units(units),
            ))));
        }
        Ok(Some(Value::String(std::rc::Rc::new(
            crate::value::JsString::wellformed(out),
        ))))
    }

    pub fn string_proto_repeat_via(
        &mut self,
        this: &Value,
        count: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let s = self.to_string_strict(this)?;
        let raw = match count {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        let n = string_repeat_count(s.len(), raw)?;

        let capacity = s
            .len()
            .checked_mul(n)
            .ok_or_else(|| RuntimeError::RangeError("Invalid string length".into()))?;
        let mut repeated = String::with_capacity(capacity);
        for _ in 0..n {
            self.native_loop_safepoint()?;
            repeated.push_str(&s);
        }
        Ok(Value::String(std::rc::Rc::new(
            crate::value::JsString::from(repeated),
        )))
    }

    pub fn string_proto_pad_start_via(
        &mut self,
        this: &Value,
        target: &Value,
        pad: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let s = self.to_string_strict(this)?;
        let target_n = match target {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        let target_len = if target_n.is_nan() || target_n <= 0.0 {
            0
        } else {
            target_n as usize
        };

        if target_len > STRING_LENGTH_PRACTICAL_CAP {
            return Err(RuntimeError::RangeError("Invalid string length".into()));
        }
        let pad_s = match pad {
            Value::Undefined => " ".to_string(),
            v => self.to_string_strict(v)?,
        };

        Ok(Value::String(std::rc::Rc::new(
            self.string_pad_code_units(s, target_len, pad_s, true)?,
        )))
    }

    pub fn string_proto_pad_end_via(
        &mut self,
        this: &Value,
        target: &Value,
        pad: &Value,
    ) -> Result<Value, RuntimeError> {
        self.require_object_coercible(this)?;
        let s = self.to_string_strict(this)?;
        let target_n = match target {
            Value::Undefined => 0.0,
            v => self.coerce_to_number(v)?,
        };
        let target_len = if target_n.is_nan() || target_n <= 0.0 {
            0
        } else {
            target_n as usize
        };

        if target_len > STRING_LENGTH_PRACTICAL_CAP {
            return Err(RuntimeError::RangeError("Invalid string length".into()));
        }
        let pad_s = match pad {
            Value::Undefined => " ".to_string(),
            v => self.to_string_strict(v)?,
        };

        Ok(Value::String(std::rc::Rc::new(
            self.string_pad_code_units(s, target_len, pad_s, false)?,
        )))
    }

    pub(super) fn string_pad_code_units(
        &mut self,
        s: String,
        target_len: usize,
        pad_s: String,
        at_start: bool,
    ) -> Result<crate::value::JsString, RuntimeError> {
        let s_units: Vec<u16> = s.encode_utf16().collect();
        if s_units.len() >= target_len || pad_s.is_empty() {
            return Ok(crate::value::JsString::from(s));
        }
        let need = target_len - s_units.len();
        let pad_units: Vec<u16> = pad_s.encode_utf16().collect();
        let mut out: Vec<u16> = Vec::with_capacity(target_len);
        if at_start {
            while out.len() < need {
                self.native_loop_safepoint()?;
                let take = (need - out.len()).min(pad_units.len());
                out.extend_from_slice(&pad_units[..take]);
            }
            out.extend_from_slice(&s_units);
        } else {
            out.extend_from_slice(&s_units);
            let mut added = 0usize;
            while added < need {
                self.native_loop_safepoint()?;
                let take = (need - added).min(pad_units.len());
                out.extend_from_slice(&pad_units[..take]);
                added += take;
            }
        }
        Ok(crate::value::JsString::from_code_units(out))
    }
}

pub(super) fn string_repeat_count(s_len: usize, raw: f64) -> Result<usize, RuntimeError> {

    let n_n = if raw.is_nan() { 0.0 } else { raw.trunc() };
    if n_n < 0.0 || n_n == f64::INFINITY {
        let count_display = if n_n == f64::INFINITY {
            "Infinity".to_string()
        } else if n_n == f64::NEG_INFINITY {
            "-Infinity".to_string()
        } else {
            format!("{}", n_n)
        };
        return Err(RuntimeError::RangeError(format!(
            "Invalid count value: {count_display}"
        )));
    }

    let total_bytes = (s_len as f64) * n_n;
    const PRACTICAL_CAP: f64 = STRING_LENGTH_PRACTICAL_CAP as f64;
    if total_bytes >= 9007199254740992.0 || total_bytes > PRACTICAL_CAP {
        return Err(RuntimeError::RangeError("Invalid string length".into()));
    }

    Ok(n_n as usize)
}

pub(super) fn char_code_at_number_arg(text: &crate::value::JsString, arg: f64) -> f64 {
    let pos_int = if arg.is_nan() { 0.0 } else { arg.trunc() };
    if pos_int < 0.0 || !pos_int.is_finite() {
        return f64::NAN;
    }
    text.code_unit_at(pos_int as usize)
        .map(f64::from)
        .unwrap_or(f64::NAN)
}

pub(super) fn code_point_at_number_arg(text: &crate::value::JsString, arg: f64) -> Value {
    let pos_int = if arg.is_nan() { 0.0 } else { arg.trunc() };
    if pos_int < 0.0 || !pos_int.is_finite() {
        return Value::Undefined;
    }
    let i = pos_int as usize;
    let Some(first) = text.code_unit_at(i) else {
        return Value::Undefined;
    };
    if (0xD800..=0xDBFF).contains(&first) {
        if let Some(second) = text.code_unit_at(i + 1) {
            if (0xDC00..=0xDFFF).contains(&second) {
                let high = (first as u32) - 0xD800;
                let low = (second as u32) - 0xDC00;
                return Value::Number((0x10000 + ((high << 10) | low)) as f64);
            }
        }
    }
    Value::Number(first as f64)
}

pub(crate) fn utf16_code_unit_len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

pub(crate) fn utf16_code_unit_at(s: &str, index: usize) -> Option<u16> {
    if s.is_ascii() {
        s.as_bytes().get(index).copied().map(u16::from)
    } else {
        s.encode_utf16().nth(index)
    }
}

pub(super) fn string_position_clamped(
    position: &Value,
    len: usize,
    undefined_default: usize,
    mut coerce_to_number: impl FnMut(&Value) -> Result<f64, RuntimeError>,
) -> Result<usize, RuntimeError> {
    if matches!(position, Value::Undefined) {
        return Ok(undefined_default.min(len));
    }
    let n = coerce_to_number(position)?;
    if n.is_nan() {
        return Ok(0);
    }
    if n.is_infinite() {
        return Ok(if n.is_sign_negative() { 0 } else { len });
    }
    if n <= 0.0 {
        Ok(0)
    } else if n >= len as f64 {
        Ok(len)
    } else {
        Ok(n.trunc() as usize)
    }
}

pub(super) fn string_byte_offset_at_utf16(s: &str, unit_idx: usize) -> usize {
    if unit_idx == 0 {
        return 0;
    }
    if s.is_ascii() {
        return unit_idx.min(s.len());
    }
    let mut units_seen = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if units_seen >= unit_idx {
            return byte_idx;
        }
        units_seen += ch.len_utf16();
        if units_seen > unit_idx {
            return byte_idx + ch.len_utf8();
        }
    }
    s.len()
}

pub(super) fn string_code_unit_range(
    js: &crate::value::JsString,
    from: usize,
    to: usize,
) -> crate::value::JsString {
    if let Some(bytes) = js.ascii_bytes_if_known() {
        let range =
            std::str::from_utf8(&bytes[from..to]).expect("ASCII string range is valid UTF-8");
        return crate::value::JsString::wellformed_ascii_unchecked(range.to_string());
    }
    let units = js.code_units();
    crate::value::JsString::from_code_units(units[from..to].to_vec())
}

pub(super) fn direct_byte_view_for_js_string(
    s: &crate::value::JsString,
) -> Option<(*const u8, usize)> {
    use crate::value::JsString;
    match s {
        JsString::Latin1 { bytes, .. } => Some((bytes.as_ptr(), bytes.len())),
        JsString::Wellformed(s) => s.is_ascii().then(|| (s.as_bytes().as_ptr(), s.len())),
        JsString::Concat {
            is_ascii: false, ..
        } => None,
        JsString::Concat { is_ascii: true, .. } => {
            let st = s.as_wellformed()?;
            Some((st.as_bytes().as_ptr(), st.len()))
        }
        JsString::Slice { .. } => {
            let st = s.as_wellformed()?;
            st.is_ascii().then_some((st.as_bytes().as_ptr(), st.len()))
        }
        JsString::Wtf16 { .. } => None,
    }
}

pub(super) fn runtime_string_direct_byte_view(payload: i64) -> Option<(*const u8, usize)> {
    if payload == 0 {
        return None;
    }

    let s = unsafe { &*(payload as *const crate::value::JsString) };
    direct_byte_view_for_js_string(s)
}

const STRING_DIRECT_KIND_UNSUPPORTED: i64 = 0;
const STRING_DIRECT_KIND_ASCII_BYTES: i64 = 1;

pub(super) extern "C" fn runtime_string_direct_kind(payload: i64) -> i64 {
    if runtime_string_direct_byte_view(payload).is_some() {
        STRING_DIRECT_KIND_ASCII_BYTES
    } else {
        STRING_DIRECT_KIND_UNSUPPORTED
    }
}

pub(super) extern "C" fn runtime_string_direct_data_ptr(payload: i64) -> i64 {
    runtime_string_direct_byte_view(payload)
        .map(|(ptr, _)| ptr as i64)
        .unwrap_or(0)
}

pub(super) extern "C" fn runtime_string_direct_len(payload: i64) -> i64 {
    runtime_string_direct_byte_view(payload)
        .map(|(_, len)| len as i64)
        .unwrap_or(0)
}

pub(super) extern "C" fn runtime_string_len(payload: i64) -> f64 {

    let s = unsafe { &*(payload as *const crate::value::JsString) };
    s.code_unit_len() as f64
}

pub(super) extern "C" fn runtime_string_char_code_at(payload: i64, i: i64) -> f64 {
    let s = unsafe { &*(payload as *const crate::value::JsString) };
    if i < 0 {
        return f64::NAN;
    }
    let i = i as usize;
    if let Some(st) = s.as_wellformed().filter(|st| st.is_ascii()) {
        let bytes = st.as_bytes();
        if i < bytes.len() {
            bytes[i] as f64
        } else {
            f64::NAN
        }
    } else {
        match s.code_unit_at(i) {
            Some(unit) => unit as f64,
            None => f64::NAN,
        }
    }
}

pub(super) extern "C" fn runtime_string_index_of(haystack: i64, needle: i64, from: i64) -> f64 {
    let s = unsafe { &*(haystack as *const crate::value::JsString) }.as_str();
    let n = unsafe { &*(needle as *const crate::value::JsString) }.as_str();
    let start_char = if from < 0 { 0 } else { from as usize };
    if s.is_ascii() && n.is_ascii() {
        let s_bytes = s.as_bytes();
        let n_bytes = n.as_bytes();
        if start_char > s_bytes.len() {
            return -1.0;
        }
        if n_bytes.is_empty() {
            return start_char as f64;
        }
        if start_char + n_bytes.len() > s_bytes.len() {
            return -1.0;
        }
        match s_bytes[start_char..]
            .windows(n_bytes.len())
            .position(|w| w == n_bytes)
        {
            Some(p) => (start_char + p) as f64,
            None => -1.0,
        }
    } else {
        let char_count = s.chars().count();
        let clamped = start_char.min(char_count);
        let start_byte = s
            .char_indices()
            .nth(clamped)
            .map(|(b, _)| b)
            .unwrap_or(s.len());
        match s[start_byte..].find(n) {
            Some(rel_byte) => s[..start_byte + rel_byte].chars().count() as f64,
            None => -1.0,
        }
    }
}

pub(super) extern "C" fn runtime_aria_string_content_eq(lhs_payload: i64, rhs_payload: i64) -> f64 {
    if lhs_payload == 0 || rhs_payload == 0 {
        return 0.0;
    }

    let lhs = unsafe { &*(lhs_payload as *const crate::value::JsString) };
    let rhs = unsafe { &*(rhs_payload as *const crate::value::JsString) };
    if lhs.as_str() == rhs.as_str() {
        1.0
    } else {
        0.0
    }
}

pub(super) fn string_direct_byte_value_view(
    value: &crate::value::Value,
) -> Option<(*const u8, usize)> {
    let crate::value::Value::String(s) = value else {
        return None;
    };
    direct_byte_view_for_js_string(s)
}

pub(super) fn string_direct_byte_value_supported(value: &crate::value::Value) -> bool {
    string_direct_byte_value_view(value).is_some()
}

#[inline]
pub(super) fn is_es_whitespace_or_lineterm(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{FEFF}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200A}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{000A}'
                | '\u{000D}'
                | '\u{2028}'
                | '\u{2029}'
    )
}

pub(super) fn es_trim_start(s: &str) -> &str {
    s.trim_start_matches(is_es_whitespace_or_lineterm)
}

pub(super) fn es_trim_end(s: &str) -> &str {
    s.trim_end_matches(is_es_whitespace_or_lineterm)
}

pub(super) fn es_trim(s: &str) -> String {
    s.trim_matches(is_es_whitespace_or_lineterm).to_string()
}

pub(super) fn process_replacement_substitution(
    repl: &str,
    matched: &str,
    before: &str,
    after: &str,
) -> String {
    let mut out = String::with_capacity(repl.len());
    let bytes = repl.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'$' => {
                    out.push('$');
                    i += 2;
                    continue;
                }
                b'&' => {
                    out.push_str(matched);
                    i += 2;
                    continue;
                }
                b'`' => {
                    out.push_str(before);
                    i += 2;
                    continue;
                }
                b'\'' => {
                    out.push_str(after);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        let ch_start = i;
        let mut ch_end = i + 1;
        while ch_end < bytes.len() && (bytes[ch_end] & 0xC0) == 0x80 {
            ch_end += 1;
        }
        out.push_str(&repl[ch_start..ch_end]);
        i = ch_end;
    }
    out
}

fn is_well_formed_utf16_string(s: &str) -> bool {
    let units: Vec<u16> = s.encode_utf16().collect();
    is_well_formed_utf16_units(&units)
}

pub(super) fn is_well_formed_utf16_units(units: &[u16]) -> bool {
    let mut i = 0usize;
    while i < units.len() {
        let u = units[i];
        if (0xD800..=0xDBFF).contains(&u) {
            if i + 1 >= units.len() || !(0xDC00..=0xDFFF).contains(&units[i + 1]) {
                return false;
            }
            i += 2;
        } else if (0xDC00..=0xDFFF).contains(&u) {
            return false;
        } else {
            i += 1;
        }
    }
    true
}

fn to_well_formed_utf16_string(s: &str) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    let js = to_well_formed_js_string(&units);
    js.as_str().to_string()
}

pub(super) fn to_well_formed_js_string(units: &[u16]) -> crate::value::JsString {
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut i = 0usize;
    while i < units.len() {
        let u = units[i];
        if (0xD800..=0xDBFF).contains(&u) {
            if i + 1 < units.len() && (0xDC00..=0xDFFF).contains(&units[i + 1]) {
                out.push(u);
                out.push(units[i + 1]);
                i += 2;
            } else {
                out.push(0xFFFD);
                i += 1;
            }
        } else if (0xDC00..=0xDFFF).contains(&u) {
            out.push(0xFFFD);
            i += 1;
        } else {
            out.push(u);
            i += 1;
        }
    }
    crate::value::JsString::from_code_units(out)
}

#[cfg(test)]
mod tests {
    use super::super::{Runtime, RuntimeError};
    use crate::value::{JsString, Value};
    use std::rc::Rc;

    #[test]
    fn direct_byte_view_preserves_representation_eligibility_and_pointer() {
        use crate::value::JsString;
        use std::{cell::OnceCell, rc::Rc};

        fn concat(left: &str, right: &str) -> JsString {
            JsString::Concat {
                left: Rc::new(JsString::from(left)),
                right: Rc::new(JsString::from(right)),
                byte_len: left.len() + right.len(),
                is_ascii: left.is_ascii() && right.is_ascii(),
                flat: OnceCell::new(),
            }
        }

        let slice = JsString::slice_wellformed(Rc::new(JsString::from("aéz")), 0, 1)
            .expect("valid ASCII slice of non-ASCII base");
        let cases = [
            (JsString::from("abc"), Some(vec![b'a', b'b', b'c'])),
            (JsString::from("aé"), None),
            (concat("ab", "cd"), Some(b"abcd".to_vec())),
            (concat("ab", "é"), None),
            (slice, Some(vec![b'a'])),
            (
                JsString::from_latin1_bytes(vec![0, 255]),
                Some(vec![0, 255]),
            ),
            (JsString::from_code_units(vec![0xd800]), None),
        ];
        for (s, expected) in cases {
            let first = super::direct_byte_view_for_js_string(&s);
            assert_eq!(first.is_some(), expected.is_some(), "{s:?}");
            if let (Some((ptr, len)), Some(bytes)) = (first, expected) {

                assert_eq!(unsafe { std::slice::from_raw_parts(ptr, len) }, bytes);
                assert_eq!(super::direct_byte_view_for_js_string(&s), Some((ptr, len)));
            }
        }
    }

    fn run_js_runtime(src: &str) -> Result<Runtime, RuntimeError> {
        let module = rusty_js_bytecode::compile_module(src)
            .map_err(|e| RuntimeError::CompileError(e.message))?;
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.run_module(&module)?;
        Ok(rt)
    }

    fn run_js_runtime_on_large_stack(src: &'static str) {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                run_js_runtime(src).expect("script must complete without runtime error");
            })
            .expect("spawn large-stack runtime runner")
            .join()
            .expect("large-stack runtime runner must not panic");
    }

    #[test]
    fn string_split_nonempty_separator_preserves_trailing_empty_and_limit() {
        run_js_runtime_on_large_stack(
            r#"
            const a = "alpha;beta;".split(";");
            if (a.length !== 3 || a[0] !== "alpha" || a[1] !== "beta" || a[2] !== "") {
                throw new Error("split trailing empty corrupted: " + a.join("|"));
            }
            const b = "alpha;beta;gamma".split(";", 2);
            if (b.length !== 2 || b[0] !== "alpha" || b[1] !== "beta") {
                throw new Error("split limit corrupted: " + b.join("|"));
            }
            "#,
        );
    }

    #[test]
    fn replace_all_literal_search_observes_an_already_fired_watchdog() {
        let mut rt = Runtime::new();
        let subject = Value::String(Rc::new(JsString::from("a".repeat(8 * 1024 * 1024))));
        let needle = Value::String(Rc::new(JsString::from("z")));
        let replacement = Value::String(Rc::new(JsString::from("x")));
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_replace_all_via(&subject, &needle, &replacement)
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "the literal no-match scan must observe the active watchdog before it can delegate a full search"
        );
    }

    #[test]
    fn replace_literal_search_observes_an_already_fired_watchdog() {
        let mut rt = Runtime::new();
        let subject = Value::String(Rc::new(JsString::from("a".repeat(8 * 1024 * 1024))));
        let needle = Value::String(Rc::new(JsString::from("z")));
        let replacement = Value::String(Rc::new(JsString::from("x")));
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_replace_via(&subject, &needle, &replacement)
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "the literal replace no-match scan must observe the active watchdog"
        );
    }

    #[test]
    fn includes_literal_search_observes_an_already_fired_watchdog() {
        let mut rt = Runtime::new();
        let subject = Value::String(Rc::new(JsString::from("a".repeat(8 * 1024 * 1024))));
        let needle = Value::String(Rc::new(JsString::from("z")));
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_includes_via(&subject, &needle, &Value::Undefined)
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "the literal includes no-match scan must observe the active watchdog"
        );
    }

    #[test]
    fn index_of_literal_search_observes_an_already_fired_watchdog() {
        let mut rt = Runtime::new();
        let subject = Value::String(Rc::new(JsString::from("a".repeat(8 * 1024 * 1024))));
        let needle = Value::String(Rc::new(JsString::from("z")));
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_index_of_via(&subject, &needle, &Value::Undefined)
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "the literal indexOf no-match scan must observe the active watchdog"
        );
    }

    #[test]
    fn last_index_of_literal_search_observes_watchdog_and_overlap_semantics() {
        let mut rt = Runtime::new();
        let subject = Value::String(Rc::new(JsString::from("a".repeat(8 * 1024 * 1024))));
        let needle = Value::String(Rc::new(JsString::from("z")));
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_last_index_of_via(&subject, &needle, &Value::Undefined)
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "the literal lastIndexOf no-match scan must observe the active watchdog"
        );

        let value = rt
            .string_proto_last_index_of_via(
                &Value::String(Rc::new(JsString::from("aaa"))),
                &Value::String(Rc::new(JsString::from("aa"))),
                &Value::Undefined,
            )
            .expect("overlapping literal matches must remain observable");
        assert!(matches!(value, Value::Number(n) if n == 1.0));
    }

    #[test]
    fn starts_and_ends_with_observe_watchdog_during_long_comparisons() {
        let subject = Value::String(Rc::new(JsString::from("a".repeat(8 * 1024 * 1024))));
        let mut near_match = "a".repeat(8 * 1024 * 1024 - 1);
        near_match.push('b');
        let needle = Value::String(Rc::new(JsString::from(near_match)));

        let mut rt = Runtime::new();
        let starts = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_starts_with_via(&subject, &needle, &Value::Undefined)
        });
        assert!(matches!(starts, Err(RuntimeError::Interrupted)));

        let mut rt = Runtime::new();
        let ends = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_ends_with_via(&subject, &needle, &Value::Undefined)
        });
        assert!(matches!(ends, Err(RuntimeError::Interrupted)));
    }

    #[test]
    fn starts_with_compares_utf16_code_units_without_utf8_slice_boundaries() {
        let mut rt = Runtime::new();
        let value = rt
            .string_proto_starts_with_via(
                &Value::String(Rc::new(JsString::from("a≤b"))),
                &Value::String(Rc::new(JsString::from("≤"))),
                &Value::Number(1.0),
            )
            .expect("a BMP code-unit boundary must not panic");
        assert!(matches!(value, Value::Boolean(true)));

        let subject = Value::String(Rc::new(JsString::from_code_units(vec![
            0xD834,
            0xDF06,
            b'x' as u16,
        ])));
        let low_surrogate = Value::String(Rc::new(JsString::from_code_units(vec![0xDF06])));
        let value = rt
            .string_proto_starts_with_via(&subject, &low_surrogate, &Value::Number(1.0))
            .expect("a low-surrogate code-unit position is observable");
        assert!(matches!(value, Value::Boolean(true)));

        let lone = Value::String(Rc::new(JsString::from_code_units(vec![
            0xD800,
            b'x' as u16,
        ])));
        let high_surrogate = Value::String(Rc::new(JsString::from_code_units(vec![0xD800])));
        let value = rt
            .string_proto_starts_with_via(&lone, &high_surrogate, &Value::Number(0.0))
            .expect("a lone surrogate must retain its code-unit identity");
        assert!(matches!(value, Value::Boolean(true)));
    }

    #[test]
    fn uppercase_wellformed_mapping_observes_an_already_fired_watchdog() {
        let mut rt = Runtime::new();
        let subject = Value::String(Rc::new(JsString::from("a".repeat(8 * 1024 * 1024))));
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_to_upper_case_via(&subject)
        });
        assert!(matches!(result, Err(RuntimeError::Interrupted)));
    }

    #[test]
    fn lowercase_wellformed_mapping_observes_watchdog_and_final_sigma() {
        let mut rt = Runtime::new();
        let subject = Value::String(Rc::new(JsString::from("A".repeat(8 * 1024 * 1024))));
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_to_lower_case_via(&subject)
        });
        assert!(matches!(result, Err(RuntimeError::Interrupted)));

        let result = rt
            .string_proto_to_lower_case_via(&Value::String(Rc::new(JsString::from("ΟΣ"))))
            .expect("whole-string final sigma semantics must remain intact");
        assert!(matches!(result, Value::String(value) if value.as_str() == "ος"));
    }

    #[test]
    fn wtf16_case_mapping_observes_watchdog_and_preserves_lone_surrogates() {
        let subject = Value::String(Rc::new(JsString::from_code_units(vec![
            0xD800;
            8 * 1024 * 1024
        ])));

        let mut rt = Runtime::new();
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_to_upper_case_via(&subject)
        });
        assert!(matches!(result, Err(RuntimeError::Interrupted)));

        let mut rt = Runtime::new();
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_to_lower_case_via(&subject)
        });
        assert!(matches!(result, Err(RuntimeError::Interrupted)));

        let preserved = Value::String(Rc::new(JsString::from_code_units(vec![0xD800])));
        let upper = rt
            .string_proto_to_upper_case_via(&preserved)
            .expect("case mapping must preserve a lone surrogate");
        assert!(matches!(upper, Value::String(value) if value.code_units().as_ref() == [0xD800]));
        let lower = rt
            .string_proto_to_lower_case_via(&preserved)
            .expect("case mapping must preserve a lone surrogate");
        assert!(matches!(lower, Value::String(value) if value.code_units().as_ref() == [0xD800]));
    }

    #[test]
    fn locale_compare_admission_observes_an_already_fired_watchdog() {
        let subject = Value::String(Rc::new(JsString::from("a".repeat(8 * 1024 * 1024))));
        let peer = Value::String(Rc::new(JsString::from("z")));
        let mut rt = Runtime::new();
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_locale_compare_via(&subject, &peer)
        });
        assert!(matches!(result, Err(RuntimeError::Interrupted)));
        assert!(matches!(
            rt.string_proto_locale_compare_via(&Value::String(Rc::new(JsString::from("a"))), &peer),
            Ok(Value::Number(value)) if value < 0.0
        ));
    }

    #[test]
    fn locale_case_mapping_observes_an_already_fired_watchdog() {
        let subject = Value::String(Rc::new(JsString::from("A".repeat(8 * 1024 * 1024))));
        let locale = Value::String(Rc::new(JsString::from("tr")));
        let mut rt = Runtime::new();
        let lower = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_to_locale_lower_case_via(&subject, &locale)
        });
        assert!(matches!(lower, Err(RuntimeError::Interrupted)));
        let upper = rt.run_with_interruptible_fuel(|rt, interrupt| {
            interrupt.store(true, std::sync::atomic::Ordering::Release);
            rt.string_proto_to_locale_upper_case_via(&subject, &locale)
        });
        assert!(matches!(upper, Err(RuntimeError::Interrupted)));
    }

    #[test]
    fn replace_all_literal_search_stops_after_a_live_watchdog_interrupt() {
        let mut rt = Runtime::new();
        let subject = Value::String(Rc::new(JsString::from("a".repeat(32 * 1024 * 1024))));
        let needle = Value::String(Rc::new(JsString::from("z")));
        let replacement = Value::String(Rc::new(JsString::from("x")));
        let result = rt.run_with_interruptible_fuel(|rt, interrupt| {
            let watchdog = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1));
                interrupt.store(true, std::sync::atomic::Ordering::Release);
            });
            let result = rt.string_proto_replace_all_via(&subject, &needle, &replacement);
            watchdog.join().expect("watchdog thread must complete");
            result
        });
        assert!(
            matches!(result, Err(RuntimeError::Interrupted)),
            "a watchdog firing during literal no-match scanning must terminate replaceAll"
        );
    }

    #[test]
    fn replace_all_literal_search_preserves_utf16_callable_position() {
        run_js_runtime_on_large_stack(
            r#"
            const positions = [];
            const output = "a🐸b🐸".replaceAll("🐸", (_, index) => {
                positions.push(index);
                return "X";
            });
            if (output !== "aXbX" || positions.join(",") !== "1,4") {
                throw new Error("replaceAll callable position changed: " + output + "/" + positions);
            }
            "#,
        );
    }
}
