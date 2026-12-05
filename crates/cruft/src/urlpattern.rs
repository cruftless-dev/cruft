
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tok {
    Open,
    Close,
    Regexp,
    Name,
    Char,
    Escaped,
    OtherModifier,
    Asterisk,
    End,
}

struct Token {
    kind: Tok,
    value: String,
}

fn is_name_start(c: char) -> bool {
    c == '$' || c == '_' || c.is_alphabetic()
}

fn is_name_part(c: char) -> bool {
    is_name_start(c) || c.is_alphanumeric() || c == '\u{200C}' || c == '\u{200D}'
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    let push = |tokens: &mut Vec<Token>, kind, value: String| tokens.push(Token { kind, value });
    while i < chars.len() {
        let c = chars[i];
        match c {
            '*' => {
                push(&mut tokens, Tok::Asterisk, "*".into());
                i += 1;
            }
            '+' | '?' => {
                push(&mut tokens, Tok::OtherModifier, c.to_string());
                i += 1;
            }
            '\\' => {
                let Some(next) = chars.get(i + 1) else {
                    return Err("trailing backslash".into());
                };
                push(&mut tokens, Tok::Escaped, next.to_string());
                i += 2;
            }
            '{' => {
                push(&mut tokens, Tok::Open, "{".into());
                i += 1;
            }
            '}' => {
                push(&mut tokens, Tok::Close, "}".into());
                i += 1;
            }
            ':' => {
                let start = i + 1;
                let mut end = start;
                while end < chars.len()
                    && (if end == start {
                        is_name_start(chars[end])
                    } else {
                        is_name_part(chars[end])
                    })
                {
                    end += 1;
                }
                if end == start {
                    return Err("missing parameter name".into());
                }
                push(&mut tokens, Tok::Name, chars[start..end].iter().collect());
                i = end;
            }
            '(' => {
                let mut depth = 1;
                let mut j = i + 1;
                let mut value = String::new();
                if chars.get(j) == Some(&'?') {
                    return Err("regexp group must not start with '?'".into());
                }
                while j < chars.len() {
                    let d = chars[j];
                    if !d.is_ascii() {
                        return Err("non-ASCII regexp".into());
                    }
                    if d == '\\' {
                        let Some(next) = chars.get(j + 1) else {
                            return Err("trailing backslash in regexp".into());
                        };
                        value.push(d);
                        value.push(*next);
                        j += 2;
                        continue;
                    }
                    if d == ')' {
                        depth -= 1;
                        if depth == 0 {
                            j += 1;
                            break;
                        }
                    } else if d == '(' {
                        depth += 1;
                        if chars.get(j + 1) != Some(&'?') {
                            return Err("capturing groups are not allowed".into());
                        }
                    }
                    value.push(d);
                    j += 1;
                }
                if depth != 0 || value.is_empty() {
                    return Err("invalid regexp group".into());
                }
                push(&mut tokens, Tok::Regexp, value);
                i = j;
            }
            _ => {
                push(&mut tokens, Tok::Char, c.to_string());
                i += 1;
            }
        }
    }
    push(&mut tokens, Tok::End, String::new());
    Ok(tokens)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PartKind {
    Fixed,
    Regexp,
    SegmentWildcard,
    FullWildcard,
}

#[derive(Debug)]
pub struct Part {
    pub kind: PartKind,
    pub value: String,
    pub modifier: &'static str,
    pub name: String,
    pub prefix: String,
    pub suffix: String,
}

pub struct Options {
    pub delimiter: &'static str,
    pub prefix: &'static str,
}

pub fn options_for(component: &str) -> Options {
    match component {
        "pathname" => Options {
            delimiter: "/",
            prefix: "/",
        },
        "hostname" => Options {
            delimiter: ".",
            prefix: "",
        },
        _ => Options {
            delimiter: "",
            prefix: "",
        },
    }
}

pub fn escape_regexp(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if ".+*?^${}()[]|/\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn segment_wildcard(options: &Options) -> String {
    format!("[^{}]+?", escape_regexp(options.delimiter))
}

struct Parser<'a> {
    tokens: Vec<Token>,
    index: usize,
    options: &'a Options,
    parts: Vec<Part>,
    pending: String,
    next_numeric: usize,
}

impl Parser<'_> {
    fn try_consume(&mut self, kind: Tok) -> Option<String> {
        if self.tokens[self.index].kind == kind {
            self.index += 1;
            Some(self.tokens[self.index - 1].value.clone())
        } else {
            None
        }
    }

    fn try_regexp_or_wildcard(&mut self, name_present: bool) -> Option<(Tok, String)> {
        let kind = self.tokens[self.index].kind;
        if kind == Tok::Regexp || (kind == Tok::Asterisk && !name_present) {
            self.index += 1;
            return Some((kind, self.tokens[self.index - 1].value.clone()));
        }
        None
    }

    fn try_modifier(&mut self) -> &'static str {
        match (
            self.tokens[self.index].kind,
            self.tokens[self.index].value.as_str(),
        ) {
            (Tok::OtherModifier, "?") => {
                self.index += 1;
                "?"
            }
            (Tok::OtherModifier, "+") => {
                self.index += 1;
                "+"
            }
            (Tok::Asterisk, _) => {
                self.index += 1;
                "*"
            }
            _ => "",
        }
    }

    fn consume_text(&mut self) -> String {
        let mut out = String::new();
        loop {
            if let Some(v) = self
                .try_consume(Tok::Char)
                .or_else(|| self.try_consume(Tok::Escaped))
            {
                out.push_str(&v);
            } else {
                return out;
            }
        }
    }

    fn flush_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let value = std::mem::take(&mut self.pending);
        self.parts.push(Part {
            kind: PartKind::Fixed,
            value,
            modifier: "",
            name: String::new(),
            prefix: String::new(),
            suffix: String::new(),
        });
    }

    fn add_part(
        &mut self,
        prefix: String,
        name: Option<String>,
        regexp_or_wildcard: Option<(Tok, String)>,
        suffix: String,
        modifier: &'static str,
    ) -> Result<(), String> {
        if name.is_none() && regexp_or_wildcard.is_none() && modifier.is_empty() {
            self.pending.push_str(&prefix);
            return Ok(());
        }
        self.flush_pending();
        if name.is_none() && regexp_or_wildcard.is_none() {
            if prefix.is_empty() {
                return Ok(());
            }
            self.parts.push(Part {
                kind: PartKind::Fixed,
                value: prefix,
                modifier,
                name: String::new(),
                prefix: String::new(),
                suffix: String::new(),
            });
            return Ok(());
        }
        let segment = segment_wildcard(self.options);
        let regexp_value = match &regexp_or_wildcard {
            None => segment.clone(),
            Some((Tok::Asterisk, _)) => ".*".to_string(),
            Some((_, value)) => value.clone(),
        };
        let (kind, value) = if regexp_value == segment {
            (PartKind::SegmentWildcard, String::new())
        } else if regexp_value == ".*" {
            (PartKind::FullWildcard, String::new())
        } else {
            (PartKind::Regexp, regexp_value)
        };
        let name = match name {
            Some(name) => name,
            None => {
                let n = self.next_numeric;
                self.next_numeric += 1;
                n.to_string()
            }
        };
        if self
            .parts
            .iter()
            .any(|part| part.kind != PartKind::Fixed && part.name == name)
        {
            return Err(format!("duplicate group name {name}"));
        }
        self.parts.push(Part {
            kind,
            value,
            modifier,
            name,
            prefix,
            suffix,
        });
        Ok(())
    }
}

pub fn parse_pattern(input: &str, options: &Options) -> Result<Vec<Part>, String> {
    let mut p = Parser {
        tokens: tokenize(input)?,
        index: 0,
        options,
        parts: Vec::new(),
        pending: String::new(),
        next_numeric: 0,
    };
    loop {
        let char_token = p.try_consume(Tok::Char);
        let name = p.try_consume(Tok::Name);
        let rw = p.try_regexp_or_wildcard(name.is_some());
        if name.is_some() || rw.is_some() {
            let mut prefix = char_token.unwrap_or_default();
            if prefix != options.prefix {
                p.pending.push_str(&prefix);
                prefix = String::new();
            }
            p.flush_pending();
            let modifier = p.try_modifier();
            p.add_part(prefix, name, rw, String::new(), modifier)?;
            continue;
        }
        if let Some(fixed) = char_token.or_else(|| p.try_consume(Tok::Escaped)) {
            p.pending.push_str(&fixed);
            continue;
        }
        if p.try_consume(Tok::Open).is_some() {
            let prefix = p.consume_text();
            let name = p.try_consume(Tok::Name);
            let rw = p.try_regexp_or_wildcard(name.is_some());
            let suffix = p.consume_text();
            if p.try_consume(Tok::Close).is_none() {
                return Err("unbalanced '{'".into());
            }
            let modifier = p.try_modifier();
            p.add_part(prefix, name, rw, suffix, modifier)?;
            continue;
        }
        p.flush_pending();
        if p.try_consume(Tok::End).is_none() {
            return Err("unexpected token in pattern".into());
        }
        return Ok(p.parts);
    }
}

pub fn compile(input: &str, component: &str) -> Result<(String, Vec<String>, bool), String> {
    let options = options_for(component);
    let parts = parse_pattern(input, &options)?;
    let segment = segment_wildcard(&options);
    let mut out = String::from("^");
    let mut names = Vec::new();
    let mut has_regexp = false;
    for part in &parts {
        if part.kind == PartKind::Fixed {
            if part.modifier.is_empty() {
                out.push_str(&escape_regexp(&part.value));
            } else {
                out.push_str(&format!(
                    "(?:{}){}",
                    escape_regexp(&part.value),
                    part.modifier
                ));
            }
            continue;
        }
        names.push(part.name.clone());
        let value = match part.kind {
            PartKind::SegmentWildcard => segment.clone(),
            PartKind::FullWildcard => ".*".to_string(),
            _ => {
                has_regexp = true;
                part.value.clone()
            }
        };
        let (prefix, suffix) = (escape_regexp(&part.prefix), escape_regexp(&part.suffix));
        let single = part.modifier.is_empty() || part.modifier == "?";
        if prefix.is_empty() && suffix.is_empty() {
            if single {
                out.push_str(&format!("({value}){}", part.modifier));
            } else {
                out.push_str(&format!("((?:{value}){})", part.modifier));
            }
        } else if single {
            out.push_str(&format!("(?:{prefix}({value}){suffix}){}", part.modifier));
        } else {
            out.push_str(&format!(
                "(?:{prefix}((?:{value})(?:{suffix}{prefix}(?:{value}))*){suffix})"
            ));
            if part.modifier == "*" {
                out.push('?');
            }
        }
    }
    out.push('$');
    Ok((out, names, has_regexp))
}

#[cfg(test)]
mod tests {
    use super::compile;

    #[test]
    fn standard_shapes() {
        assert_eq!(compile("*", "protocol").unwrap().0, "^(.*)$");
        assert_eq!(
            compile("/:value", "pathname").unwrap().0,
            "^(?:\\/([^\\/]+?))$"
        );
        assert_eq!(compile("/x", "pathname").unwrap().0, "^\\/x$");
        assert_eq!(
            compile("/:a(\\d+)?", "pathname").unwrap().0,
            "^(?:\\/(\\d+))?$"
        );
        assert_eq!(compile("/*", "pathname").unwrap().1, vec!["0".to_string()]);
        assert!(compile("/:a/:a", "pathname").is_err());
        assert!(compile("(()", "pathname").is_err());
    }
}
