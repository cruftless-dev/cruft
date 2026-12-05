
use crate::register::{
    arg_string, make_callable, make_callable_with_length_rooted, new_object, register_method,
    set_constant,
};
use rusty_js_runtime::value::{Object, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{Runtime, RuntimeError, Value};
use std::rc::Rc;

fn sval(s: &str) -> Value {
    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        s.to_string(),
    )))
}

fn urlpattern_string_component(input: &str, name: &str) -> String {
    let Some((scheme, rest)) = input.split_once("://") else {
        return if name == "pathname" {
            input.to_string()
        } else {
            String::new()
        };
    };
    match name {
        "protocol" => scheme.to_string(),
        "hostname" => {
            let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            rest[..authority_end]
                .split('@')
                .last()
                .unwrap_or("")
                .split(':')
                .next()
                .unwrap_or("")
                .to_string()
        }
        "pathname" => {
            let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let tail = &rest[authority_end..];
            let path_end = tail.find(['?', '#']).unwrap_or(tail.len());
            tail[..path_end].to_string()
        }
        _ => String::new(),
    }
}

const URLPATTERN_INIT_MEMBERS: [&str; 9] = [
    "baseURL", "hash", "hostname", "password", "pathname", "port", "protocol", "search", "username",
];

fn urlpattern_read_init(
    rt: &mut Runtime,
    init: rusty_js_runtime::value::ObjectRef,
) -> Result<Vec<(&'static str, String)>, RuntimeError> {
    let mut members = Vec::new();
    for name in URLPATTERN_INIT_MEMBERS {

        match rt.get_via(&Value::Object(init), &sval(name))? {
            Value::Undefined => {}
            Value::String(value) => members.push((name, value.as_str().to_string())),
            Value::Symbol(_) => {
                return Err(RuntimeError::TypeError(
                    "Cannot convert a Symbol value to a string".into(),
                ))
            }
            other => members.push((
                name,
                rusty_js_runtime::abstract_ops::to_string(&other)
                    .as_str()
                    .to_string(),
            )),
        }
    }
    Ok(members)
}

fn urlpattern_compile_component(
    rt: &mut Runtime,
    instance: rusty_js_runtime::value::ObjectRef,
    component: &str,
    pattern: &str,
    ignore_case: bool,
) -> Result<bool, RuntimeError> {
    let (source, names, has_regexp) =
        crate::urlpattern::compile(pattern, component).map_err(|_| {
            crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_URL_PATTERN",
                &format!("Invalid {component} pattern"),
            )
        })?;
    let regexp_ctor = rt.global_get("RegExp");
    let flags = if ignore_case { "ui" } else { "u" };
    let regexp = rt.call_function(
        regexp_ctor,
        Value::Undefined,
        vec![sval(&source), sval(flags)],
    )?;
    rt.set_engine_sentinel(
        instance,
        &format!("__cruft_url_pattern_re_{component}"),
        regexp,
    );
    rt.set_engine_sentinel(
        instance,
        &format!("__cruft_url_pattern_names_{component}"),
        sval(&names.join("\u{0}")),
    );
    Ok(has_regexp)
}

fn urlpattern_component_exec(
    rt: &mut Runtime,
    instance: rusty_js_runtime::value::ObjectRef,
    component: &str,
    actual: &str,
) -> Result<Option<rusty_js_runtime::value::ObjectRef>, RuntimeError> {
    let regexp = rt.object_get(instance, &format!("__cruft_url_pattern_re_{component}"));
    let Value::Object(regexp_id) = regexp else {
        return Ok(None);
    };
    let exec = rt.object_get(regexp_id, "exec");
    let found = rt.call_function(exec, Value::Object(regexp_id), vec![sval(actual)])?;
    let Value::Object(found) = found else {
        return Ok(None);
    };
    let names = match rt.object_get(instance, &format!("__cruft_url_pattern_names_{component}")) {
        Value::String(names) => names.as_str().to_string(),
        _ => String::new(),
    };
    let groups = new_object(rt);
    if !names.is_empty() {
        for (index, name) in names.split('\u{0}').enumerate() {
            let value = rt.object_get(found, &(index + 1).to_string());
            rt.object_set(groups, name.to_string(), value);
        }
    }
    let result = new_object(rt);
    rt.object_set(result, "groups".into(), Value::Object(groups));
    rt.object_set(result, "input".into(), sval(actual));
    Ok(Some(result))
}

fn legacy_uri_error(rt: &mut Runtime) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "URIError", "URI malformed") {
        Some(id) => RuntimeError::Thrown(Value::Object(id)),
        None => RuntimeError::TypeError("URI malformed".into()),
    }
}

fn legacy_invalid_url_error(rt: &mut Runtime, input: &str) -> RuntimeError {
    let error =
        crate::node_stubs::node_code_error(rt, "TypeError", "ERR_INVALID_URL", "Invalid URL");
    if let RuntimeError::Thrown(Value::Object(id)) = &error {
        rt.object_set(*id, "input".into(), sval(input));
    }
    error
}

fn has_malformed_percent_escape(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len()
                || !bytes[i + 1].is_ascii_hexdigit()
                || !bytes[i + 2].is_ascii_hexdigit()
            {
                return true;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    false
}

fn legacy_special_authority_path(s: &str) -> String {
    let Some((scheme, tail)) = s.split_once(':') else {
        return s.to_string();
    };
    if !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "ftp" | "ws" | "wss"
    ) || !tail.starts_with("//")
    {
        return s.to_string();
    }
    let authority = &tail[2..];
    let boundary = authority.find(['/', '?', '#']).unwrap_or(authority.len());
    let authority = &authority[..boundary];
    let Some(semicolon) = authority.find(';') else {
        return s.to_string();
    };
    format!(
        "{}://{}/{}",
        scheme.to_ascii_lowercase(),
        &authority[..semicolon],
        &tail[semicolon + 2..]
    )
}

fn legacy_format_string(s: &str) -> String {
    let Some((scheme, tail)) = s.split_once(':') else {
        return s.to_string();
    };
    if !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "ftp" | "ws" | "wss"
    ) || !tail.starts_with("//")
    {
        return s.to_string();
    }

    let authority_and_rest = &tail[2..];
    if legacy_hostname_exceeds_limit(s) {
        let path_at = authority_and_rest
            .find(['/', '?', '#'])
            .unwrap_or(authority_and_rest.len());
        return format!("{scheme}://{}", &authority_and_rest[path_at..]);
    }
    if let Ok(parsed) = rusty_js_url::parse(s, None) {
        return parsed.serialize();
    }

    if let Some(invalid) = authority_and_rest.find(|ch: char| ch == '"' || ch.is_whitespace()) {
        if invalid > 0 {
            let host = &authority_and_rest[..invalid];
            let path = encode_legacy_format_pathname(&authority_and_rest[invalid..]);
            return format!("{scheme}://{host}/{path}");
        }
    }
    let boundary = authority_and_rest.find(['?', '#']);
    let Some(boundary) = boundary else {
        return s.to_string();
    };
    if boundary == 0 || authority_and_rest[..boundary].contains('/') {
        return s.to_string();
    }
    format!(
        "{scheme}://{}/{}",
        &authority_and_rest[..boundary],
        &authority_and_rest[boundary..]
    )
}

fn begins_url_scheme(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn trim_legacy_url_input(s: &str) -> &str {
    s.trim_matches(|ch: char| ch <= '\u{20}')
}

fn resolve_legacy_path(base: &str, target: &str) -> Option<String> {
    if base.contains(':') || target.contains(':') || target.starts_with("//") {
        return None;
    }
    let (target_path, suffix) = target
        .find(['?', '#'])
        .map_or((target, ""), |at| target.split_at(at));
    let combined = if target_path.starts_with('/') {
        target_path.to_string()
    } else {
        let prefix = if base.ends_with('/') {
            base
        } else {
            base.rsplit_once('/').map_or_else(
                || if base.starts_with('/') { "/" } else { "" },
                |(dir, _)| {
                    if dir.is_empty() && base.starts_with('/') {
                        "/"
                    } else {
                        dir
                    }
                },
            )
        };
        if prefix.is_empty() {
            target_path.to_string()
        } else {
            format!("{prefix}/{target_path}")
        }
    };
    let absolute = combined.starts_with('/');
    let mut parts = Vec::new();
    for part in combined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last: &&str| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push(part);
                }
            }
            _ => parts.push(part),
        }
    }
    let mut out = if absolute {
        format!("/{}", parts.join("/"))
    } else {
        parts.join("/")
    };
    if out.is_empty() && absolute {
        out.push('/');
    }
    if (target_path.ends_with('/') || matches!(target_path, "." | "..")) && !out.ends_with('/') {
        out.push('/');
    }
    Some(format!("{out}{suffix}"))
}

fn resolve_to_absolute(p: &str) -> String {
    use std::path::{Component, Path, PathBuf};
    let path = Path::new(p);
    let wants_trailing_sep = p.ends_with('/') || p.ends_with(std::path::MAIN_SEPARATOR);
    let mut out = if path.is_absolute() {
        PathBuf::from("/")
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
    };
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::RootDir => out = PathBuf::from("/"),
            Component::Normal(s) => out.push(s),
            Component::Prefix(_) => {}
        }
    }
    let mut s = out.to_string_lossy().into_owned();
    if wants_trailing_sep && s != "/" && !s.ends_with('/') {
        s.push('/');
    }
    s
}

fn path_to_file_windows_option(rt: &Runtime, args: &[Value]) -> bool {
    match args.get(1) {
        Some(Value::Object(options)) => match rt.object_get(*options, "windows") {
            Value::Boolean(value) => value,
            _ => cfg!(windows),
        },
        _ => cfg!(windows),
    }
}

fn path_to_file_arg(rt: &mut Runtime, args: &[Value]) -> Result<String, RuntimeError> {
    match args.first() {
        Some(Value::String(path)) => Ok(path.as_str().to_string()),
        _ => {
            let msg = "The \"path\" argument must be of type string.";
            let ctor = rt.global_get("TypeError");
            if rt.is_callable(&ctor) {
                if let Ok(Value::Object(error)) = rt.construct(ctor, vec![sval(msg)]) {
                    rt.object_set(error, "code".into(), sval("ERR_INVALID_ARG_TYPE"));
                    return Err(RuntimeError::Thrown(Value::Object(error)));
                }
            }
            Err(RuntimeError::TypeError(msg.into()))
        }
    }
}

enum FileUrlToPathError {
    InvalidHost,
    EncodedPathSeparator,
    MalformedPath,
}

fn file_url_to_path_str(s: &str) -> Result<String, FileUrlToPathError> {
    let rest = s.strip_prefix("file://").unwrap_or(s);
    #[cfg(windows)]
    {
        let bytes = rest.as_bytes();
        if rest.starts_with(r"\\?\") {
            let drive = &bytes[4..];
            if drive.len() >= 3
                && drive[0].is_ascii_alphabetic()
                && drive[1] == b':'
                && matches!(drive[2], b'/' | b'\\')
            {
                return strict_percent_decode_path(&rest.replace('\\', "/"));
            }
        }
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\')
        {
            return strict_percent_decode_path(&rest.replace('\\', "/"));
        }
    }
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if !host.is_empty() && host != "localhost" {
        return Err(FileUrlToPathError::InvalidHost);
    }
    let path = if path.is_empty() { "/" } else { path };
    strict_percent_decode_path(path)
}

fn strict_percent_decode_path(s: &str) -> Result<String, FileUrlToPathError> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len()
                || !bytes[i + 1].is_ascii_hexdigit()
                || !bytes[i + 2].is_ascii_hexdigit()
            {
                return Err(FileUrlToPathError::MalformedPath);
            }
            let hex = |byte: u8| (byte as char).to_digit(16).unwrap() as u8;
            let decoded = hex(bytes[i + 1]) * 16 + hex(bytes[i + 2]);
            if decoded == b'/' || (cfg!(windows) && decoded == b'\\') {
                return Err(FileUrlToPathError::EncodedPathSeparator);
            }
            out.push(decoded);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| FileUrlToPathError::MalformedPath)
}

fn invalid_file_url_host_error(rt: &mut Runtime) -> RuntimeError {
    let platform = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let msg = format!(
        "File URL host must be \"localhost\" or empty on {}",
        platform
    );
    let ctor = rt.global_get("TypeError");
    if rt.is_callable(&ctor) {
        if let Ok(Value::Object(id)) = rt.construct(ctor, vec![sval(&msg)]) {
            rt.object_set(id, "code".into(), sval("ERR_INVALID_FILE_URL_HOST"));
            return RuntimeError::Thrown(Value::Object(id));
        }
    }
    RuntimeError::TypeError(msg)
}

fn invalid_file_url_path_error(rt: &mut Runtime, input: &str) -> RuntimeError {
    let msg = "File URL path must not include encoded / characters";
    let ctor = rt.global_get("TypeError");
    if rt.is_callable(&ctor) {
        if let Ok(Value::Object(error)) = rt.construct(ctor, vec![sval(msg)]) {
            rt.object_set(error, "code".into(), sval("ERR_INVALID_FILE_URL_PATH"));
            let url_ctor = rt.global_get("URL");
            if rt.is_callable(&url_ctor) {
                if let Ok(url) = rt.construct(url_ctor, vec![sval(input)]) {
                    rt.object_set(error, "input".into(), url);
                }
            }
            return RuntimeError::Thrown(Value::Object(error));
        }
    }
    RuntimeError::TypeError(msg.into())
}

fn percent_decode_path(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h1), Some(h2)) = (h1, h2) {
                out.push(((h1 << 4) | h2) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn legacy_userinfo_href(href: &str) -> String {
    let Some((scheme, rest)) = href.split_once("://") else {
        return href.to_string();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let Some((userinfo, authority)) = authority.split_once('@') else {
        return href.to_string();
    };
    let userinfo = encode_legacy_format_auth(&percent_decode_path(userinfo)).replace('@', "%40");
    format!(
        "{scheme}://{userinfo}@{authority}{}",
        &rest[authority_end..]
    )
}

fn legacy_href_with_raw_path(href: &str, raw_path: &str) -> String {
    let Some(authority_start) = href.find("://").map(|index| index + 3) else {
        return href.to_string();
    };
    let rest = &href[authority_start..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let prefix_end = authority_start + authority_end;
    let suffix_start = href[prefix_end..]
        .find(['?', '#'])
        .map(|index| prefix_end + index)
        .unwrap_or(href.len());
    let raw_path = if raw_path.starts_with(';') {
        format!("/{raw_path}")
    } else {
        raw_path.to_string()
    };
    format!(
        "{}{}{}",
        &href[..prefix_end],
        raw_path,
        &href[suffix_start..]
    )
}

fn raw_legacy_path(s: &str) -> Option<String> {
    let after = s.find("://")? + 3;
    let rest = &s[after..];
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let path_and = &rest[auth_end..];
    let path_end = path_and.find(['?', '#']).unwrap_or(path_and.len());
    let p = &path_and[..path_end];
    Some(if p.starts_with("/;") {
        p[1..].to_string()
    } else if p.is_empty() {
        "/".to_string()
    } else {
        p.to_string()
    })
}

fn raw_legacy_port(s: &str) -> Option<String> {
    let after = s.find("://")? + 3;
    let rest = &s[after..];
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let auth = &rest[..auth_end];
    let hostport = auth.rsplit_once('@').map(|(_, h)| h).unwrap_or(auth);
    let (_, port) = hostport.rsplit_once(':')?;
    if !port.is_empty() && port.as_bytes().iter().all(u8::is_ascii_digit) {
        Some(port.to_string())
    } else {
        None
    }
}

fn raw_legacy_ipv6_host(s: &str) -> Option<(String, String, String)> {
    let after = s.find("://")? + 3;
    let rest = &s[after..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest[..authority_end]
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(&rest[..authority_end]);
    let after_bracket = authority.strip_prefix('[')?.split_once(']')?.1;
    let hostname = authority
        .strip_prefix('[')?
        .split_once(']')?
        .0
        .to_ascii_lowercase();
    let port = after_bracket
        .strip_prefix(':')
        .filter(|port| !port.is_empty());
    let host = port.map_or_else(
        || format!("[{hostname}]"),
        |port| format!("[{hostname}]:{port}"),
    );
    Some((authority.to_string(), hostname, host))
}

fn legacy_hostname_exceeds_limit(s: &str) -> bool {
    let Some(after_scheme) = s.find("://") else {
        return false;
    };
    let rest = &s[after_scheme + 3..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let hostport = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let hostname = if hostport.starts_with('[') {
        hostport.split(']').next().unwrap_or(hostport)
    } else {
        hostport
            .rsplit_once(':')
            .map(|(host, _)| host)
            .unwrap_or(hostport)
    };
    hostname.len() > 255
}

fn split_legacy_relative(s: &str) -> (&str, Option<&str>, Option<&str>) {
    let (before_hash, hash) = match s.split_once('#') {
        Some((p, h)) => (p, Some(h)),
        None => (s, None),
    };
    let (path, query) = match before_hash.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (before_hash, None),
    };
    (path, query, hash)
}

fn set_query_pair(rt: &mut Runtime, qo: rusty_js_runtime::value::ObjectRef, k: String, v: String) {
    match rt.object_get(qo, &k) {
        Value::String(prev) => {
            let arr = rt.alloc_object(Object::new_array());
            rt.object_set(arr, "0".into(), Value::String(prev));
            rt.object_set(arr, "1".into(), sval(&v));
            rt.object_set(qo, k, Value::Object(arr));
        }
        Value::Object(arr) => {
            let idx = rt.array_length(arr).to_string();
            rt.object_set(arr, idx, sval(&v));
        }
        _ => rt.object_set(qo, k, sval(&v)),
    }
}

fn legacy_query_object(rt: &mut Runtime, q: Option<&str>) -> rusty_js_runtime::value::ObjectRef {
    let qo = rt.alloc_object(Object::new_ordinary());

    rt.set_object_prototype_internal(qo, None);
    if let Some(q) = q {
        for (k, v) in rusty_form_urlencoded::parse(q) {
            set_query_pair(rt, qo, k, v);
        }
    }
    qo
}

fn legacy_url_record(rt: &mut Runtime) -> rusty_js_runtime::value::ObjectRef {
    let o = rt.alloc_object(Object::new_ordinary());
    if let Value::Object(url_ns) = rt.global_get("url") {
        if let Value::Object(proto) = rt.object_get(url_ns, "__cruft_legacy_url_prototype") {
            rt.set_object_prototype_internal(o, Some(proto));
        }
    }
    o
}

fn legacy_opaque_authority_object(rt: &mut Runtime, s: &str, parse_query: bool) -> Value {
    let o = legacy_url_record(rt);
    let (scheme, rest) = s.split_once(':').expect("validated legacy scheme");
    let (addr, query, hash) = split_legacy_relative(rest);
    let (auth, host, pathname) = if let Some((host, pathname)) = addr.split_once('/') {

        ("", host, Some(format!("/{pathname}")))
    } else {
        match addr.split_once('@') {
            Some((auth, host)) => (auth, host, None),
            None => ("", addr, None),
        }
    };
    let host_val = || {
        if host.is_empty() {
            Value::Null
        } else {
            sval(host)
        }
    };

    rt.object_set(
        o,
        "protocol".into(),
        sval(&format!("{}:", scheme.to_ascii_lowercase())),
    );
    rt.object_set(o, "slashes".into(), Value::Null);
    rt.object_set(
        o,
        "auth".into(),
        if auth.is_empty() {
            Value::Null
        } else {
            sval(auth)
        },
    );
    rt.object_set(o, "host".into(), host_val());
    rt.object_set(o, "port".into(), Value::Null);
    rt.object_set(o, "hostname".into(), host_val());
    rt.object_set(
        o,
        "hash".into(),
        hash.map(|h| sval(&format!("#{h}"))).unwrap_or(Value::Null),
    );
    rt.object_set(
        o,
        "search".into(),
        query.map(|q| sval(&format!("?{q}"))).unwrap_or(Value::Null),
    );
    let query_value = if parse_query {
        Value::Object(legacy_query_object(rt, query))
    } else {
        query.map(sval).unwrap_or(Value::Null)
    };
    rt.object_set(o, "query".into(), query_value);
    rt.object_set(
        o,
        "pathname".into(),
        pathname.as_deref().map(sval).unwrap_or(Value::Null),
    );
    rt.object_set(
        o,
        "path".into(),
        pathname
            .as_deref()
            .map(sval)
            .or_else(|| query.map(|q| sval(&format!("?{q}"))))
            .unwrap_or(Value::Null),
    );
    rt.object_set(o, "href".into(), sval(s));
    Value::Object(o)
}

fn legacy_single_slash_special_object(rt: &mut Runtime, s: &str, parse_query: bool) -> Value {
    let (scheme, tail) = s.split_once(':').expect("validated special URL scheme");
    let (pathname, query, hash) = split_legacy_relative(tail);
    let o = legacy_url_record(rt);
    for key in ["auth", "host", "port", "hostname"] {
        rt.object_set(o, key.into(), Value::Null);
    }
    rt.object_set(
        o,
        "protocol".into(),
        sval(&format!("{}:", scheme.to_ascii_lowercase())),
    );
    rt.object_set(o, "slashes".into(), Value::Null);
    rt.object_set(
        o,
        "hash".into(),
        hash.map(|value| sval(&format!("#{value}")))
            .unwrap_or(Value::Null),
    );
    rt.object_set(
        o,
        "search".into(),
        query
            .map(|value| sval(&format!("?{value}")))
            .unwrap_or(Value::Null),
    );
    let query_value = if parse_query {
        Value::Object(legacy_query_object(rt, query))
    } else {
        query.map(sval).unwrap_or(Value::Null)
    };
    rt.object_set(o, "query".into(), query_value);
    let pathname = encode_legacy_format_pathname(pathname);
    rt.object_set(o, "pathname".into(), sval(&pathname));
    let search = query.map(|value| format!("?{value}")).unwrap_or_default();
    rt.object_set(o, "path".into(), sval(&format!("{pathname}{search}")));
    rt.object_set(o, "href".into(), sval(s));
    Value::Object(o)
}

fn legacy_relative_resolve(from: &str, to: &str) -> Option<String> {
    if !from.starts_with('/') || to.starts_with('/') || to.starts_with("//") || to.contains(':') {
        return None;
    }
    let (from_path, _, _) = split_legacy_relative(from);
    let base = from_path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    Some(format!("{}/{}", base, to))
}

fn legacy_cross_scheme_special_target(from: &str, to: &str) -> Option<String> {
    let (scheme, tail) = to.split_once(':')?;
    let (from_scheme, from_tail) = from.split_once(':')?;
    if !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "ftp" | "gopher"
    ) {
        return None;
    }
    if scheme.eq_ignore_ascii_case(from_scheme) && !from_tail.starts_with("//") {
        return Some(to.to_string());
    }
    if scheme.eq_ignore_ascii_case(from_scheme) {
        return None;
    }
    if tail.starts_with('#') {
        return Some(format!("{scheme}:///{tail}"));
    }
    if tail.starts_with('/') && !tail.starts_with("//") {
        return Some(format!("{scheme}://{}", tail.trim_start_matches('/')));
    }
    None
}

fn legacy_same_authority_auth(from: &str, to: &str) -> Option<String> {
    let (from_scheme, from_rest) = from.split_once("://")?;
    let (to_scheme, to_rest) = to.split_once("://")?;
    if !from_scheme.eq_ignore_ascii_case(to_scheme) {
        return None;
    }
    let from_authority = from_rest
        .find(['/', '?', '#'])
        .map_or(from_rest, |at| &from_rest[..at]);
    let to_authority = to_rest
        .find(['/', '?', '#'])
        .map_or(to_rest, |at| &to_rest[..at]);
    let (auth, host) = from_authority.rsplit_once('@')?;
    if host.contains(':') || to_authority.contains('@') || !host.eq_ignore_ascii_case(to_authority)
    {
        return None;
    }
    Some(format!("{to_scheme}://{auth}@{to_rest}"))
}

fn legacy_protocol_relative_root(from: &str, to: &str) -> Option<String> {
    let (scheme, _) = from.split_once(':')?;
    let authority_and_suffix = to.strip_prefix("//")?;
    let boundary = authority_and_suffix
        .find(['/', '?', '#'])
        .unwrap_or(authority_and_suffix.len());
    let (authority, suffix) = authority_and_suffix.split_at(boundary);
    if authority.is_empty() || suffix.starts_with('/') {
        return None;
    }
    if matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "ftp"
    ) {
        Some(format!("{scheme}://{authority}/{suffix}"))
    } else {
        Some(format!("{scheme}://{authority}{suffix}"))
    }
}

fn legacy_special_triple_slash_relative_raw(from: &str, to: &str) -> Option<String> {
    let (scheme, tail) = from.split_once(':')?;
    if !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "ftp"
    ) || !tail.starts_with("///")
        || to.contains(':')
    {
        return None;
    }
    if let Some(target) = to.strip_prefix("///") {
        return Some(format!("{scheme}:///{target}"));
    }
    if to.starts_with("//") {
        return None;
    }
    let target_path = to.find(['?', '#']).map_or(to, |at| &to[..at]);
    let suffix = &to[target_path.len()..];
    let combined = if target_path.starts_with('/') {
        format!("//{target_path}")
    } else {
        let prefix = if tail.ends_with('/') {
            tail
        } else {
            tail.rsplit_once('/')
                .map(|(prefix, _)| prefix)
                .unwrap_or(tail)
        };
        format!("{prefix}/{target_path}")
    };
    let mut parts = Vec::new();
    let mut empty_authority_path_anchor = None;
    for part in combined.split('/') {
        match part {
            "." => {}
            ".." => {
                if let Some(index) = parts.iter().rposition(|part: &&str| !part.is_empty()) {
                    if Some(index) == empty_authority_path_anchor && parts.len() > index + 1 {

                        parts.truncate(index + 1);
                    } else {
                        parts.remove(index);
                    }
                }
            }
            _ => {
                parts.push(part);
                if empty_authority_path_anchor.is_none() && !part.is_empty() {
                    empty_authority_path_anchor = Some(parts.len() - 1);
                }
            }
        }
    }
    let mut resolved = parts.join("/");
    resolved.push_str(suffix);
    Some(format!("{scheme}:{resolved}"))
}

fn legacy_special_triple_slash_relative(from: &str, to: &str) -> Option<String> {
    let raw = legacy_special_triple_slash_relative_raw(from, to)?;
    let (scheme, payload) = raw.split_once(":///")?;
    let mut projected = payload.to_string();
    if !projected.contains('/') {
        projected.push('/');
    }
    Some(format!("{scheme}://{projected}"))
}

fn legacy_file_fragment_or_query(from: &str, to: &str) -> Option<String> {
    if !from.starts_with("file:/")
        || from.starts_with("file://")
        || !matches!(to.as_bytes().first(), Some(b'#' | b'?'))
    {
        return None;
    }
    let path = from.split(['?', '#']).next().unwrap_or(from);
    Some(format!("{path}{to}"))
}

fn legacy_single_slash_file_relative(from: &str, to: &str) -> Option<String> {
    let path = from.strip_prefix("file:/")?;
    if from.starts_with("file://") || to.starts_with("//") || to.contains(':') {
        return None;
    }
    resolve_legacy_path(&format!("/{path}"), to).map(|resolved| format!("file:{resolved}"))
}

fn canonical_legacy_file_href(href: String) -> String {
    if href.starts_with("file:/") && !href.starts_with("file://") {
        format!("file://{}", &href[5..])
    } else {
        href
    }
}

fn legacy_empty_target(from: &str, to: &str) -> Option<String> {
    to.is_empty()
        .then(|| from.split('#').next().unwrap_or(from).to_string())
}

fn legacy_opaque_scheme_relative(from: &str, to: &str) -> Option<String> {
    let (scheme, payload) = from.split_once(':')?;
    if scheme.eq_ignore_ascii_case("file") || payload.starts_with("//") || to.starts_with("//") {
        return None;
    }
    if to.starts_with('?') {
        let payload = payload.split('#').next().unwrap_or(payload);
        let payload = payload.split('?').next().unwrap_or(payload);
        return Some(format!("{scheme}:{payload}{to}"));
    }
    if to.starts_with('#') {
        let payload = payload.split('#').next().unwrap_or(payload);
        return Some(format!("{scheme}:{payload}{to}"));
    }
    if let Some((target_scheme, target_payload)) = to.split_once(':') {
        return (target_scheme.eq_ignore_ascii_case(scheme) && target_payload == ".")
            .then(|| format!("{scheme}:"));
    }
    let rooted_payload = payload.starts_with('/');
    let base = if rooted_payload {
        payload.to_string()
    } else {
        format!("/{payload}")
    };
    let resolved = if to.contains("//") {
        resolve_legacy_path_preserving_separators(&base, to)?
    } else {
        resolve_legacy_path(&base, to)?
    };
    let payload = if rooted_payload || to.starts_with('/') {
        resolved
    } else {
        resolved.trim_start_matches('/').to_string()
    };
    Some(format!("{scheme}:{payload}"))
}

fn resolve_legacy_path_preserving_separators(base: &str, target: &str) -> Option<String> {
    if base.contains(':') || target.contains(':') || target.starts_with("//") {
        return None;
    }
    let (target_path, suffix) = target
        .find(['?', '#'])
        .map_or((target, ""), |at| target.split_at(at));
    let combined = if target_path.starts_with('/') {
        target_path.to_string()
    } else {
        let prefix = if base.ends_with('/') {
            base
        } else {
            base.rsplit_once('/').map_or("", |(dir, _)| dir)
        };
        format!("{prefix}/{target_path}")
    };
    let mut parts = Vec::new();
    for part in combined.split('/') {
        match part {
            "." => {}
            ".." => {
                if let Some(index) = parts.iter().rposition(|part: &&str| !part.is_empty()) {
                    parts.remove(index);
                }
            }
            _ => parts.push(part),
        }
    }
    Some(format!("{}{suffix}", parts.join("/")))
}

fn legacy_unparseable_absolute_object(
    rt: &mut Runtime,
    s: &str,
    parse_query: bool,
) -> Option<Value> {
    let scheme_end = s.find("://")?;
    let protocol = &s[..scheme_end + 1];
    let rest = &s[scheme_end + 3..];
    let auth_end = rest
        .find(['/', '?', '#', '"', ' ', '<', '>', '`'])
        .unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    if authority.is_empty() {
        return None;
    }
    let host = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let (hostname, port) = match host.rsplit_once(':') {
        Some((hostname, port))
            if !hostname.starts_with('[')
                && !port.is_empty()
                && port.as_bytes().iter().all(u8::is_ascii_digit) =>
        {
            (hostname, Some(port))
        }
        _ => (host, None),
    };
    let auth = authority.rsplit_once('@').map(|(a, _)| a);
    let tail = &rest[auth_end..];
    let (path_part, query_raw, hash_raw) = split_legacy_relative(tail);
    let special_scheme = matches!(
        protocol.to_ascii_lowercase().as_str(),
        "http:" | "https:" | "ftp:" | "ws:" | "wss:"
    );
    let pathname = if path_part.is_empty()
        && (query_raw.is_some() || hash_raw.is_some() || !tail.is_empty() || special_scheme)
    {
        "/".to_string()
    } else if !path_part.is_empty() && !path_part.starts_with('/') {
        format!("/{path_part}")
    } else {
        path_part.to_string()
    };
    let o = legacy_url_record(rt);

    rt.object_set(o, "protocol".into(), sval(protocol));
    rt.object_set(o, "slashes".into(), Value::Boolean(true));
    rt.object_set(o, "auth".into(), auth.map(sval).unwrap_or(Value::Null));
    rt.object_set(o, "host".into(), sval(host));
    rt.object_set(o, "port".into(), port.map(sval).unwrap_or(Value::Null));
    rt.object_set(o, "hostname".into(), sval(hostname));
    rt.object_set(
        o,
        "hash".into(),
        hash_raw
            .map(|h| sval(&format!("#{h}")))
            .unwrap_or(Value::Null),
    );
    rt.object_set(
        o,
        "search".into(),
        query_raw
            .map(|q| sval(&format!("?{q}")))
            .unwrap_or(Value::Null),
    );
    if parse_query {
        let query = legacy_query_object(rt, query_raw);
        rt.object_set(o, "query".into(), Value::Object(query));
    } else {
        rt.object_set(
            o,
            "query".into(),
            query_raw.map(sval).unwrap_or(Value::Null),
        );
    }
    rt.object_set(o, "pathname".into(), sval(&pathname));
    let search = query_raw.map(|q| format!("?{q}")).unwrap_or_default();
    rt.object_set(o, "path".into(), sval(&format!("{pathname}{search}")));

    let href = if special_scheme
        && pathname == "/"
        && !s.ends_with('/')
        && query_raw.is_none()
        && hash_raw.is_none()
    {
        format!("{s}/")
    } else {
        s.to_string()
    };
    rt.object_set(o, "href".into(), sval(&href));
    Some(Value::Object(o))
}

fn append_legacy_query_from_object(
    rt: &mut Runtime,
    id: rusty_js_runtime::value::ObjectRef,
) -> String {
    fn encode_component(s: &str) -> String {
        let mut out = String::new();
        for b in s.as_bytes() {
            match *b {
                b'A'..=b'Z'
                | b'a'..=b'z'
                | b'0'..=b'9'
                | b'-'
                | b'_'
                | b'.'
                | b'!'
                | b'~'
                | b'*'
                | b'\''
                | b'('
                | b')' => out.push(*b as char),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    }

    let mut parts = Vec::new();
    for key in rt.ordinary_own_enumerable_string_keys(id) {
        let v = rt.object_get(id, &key);
        let encoded_key = encode_component(&key);
        match v {
            Value::Object(arr) => {
                let len = rt.array_length(arr);
                for idx in 0..len {
                    let item = rt.object_get(arr, &idx.to_string());
                    let item = rusty_js_runtime::abstract_ops::to_string(&item)
                        .as_str()
                        .to_string();
                    parts.push(format!("{encoded_key}={}", encode_component(&item)));
                }
            }
            Value::Undefined => parts.push(format!("{encoded_key}=")),
            other => {
                let s = rusty_js_runtime::abstract_ops::to_string(&other)
                    .as_str()
                    .to_string();
                parts.push(format!("{encoded_key}={}", encode_component(&s)));
            }
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("?{}", parts.join("&"))
    }
}

fn legacy_url_object(
    rt: &mut Runtime,
    u: &rusty_js_url::Url,
    parse_query: bool,
    raw_path: Option<&str>,
    raw_port: Option<&str>,
    raw_href: Option<&str>,
) -> Value {
    let o = legacy_url_record(rt);
    let mut href = raw_href
        .map(str::to_string)
        .unwrap_or_else(|| u.serialize())
        .replace('\\', "%5C");
    href = legacy_userinfo_href(&href);
    if raw_href.is_some()
        && u.pathname() == "/"
        && matches!(
            u.scheme.as_str(),
            "http" | "https" | "ftp" | "file" | "ws" | "wss"
        )
        && !href.ends_with('/')
        && !href.contains(['?', '#'])
    {
        href.push('/');
    }
    let auth = if !u.username.is_empty() || !u.password.is_empty() {
        if !u.password.is_empty() {
            format!(
                "{}:{}",
                percent_decode_path(&u.username),
                percent_decode_path(&u.password)
            )
        } else {
            percent_decode_path(&u.username)
        }
    } else {
        String::new()
    };
    let mut hostname = u.hostname();

    if hostname.starts_with('[') && hostname.ends_with(']') && hostname.len() >= 2 {
        hostname = hostname[1..hostname.len() - 1].to_string();
    }
    let legacy_host_too_long = href.contains("://") && hostname.len() > 255;
    if legacy_host_too_long {
        hostname.clear();
    }
    let port = raw_port
        .map(str::to_string)
        .or_else(|| u.port.map(|p| p.to_string()));
    let host = u.host_str();
    let mut host = if let Some(raw_port) = raw_port {
        match &u.host {
            Some(h) if !h.is_empty() => format!("{h}:{raw_port}"),
            _ => host,
        }
    } else {
        host
    };
    if legacy_host_too_long {
        host.clear();
    }
    let legacy_query = u.query.as_ref().map(|q| {
        q.chars().fold(String::new(), |mut out, ch| {
            match ch {
                '\\' => out.push_str("%5C"),
                '^' => out.push_str("%5E"),
                '`' => out.push_str("%60"),
                '{' => out.push_str("%7B"),
                '}' => out.push_str("%7D"),
                '|' => out.push_str("%7C"),
                c if c.is_control() => out.push_str(&format!("%{:02X}", c as u32)),
                _ => out.push(ch),
            }
            out
        })
    });
    let search = legacy_query.as_ref().map(|q| format!("?{q}"));

    let computed_path = u.pathname();
    let raw_path = raw_path.map(encode_legacy_format_pathname);
    let pathname = raw_path.as_deref().unwrap_or(computed_path.as_str());
    let mut href = raw_path
        .as_deref()
        .map(|path| legacy_href_with_raw_path(&href, path))
        .unwrap_or(href);
    if let Some(query) = &legacy_query {
        if let Some(start) = href.find('?') {
            let end = href[start + 1..]
                .find('#')
                .map(|index| start + 1 + index)
                .unwrap_or(href.len());
            href.replace_range(start + 1..end, query);
        }
    }

    rt.object_set(o, "protocol".into(), sval(&u.protocol()));
    rt.object_set(
        o,
        "slashes".into(),
        if href.contains("://") {
            Value::Boolean(true)
        } else {
            Value::Null
        },
    );
    rt.object_set(
        o,
        "auth".into(),
        if auth.is_empty() {
            Value::Null
        } else {
            sval(&auth)
        },
    );
    rt.object_set(
        o,
        "host".into(),
        if u.host.is_none() {
            Value::Null
        } else {
            sval(&host)
        },
    );
    rt.object_set(
        o,
        "port".into(),
        match &port {
            Some(p) => sval(p),
            None => Value::Null,
        },
    );
    rt.object_set(
        o,
        "hostname".into(),
        if u.host.is_none() {
            Value::Null
        } else {
            sval(&hostname)
        },
    );
    rt.object_set(
        o,
        "hash".into(),
        match &u.fragment {
            Some(f) => sval(&format!("#{}", f.replace('\\', "%5C"))),
            None => Value::Null,
        },
    );
    rt.object_set(
        o,
        "search".into(),
        match &search {
            Some(s) => sval(s),
            None => Value::Null,
        },
    );
    if parse_query {
        let qo = legacy_query_object(rt, legacy_query.as_deref());
        rt.object_set(o, "query".into(), Value::Object(qo));
    } else {
        rt.object_set(
            o,
            "query".into(),
            match &legacy_query {
                Some(q) => sval(q),
                None => Value::Null,
            },
        );
    }
    rt.object_set(o, "pathname".into(), sval(pathname));
    rt.object_set(
        o,
        "path".into(),
        sval(&format!("{}{}", pathname, search.unwrap_or_default())),
    );
    rt.object_set(o, "href".into(), sval(&href));
    Value::Object(o)
}

fn get_via_str(
    rt: &mut Runtime,
    id: rusty_js_runtime::value::ObjectRef,
    key: &str,
) -> Option<String> {
    match rt.get_via(&Value::Object(id), &sval(key)) {
        Ok(Value::String(s)) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn obj_str(rt: &mut Runtime, id: rusty_js_runtime::value::ObjectRef, key: &str) -> Option<String> {
    get_via_str(rt, id, key)
}

fn encode_legacy_format_pathname(pathname: &str) -> String {
    let mut out = String::with_capacity(pathname.len());
    for ch in pathname.chars() {
        match ch {
            c if c.is_control() => out.push_str(&format!("%{:02X}", c as u32)),
            ' ' => out.push_str("%20"),
            '\'' => out.push_str("%27"),
            '"' => out.push_str("%22"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '`' => out.push_str("%60"),
            '{' => out.push_str("%7B"),
            '}' => out.push_str("%7D"),
            '|' => out.push_str("%7C"),
            '\\' => out.push('/'),
            '^' => out.push_str("%5E"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            _ => out.push(ch),
        }
    }
    out
}

fn encode_legacy_format_auth(auth: &str) -> String {
    let mut out = String::with_capacity(auth.len());
    for b in auth.as_bytes() {
        match *b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')'
            | b':'
            | b'%' => out.push(*b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn encode_legacy_format_search(search: &str) -> String {
    search.replace('#', "%23")
}

fn legacy_format_host(rt: &mut Runtime, id: rusty_js_runtime::value::ObjectRef) -> Option<String> {
    if let Some(host) = obj_str(rt, id, "host").filter(|h| !h.is_empty()) {
        return Some(host);
    }
    let mut hostname = obj_str(rt, id, "hostname").filter(|h| !h.is_empty())?;
    if hostname.contains(':') && !hostname.starts_with('[') && !hostname.ends_with(']') {
        hostname = format!("[{hostname}]");
    }
    if let Some(port) = obj_str(rt, id, "port").filter(|p| !p.is_empty()) {
        hostname.push(':');
        hostname.push_str(&port);
    }
    Some(hostname)
}

fn format_legacy_url_object(
    rt: &mut Runtime,
    id: rusty_js_runtime::value::ObjectRef,
) -> Result<Value, RuntimeError> {
    if let Value::String(raw) = rt.object_get(id, "__legacy_raw_href") {
        if raw.split_once(':').is_some_and(|(scheme, tail)| {
            matches!(
                scheme.to_ascii_lowercase().as_str(),
                "http" | "https" | "ftp"
            ) && tail.starts_with("///")
        }) {
            return Ok(sval(&legacy_format_string(raw.as_str())));
        }
        return Ok(Value::String(raw));
    }
    let protocol = obj_str(rt, id, "protocol");
    if protocol.is_some()
        || obj_str(rt, id, "pathname").is_some()
        || obj_str(rt, id, "search").is_some()
        || matches!(rt.object_get(id, "query"), Value::Object(_))
        || obj_str(rt, id, "hash").is_some()
    {
        let proto = protocol.map(|proto| {
            if proto.ends_with(':') {
                proto
            } else {
                format!("{proto}:")
            }
        });
        let auth = obj_str(rt, id, "auth")
            .filter(|a| !a.is_empty())
            .map(|a| encode_legacy_format_auth(&a));
        let host = legacy_format_host(rt, id);
        let slashes = match rt.object_get(id, "slashes") {
            Value::Boolean(value) => value,
            Value::Null => false,
            _ => {
                matches!(proto.as_deref(), Some("file:"))
                    || (host.is_some()
                        && matches!(
                            proto.as_deref(),
                            Some("http:" | "https:" | "ftp:" | "file:" | "ws:" | "wss:")
                        ))
            }
        };
        let opaque_path = matches!(proto.as_deref(), Some("javascript:"));
        let mut pathname = obj_str(rt, id, "pathname")
            .map(|p| {
                if opaque_path {
                    p
                } else {
                    encode_legacy_format_pathname(&p)
                }
            })
            .unwrap_or_default();
        if host.is_some() && !pathname.is_empty() && !pathname.starts_with('/') {
            pathname.insert(0, '/');
        }
        let mut search = obj_str(rt, id, "search").unwrap_or_default();
        if search.is_empty() {
            if let Value::Object(qo) = rt.object_get(id, "query") {
                search = append_legacy_query_from_object(rt, qo);
            }
        } else if !search.starts_with('?') {
            search.insert(0, '?');
        }
        search = encode_legacy_format_search(&search);
        let mut hash = obj_str(rt, id, "hash").unwrap_or_default();
        if !hash.is_empty() && !hash.starts_with('#') {
            hash.insert(0, '#');
        }
        let mut out = proto.unwrap_or_default();
        if slashes {
            out.push_str("//");
        }
        if let Some(a) = auth {
            out.push_str(&a);
            out.push('@');
        }
        if let Some(h) = host {
            out.push_str(&h);
        }
        out.push_str(&pathname);
        out.push_str(&search);
        out.push_str(&hash);
        return Ok(sval(&out));
    }
    Ok(sval(&obj_str(rt, id, "href").unwrap_or_default()))
}

fn node_domain_to_ascii(input: &str) -> String {
    let Ok(ascii) = rusty_js_url::host::domain_to_ascii(input) else {
        return String::new();
    };
    if rusty_js_url::host::ends_in_number(&ascii) {
        return rusty_js_url::host::parse_ipv4(&ascii)
            .map(rusty_js_url::host::serialize_ipv4)
            .unwrap_or_default();
    }
    ascii
}

fn node_domain_to_unicode(input: &str) -> String {
    let ascii = node_domain_to_ascii(input);
    if ascii.is_empty() {
        return ascii;
    }
    rusty_js_idna::to_unicode(&ascii).unwrap_or_default()
}

pub fn install_canonical(rt: &mut Runtime) {
    let ns = new_object(rt);

    register_method(rt, ns, "fileURLToPath", |rt, args| {
        let s = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(Value::Object(id)) => match get_via_str(rt, *id, "href") {
                Some(s) => s,
                None => rusty_js_runtime::abstract_ops::to_string(args.first().unwrap())
                    .as_str()
                    .to_string(),
            },
            Some(v) => rusty_js_runtime::abstract_ops::to_string(v)
                .as_str()
                .to_string(),
            None => {
                return Err(RuntimeError::TypeError(
                    "cruft:url.fileURLToPath: missing argument".into(),
                ))
            }
        };
        let path = file_url_to_path_str(&s).map_err(|error| match error {
            FileUrlToPathError::InvalidHost => invalid_file_url_host_error(rt),
            FileUrlToPathError::EncodedPathSeparator => invalid_file_url_path_error(rt, &s),
            FileUrlToPathError::MalformedPath => legacy_uri_error(rt),
        })?;
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(path),
        )))
    });
    register_method(rt, ns, "pathToFileURL", |rt, args| {
        let windows = path_to_file_windows_option(rt, args);
        let input = path_to_file_arg(rt, args)?;
        let p = if windows {
            input
        } else {
            resolve_to_absolute(&input)
        };
        let file_url = rusty_js_url::path_to_file_href(&p, windows).map_err(|_| {
            RuntimeError::TypeError(format!(
                "cruft:url.pathToFileURL: path must be absolute: {p}"
            ))
        })?;
        let ctor = rt.global_get("URL");
        rt.construct(ctor, vec![sval(&file_url)])
    });
    register_method(rt, ns, "domainToASCII", |_rt, args| {
        let d = arg_string(args, 0);
        Ok(sval(&node_domain_to_ascii(&d)))
    });
    register_method(rt, ns, "domainToUnicode", |_rt, args| {
        let d = arg_string(args, 0);
        Ok(sval(&node_domain_to_unicode(&d)))
    });

    let url_g = rt.global_get("URL");
    if !matches!(url_g, Value::Undefined) {
        set_constant(rt, ns, "URL", url_g);
    }
    let usp_g = rt.global_get("URLSearchParams");
    if !matches!(usp_g, Value::Undefined) {
        set_constant(rt, ns, "URLSearchParams", usp_g);
    }

    set_constant(rt, ns, "default", Value::Object(ns));
    rt.define_global_property("__cruft_url", Value::Object(ns));
}

pub fn install(rt: &mut Runtime) {
    let url_ns = new_object(rt);
    let legacy_url_proto = new_object(rt);
    rt.obj_mut(url_ns).set_own_internal(
        "__cruft_legacy_url_prototype".into(),
        Value::Object(legacy_url_proto),
    );

    register_method(rt, url_ns, "fileURLToPath", |rt, args| {
        let s = match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            Some(Value::Object(id)) => match get_via_str(rt, *id, "href") {
                Some(s) => s,
                None => rusty_js_runtime::abstract_ops::to_string(args.first().unwrap())
                    .as_str()
                    .to_string(),
            },
            Some(v) => rusty_js_runtime::abstract_ops::to_string(v)
                .as_str()
                .to_string(),
            None => {
                return Err(RuntimeError::TypeError(
                    "url.fileURLToPath: missing argument".into(),
                ))
            }
        };
        let path = file_url_to_path_str(&s).map_err(|error| match error {
            FileUrlToPathError::InvalidHost => invalid_file_url_host_error(rt),
            FileUrlToPathError::EncodedPathSeparator => invalid_file_url_path_error(rt, &s),
            FileUrlToPathError::MalformedPath => legacy_uri_error(rt),
        })?;
        Ok(Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(path),
        )))
    });

    register_method(rt, url_ns, "pathToFileURL", |rt, args| {
        let windows = path_to_file_windows_option(rt, args);
        let input = path_to_file_arg(rt, args)?;
        let p = if windows {
            input
        } else {
            resolve_to_absolute(&input)
        };
        let file_url = rusty_js_url::path_to_file_href(&p, windows).map_err(|_| {
            RuntimeError::TypeError(format!("url.pathToFileURL: path must be absolute: {p}"))
        })?;
        let ctor = rt.global_get("URL");
        rt.construct(ctor, vec![sval(&file_url)])
    });

    register_method(rt, url_ns, "parse", |rt, args| {
        let dependency_call = rt
            .current_module_url
            .last()
            .is_some_and(|url| url.contains("/node_modules/"));
        if !dependency_call {
            let emitted = matches!(
                rt.engine_helpers.get("__cruft_dep0169_url_parse_emitted"),
                Some(Value::Boolean(true))
            );
            if !emitted {
                rt.engine_helpers.insert(
                    "__cruft_dep0169_url_parse_emitted".into(),
                    Value::Boolean(true),
                );
                if let Value::Object(process) = crate::process::canonical_process(rt) {
                    let emit_warning = rt.object_get(process, "emitWarning");
                    if rt.is_callable(&emit_warning) {
                        let options = new_object(rt);
                        rt.object_set(options, "type".into(), sval("DeprecationWarning"));
                        rt.object_set(options, "code".into(), sval("DEP0169"));
                        let _ = rt.call_function(
                            emit_warning,
                            Value::Object(process),
                            vec![
                                sval("`url.parse()` behavior is not standardized and prone to errors that have security implications. Use the WHATWG URL API instead. CVEs are not issued for `url.parse()` vulnerabilities."),
                                Value::Object(options),
                            ],
                        );
                    }
                }
            }
        }
        let s = match args.first() {
            Some(Value::String(s)) => trim_legacy_url_input(s.as_str()).to_string(),
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"url\" argument must be of type string.",
                ))
            }
        };
        let s = legacy_special_authority_path(&s);
        let parse_query = matches!(args.get(1), Some(Value::Boolean(true)));
        if has_malformed_percent_escape(&s) {
            return Err(legacy_uri_error(rt));
        }
        if s.contains('\0') {
            return Err(legacy_invalid_url_error(rt, &s));
        }
        if s.starts_with("mailto:") {
            return Ok(legacy_opaque_authority_object(rt, &s, parse_query));
        }
        if let Some((scheme, tail)) = s.split_once(':') {
            if matches!(
                scheme.to_ascii_lowercase().as_str(),
                "http" | "https" | "ftp" | "ws" | "wss"
            ) && tail.starts_with('/')
                && !tail.starts_with("//")
            {
                return Ok(legacy_single_slash_special_object(rt, &s, parse_query));
            }
        }
        if s.starts_with("//") {
            let source = format!("http:{s}");
            if let Ok(u) = rusty_js_url::parse(&source, None) {
                let parsed = legacy_url_object(
                    rt,
                    &u,
                    parse_query,
                    raw_legacy_path(&source).as_deref(),
                    raw_legacy_port(&source).as_deref(),
                    None,
                );
                if let Some((raw, hostname, host)) = raw_legacy_ipv6_host(&s) {
                    if let Value::Object(o) = parsed.clone() {
                        rt.object_set(o, "hostname".into(), sval(&hostname));
                        rt.object_set(o, "host".into(), sval(&host));
                        if let Some(Value::String(href)) = Some(rt.object_get(o, "href")) {
                            rt.object_set(
                                o,
                                "href".into(),
                                sval(&href.as_str().replace(&raw, &host)),
                            );
                        }
                    }
                }
                if let Value::Object(o) = parsed.clone() {
                    rt.object_set(o, "protocol".into(), Value::Null);
                    rt.object_set(o, "slashes".into(), Value::Boolean(true));
                    rt.object_set(o, "href".into(), sval(&s));
                }
                return Ok(parsed);
            }
        }
        if let Some((scheme, tail)) = s.split_once(':') {
            if !matches!(
                scheme.to_ascii_lowercase().as_str(),
                "http" | "https" | "ftp" | "file" | "ws" | "wss" | "javascript"
            ) && !tail.starts_with('/')
                && (tail.contains('@') || tail.contains('/'))
            {
                return Ok(legacy_opaque_authority_object(rt, &s, parse_query));
            }
        }
        if begins_url_scheme(&s) && legacy_hostname_exceeds_limit(&s) {
            if let Some(Value::Object(o)) = legacy_unparseable_absolute_object(rt, &s, parse_query)
            {
                rt.object_set(o, "host".into(), sval(""));
                rt.object_set(o, "hostname".into(), sval(""));
                return Ok(Value::Object(o));
            }
        }
        let parsed_url = if begins_url_scheme(&s) {
            rusty_js_url::parse(&s, None)
        } else {
            Err(())
        };
        match parsed_url {
            Ok(u) => {
                let parsed = legacy_url_object(
                    rt,
                    &u,
                    parse_query,
                    raw_legacy_path(&s).as_deref(),
                    raw_legacy_port(&s).as_deref(),
                    raw_legacy_port(&s).as_ref().map(|_| s.as_str()),
                );
                if let Some((raw, hostname, host)) = raw_legacy_ipv6_host(&s) {
                    if let Value::Object(o) = parsed.clone() {
                        rt.object_set(o, "hostname".into(), sval(&hostname));
                        rt.object_set(o, "host".into(), sval(&host));
                        if let Value::String(href) = rt.object_get(o, "href") {
                            rt.object_set(
                                o,
                                "href".into(),
                                sval(&href.as_str().replace(&raw, &host)),
                            );
                        }
                    }
                }
                if let Some(port) = raw_legacy_port(&s) {
                    let after = s.find("://").unwrap_or(0) + 3;
                    let authority = s[after..]
                        .find(['/', '?', '#'])
                        .map(|end| &s[after..after + end])
                        .unwrap_or(&s[after..]);
                    let authority = authority
                        .rsplit_once('@')
                        .map(|(_, host)| host)
                        .unwrap_or(authority);
                    if let Some((hostname, _)) = authority.rsplit_once(':') {
                        if !hostname.starts_with('[') {
                            if let Value::Object(o) = parsed.clone() {
                                rt.object_set(
                                    o,
                                    "hostname".into(),
                                    sval(&hostname.to_ascii_lowercase()),
                                );
                                rt.object_set(
                                    o,
                                    "host".into(),
                                    sval(&format!("{}:{port}", hostname.to_ascii_lowercase())),
                                );
                                rt.object_set(o, "port".into(), sval(&port));
                            }
                        }
                    }
                }
                let pathless_opaque_authority =
                    s.split_once("://").is_some_and(|(scheme, rest)| {
                        !matches!(
                            scheme.to_ascii_lowercase().as_str(),
                            "http" | "https" | "ftp" | "file" | "ws" | "wss" | "coap" | "coaps"
                        ) && !rest.contains(['/', '?', '#'])
                    });
                if pathless_opaque_authority {
                    if let Value::Object(o) = parsed {
                        rt.object_set(o, "pathname".into(), Value::Null);
                        rt.object_set(o, "path".into(), Value::Null);
                        rt.object_set(o, "href".into(), sval(&s));
                    }
                }
                if s.split_once("://").is_some_and(|(scheme, rest)| {
                    matches!(scheme.to_ascii_lowercase().as_str(), "coap" | "coaps")
                        && !rest.contains(['/', '?', '#'])
                }) {
                    if let Value::Object(o) = parsed.clone() {
                        let host = obj_str(rt, o, "host").unwrap_or_default();
                        let protocol = obj_str(rt, o, "protocol").unwrap_or_default();
                        rt.object_set(o, "pathname".into(), sval("/"));
                        rt.object_set(o, "path".into(), sval("/"));
                        rt.object_set(o, "href".into(), sval(&format!("{protocol}//{host}/")));
                    }
                }
                if let Some((scheme, tail)) = s.split_once(':') {
                    if matches!(
                        scheme.to_ascii_lowercase().as_str(),
                        "http" | "https" | "ftp"
                    ) && tail.starts_with("///")
                    {
                        if let Value::Object(o) = parsed.clone() {
                            rt.obj_mut(o)
                                .set_own_internal("__legacy_raw_href".into(), sval(&s));
                        }
                        let path = &tail[2..];
                        if let Some((host, suffix)) = path[1..].split_once('/') {
                            if let Value::Object(o) = parsed.clone() {
                                rt.object_set(
                                    o,
                                    "href".into(),
                                    sval(&format!("{scheme}://{host}/{suffix}")),
                                );
                            }
                        }
                    }
                }
                if s.starts_with("file:/") && !s.starts_with("file://") {
                    if let Value::Object(o) = parsed.clone() {
                        rt.obj_mut(o)
                            .set_own_internal("__legacy_raw_href".into(), sval(&s));
                    }
                }
                if s.to_ascii_lowercase().starts_with("file://localhost/") {
                    if let Value::Object(o) = parsed.clone() {
                        rt.object_set(o, "host".into(), sval("localhost"));
                        rt.object_set(o, "hostname".into(), sval("localhost"));
                        rt.object_set(o, "href".into(), sval(&s));
                    }
                }
                if let Some((scheme, tail)) = s.split_once(':') {
                    if matches!(
                        scheme.to_ascii_lowercase().as_str(),
                        "http" | "https" | "ftp"
                    ) && !tail.starts_with("//")
                    {
                        if let Value::Object(o) = parsed.clone() {
                            rt.obj_mut(o)
                                .set_own_internal("__legacy_raw_href".into(), sval(&s));
                        }
                    }
                }
                Ok(parsed)
            }
            Err(_) => {
                if begins_url_scheme(&s) {
                    if let Some(o) = legacy_unparseable_absolute_object(rt, &s, parse_query) {
                        return Ok(o);
                    }
                }

                let o = legacy_url_record(rt);
                for k in [
                    "protocol", "slashes", "auth", "host", "port", "hostname", "hash",
                ] {
                    rt.object_set(o, k.into(), Value::Null);
                }
                let (path_part, query_raw, hash_raw) = split_legacy_relative(&s);
                let pathname = encode_legacy_format_pathname(path_part);
                rt.object_set(o, "pathname".into(), sval(&pathname));
                rt.object_set(
                    o,
                    "hash".into(),
                    hash_raw
                        .map(|h| sval(&format!("#{h}")))
                        .unwrap_or(Value::Null),
                );
                rt.object_set(
                    o,
                    "search".into(),
                    match &query_raw {
                        Some(q) => sval(&format!("?{q}")),
                        None => Value::Null,
                    },
                );
                if parse_query {

                    let qo = legacy_query_object(rt, query_raw);
                    rt.object_set(o, "query".into(), Value::Object(qo));
                } else {
                    rt.object_set(
                        o,
                        "query".into(),
                        match &query_raw {
                            Some(q) => sval(q),
                            None => Value::Null,
                        },
                    );
                }
                let search = query_raw.map(|q| format!("?{q}")).unwrap_or_default();
                rt.object_set(o, "path".into(), sval(&format!("{pathname}{search}")));
                let hash = hash_raw.map(|h| format!("#{h}")).unwrap_or_default();
                rt.object_set(o, "href".into(), sval(&format!("{pathname}{search}{hash}")));
                Ok(Value::Object(o))
            }
        }
    });

    register_method(rt, url_ns, "format", move |rt, args| {
        let id = match args.first() {

            Some(Value::String(s)) => return Ok(sval(&legacy_format_string(s.as_str()))),
            Some(Value::Object(id)) if !rt.is_callable(&Value::Object(*id)) => *id,
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"urlObject\" argument must be of type string or an object.",
                ))
            }
        };

        if matches!(rt.object_get(id, "__url_href__"), Value::String(_)) {
            if !matches!(
                args.get(1),
                None | Some(Value::Undefined) | Some(Value::Object(_))
            ) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object.",
                ));
            }
            let opt_bool = |rt: &mut Runtime, key: &str| -> bool {
                match args.get(1) {
                    Some(Value::Object(o)) => match rt.object_get(*o, key) {
                        Value::Undefined => true,
                        value => rusty_js_runtime::abstract_ops::to_boolean(&value),
                    },
                    _ => true,
                }
            };
            let auth = opt_bool(rt, "auth");
            let fragment = opt_bool(rt, "fragment");
            let search = opt_bool(rt, "search");

            let unicode = match args.get(1) {
                Some(Value::Object(o)) => {
                    rusty_js_runtime::abstract_ops::to_boolean(&rt.object_get(*o, "unicode"))
                }
                _ => false,
            };
            let g = |rt: &mut Runtime, k: &str| get_via_str(rt, id, k).unwrap_or_default();
            let mut out = format!("{}//", g(rt, "protocol"));
            let username = g(rt, "username");
            let password = g(rt, "password");
            if auth && (!username.is_empty() || !password.is_empty()) {
                out.push_str(&username);
                if !password.is_empty() {
                    out.push(':');
                    out.push_str(&password);
                }
                out.push('@');
            }
            if unicode {

                let hostname = g(rt, "hostname");
                let decoded = rusty_js_idna::to_unicode(&hostname).unwrap_or(hostname);
                out.push_str(&decoded);
                let port = g(rt, "port");
                if !port.is_empty() {
                    out.push(':');
                    out.push_str(&port);
                }
            } else {
                out.push_str(&g(rt, "host"));
            }
            out.push_str(&g(rt, "pathname"));
            if search {
                out.push_str(&g(rt, "search"));
            }
            if fragment {
                out.push_str(&g(rt, "hash"));
            }
            return Ok(sval(&out));
        }
        format_legacy_url_object(rt, id)
    });

    register_method(rt, url_ns, "resolve", |_rt, args| {
        let from = arg_string(args, 0);
        let to = arg_string(args, 1);
        if let Some(resolved) = legacy_empty_target(&from, &to) {
            return Ok(sval(&resolved));
        }
        if let Some(resolved) = resolve_legacy_path(&from, &to) {
            return Ok(sval(&resolved));
        }
        if let Some(resolved) = legacy_protocol_relative_root(&from, &to) {
            return Ok(sval(&resolved));
        }
        if let Some(resolved) = legacy_special_triple_slash_relative(&from, &to) {
            return Ok(sval(&resolved));
        }
        if let Some(resolved) = legacy_file_fragment_or_query(&from, &to) {
            return Ok(sval(&resolved));
        }
        if let Some(resolved) = legacy_single_slash_file_relative(&from, &to) {
            return Ok(sval(&resolved));
        }
        if let Some(resolved) = legacy_cross_scheme_special_target(&from, &to) {
            return Ok(sval(&resolved));
        }
        if let Some(resolved) = legacy_same_authority_auth(&from, &to) {
            return Ok(sval(&resolved));
        }
        if let Some(resolved) = legacy_opaque_scheme_relative(&from, &to) {
            return Ok(sval(&resolved));
        }
        match rusty_js_url::join_to_href(&from, &to) {
            Ok(href) => Ok(sval(&canonical_legacy_file_href(href))),
            Err(_) => Ok(sval(
                &legacy_relative_resolve(&from, &to).unwrap_or_else(|| to.clone()),
            )),
        }
    });

    register_method(rt, legacy_url_proto, "resolveObject", |rt, args| {
        let url_ns = match rt.global_get("url") {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let resolver = rt.object_get(url_ns, "resolveObject");
        let mut call_args = Vec::with_capacity(args.len() + 1);
        call_args.push(rt.current_this());
        call_args.extend_from_slice(args);
        rt.call_function(resolver, Value::Object(url_ns), call_args)
    });
    let url_class = make_callable(rt, "Url", |rt, _args| {
        let o = legacy_url_record(rt);
        for k in [
            "protocol", "slashes", "auth", "host", "port", "hostname", "hash", "search", "query",
            "pathname", "path", "href",
        ] {
            rt.object_set(o, k.into(), Value::Null);
        }
        Ok(Value::Object(o))
    });
    rt.object_set(
        url_class,
        "prototype".into(),
        Value::Object(legacy_url_proto),
    );
    rt.object_set(
        legacy_url_proto,
        "constructor".into(),
        Value::Object(url_class),
    );
    set_constant(rt, url_ns, "Url", Value::Object(url_class));

    register_method(rt, url_ns, "domainToASCII", |_rt, args| {
        let d = arg_string(args, 0);
        Ok(sval(&node_domain_to_ascii(&d)))
    });
    register_method(rt, url_ns, "domainToUnicode", |_rt, args| {
        let d = arg_string(args, 0);
        Ok(sval(&node_domain_to_unicode(&d)))
    });

    register_method(rt, url_ns, "urlToHttpOptions", |rt, args| {
        let id = match args.first() {
            Some(Value::Object(id)) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "url.urlToHttpOptions: argument must be a URL".into(),
                ))
            }
        };
        let o = rt.alloc_object(Object::new_ordinary());
        let source_v = Value::Object(id);
        let out_v = Value::Object(o);
        let _option_roots = rt.push_temporary_value_roots(&[source_v.clone(), out_v.clone()]);

        for k in ["protocol", "hostname", "hash", "search", "pathname"] {

            let mut v = rt.get_via(&source_v, &sval(k)).unwrap_or(Value::Undefined);

            if k == "hostname" {
                if let Value::String(hostname) = &v {
                    let hostname = hostname.as_str();
                    if hostname.starts_with('[') && hostname.ends_with(']') && hostname.len() >= 2 {
                        v = sval(&hostname[1..hostname.len() - 1]);
                    }
                }
            }
            let _value_roots =
                rt.push_temporary_value_roots(&[source_v.clone(), out_v.clone(), v.clone()]);
            rt.object_set(o, k.into(), v);
        }
        let pathname = obj_str(rt, id, "pathname").unwrap_or_default();
        let search = obj_str(rt, id, "search").unwrap_or_default();
        rt.object_set(o, "path".into(), sval(&format!("{pathname}{search}")));
        let href_v = rt
            .get_via(&source_v, &sval("href"))
            .unwrap_or(Value::Undefined);
        rt.object_set(o, "href".into(), href_v);

        let port_v = rt
            .get_via(&source_v, &sval("port"))
            .unwrap_or(Value::Undefined);
        if let Value::String(s) = &port_v {
            if !s.is_empty() {
                match s.as_str().parse::<f64>() {
                    Ok(n) => rt.object_set(o, "port".into(), Value::Number(n)),
                    Err(_) => rt.object_set(o, "port".into(), Value::String(s.clone())),
                }
            }
        } else if matches!(port_v, Value::Undefined) {

            rt.object_set(o, "port".into(), Value::Number(f64::NAN));
        }

        let user = obj_str(rt, id, "username").unwrap_or_default();
        let pass = obj_str(rt, id, "password").unwrap_or_default();
        if !user.is_empty() || !pass.is_empty() {
            rt.object_set(o, "auth".into(), sval(&format!("{user}:{pass}")));
        }
        Ok(Value::Object(o))
    });

    let url_g = rt.global_get("URL");
    if !matches!(url_g, Value::Undefined) {
        set_constant(rt, url_ns, "URL", url_g);
    } else {
        register_method(rt, url_ns, "URL", |_rt, _args| {
            Err(RuntimeError::TypeError(
                "node:url URL constructor: not yet implemented (Tier-Ω.5.s stub)".into(),
            ))
        });
    }
    let usp_g = rt.global_get("URLSearchParams");
    if !matches!(usp_g, Value::Undefined) {
        set_constant(rt, url_ns, "URLSearchParams", usp_g);
    } else {
        register_method(rt, url_ns, "URLSearchParams", |_rt, _args| {
            Err(RuntimeError::TypeError(
                "node:url URLSearchParams: not yet implemented (Tier-Ω.5.s stub)".into(),
            ))
        });
    }

    {
        const COMPONENTS: [&str; 8] = [
            "protocol", "username", "password", "hostname", "port", "pathname", "search", "hash",
        ];
        let p = new_object(rt);

        if let Value::Object(symbol) = rt.global_get("Symbol") {
            if let Value::Symbol(tag) = rt.object_get(symbol, "toStringTag") {
                rt.obj_mut(p).dict_mut().insert(
                    PropertyKey::Symbol(tag),
                    PropertyDescriptor {
                        value: sval("URLPattern"),
                        writable: false,
                        enumerable: false,
                        configurable: true,
                        getter: None,
                        setter: None,
                    },
                );
            }
        }
        for name in COMPONENTS {
            let getter =
                crate::register::native_function(rt, &format!("get {name}"), move |rt, _args| {
                    let Value::Object(this) = rt.current_this() else {
                        return Err(RuntimeError::TypeError("Illegal invocation".into()));
                    };
                    if !rt.obj(this).has_own_str("__cruft_url_pattern_brand") {
                        return Err(RuntimeError::TypeError("Illegal invocation".into()));
                    }
                    Ok(rt.object_get(this, &format!("__cruft_url_pattern_{name}")))
                });
            rt.obj_mut(p).dict_mut().insert(
                name.into(),
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: true,
                    configurable: true,
                    getter: Some(getter),
                    setter: None,
                },
            );
        }
        let has_groups =
            crate::register::native_function(rt, "get hasRegExpGroups", |rt, _args| {
                let Value::Object(this) = rt.current_this() else {
                    return Err(RuntimeError::TypeError("Illegal invocation".into()));
                };
                if !rt.obj(this).has_own_str("__cruft_url_pattern_brand") {
                    return Err(RuntimeError::TypeError("Illegal invocation".into()));
                }
                Ok(Value::Boolean(matches!(
                    rt.object_get(this, "__cruft_url_pattern_has_regexp"),
                    Value::Boolean(true)
                )))
            });
        rt.obj_mut(p).dict_mut().insert(
            "hasRegExpGroups".into(),
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: true,
                configurable: true,
                getter: Some(has_groups),
                setter: None,
            },
        );
        for name in ["test", "exec"] {
            let method = crate::register::make_callable(rt, name, move |rt, args| {
                let Value::Object(this) = rt.current_this() else {
                    return Err(RuntimeError::TypeError("Illegal invocation".into()));
                };
                if !rt.obj(this).has_own_str("__cruft_url_pattern_brand") {
                    return Err(RuntimeError::TypeError("Illegal invocation".into()));
                }
                let type_error = |rt: &mut Runtime| {
                    crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"input\" argument must be of type string or object.",
                    )
                };
                if matches!(args.first(), Some(Value::Number(_)))
                    || matches!(args.get(1), Some(Value::Number(_)))
                {
                    return Err(type_error(rt));
                }

                if matches!(args.first(), Some(Value::Null)) && args.len() > 1 {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_OPERATION_FAILED",
                        "Invalid URLPattern input",
                    ));
                }
                if matches!(args.get(1), Some(Value::Null))
                    && matches!(args.first(), Some(Value::String(_)))
                {
                    return Ok(if name == "test" {
                        Value::Boolean(false)
                    } else {
                        Value::Null
                    });
                }
                const COMPONENTS: [&str; 8] = [
                    "protocol", "username", "password", "hostname", "port", "pathname", "search",
                    "hash",
                ];
                let mut actual = Vec::with_capacity(COMPONENTS.len());
                let reflected_input = match args.first() {
                    Some(Value::String(input)) => {
                        for component in COMPONENTS {
                            actual.push(urlpattern_string_component(input.as_str(), component));
                        }
                        Value::String(input.clone())
                    }
                    Some(Value::Object(input)) => {
                        let members = urlpattern_read_init(rt, *input)?;
                        for component in COMPONENTS {
                            actual.push(
                                members
                                    .iter()
                                    .find(|(member, _)| *member == component)
                                    .map(|(_, value)| value.clone())
                                    .unwrap_or_default(),
                            );
                        }
                        let reflected = new_object(rt);
                        for (member, value) in &members {
                            rt.object_set(reflected, member.to_string(), sval(value));
                        }
                        Value::Object(reflected)
                    }
                    _ => {
                        actual.resize(COMPONENTS.len(), String::new());
                        Value::Object(new_object(rt))
                    }
                };
                let mut results = Vec::with_capacity(COMPONENTS.len());
                for (component, actual) in COMPONENTS.iter().zip(&actual) {
                    match urlpattern_component_exec(rt, this, component, actual)? {
                        Some(result) => results.push((*component, result)),
                        None => {
                            return Ok(if name == "test" {
                                Value::Boolean(false)
                            } else {
                                Value::Null
                            })
                        }
                    }
                }
                if name == "test" {
                    return Ok(Value::Boolean(true));
                }
                let mut inputs = vec![reflected_input];
                if let Some(base @ Value::String(_)) = args.get(1) {
                    inputs.push(base.clone());
                }
                let array_ctor = rt.global_get("Array");
                let Value::Object(array_ctor_id) = array_ctor else {
                    return Err(RuntimeError::TypeError("Array is unavailable".into()));
                };
                let of = rt.object_get(array_ctor_id, "of");
                let inputs = rt.call_function(of, array_ctor, inputs)?;
                let out = new_object(rt);
                for key in URLPATTERN_INIT_MEMBERS.iter().skip(1).copied() {
                    if key == "password" {
                        rt.object_set(out, "inputs".into(), inputs.clone());
                    }
                    if let Some((_, result)) = results.iter().find(|(c, _)| *c == key) {
                        rt.object_set(out, key.to_string(), Value::Object(*result));
                    }
                }
                Ok(Value::Object(out))
            });
            rt.object_set(p, name.into(), Value::Object(method));
        }
        let c = make_callable_with_length_rooted(rt, "URLPattern", 0, vec![p], move |rt, args| {
            if rt.current_new_target.is_none() {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_CONSTRUCT_CALL_REQUIRED",
                    "Constructor URLPattern requires 'new'",
                ));
            }
            if matches!(args.first(), Some(Value::Number(_)))
                || matches!(args.get(1), Some(Value::Number(_)))
                || matches!(args.get(2), Some(Value::Number(_)))
            {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"input\" argument must be of type string or object.",
                ));
            }
            if args.len() >= 3 && matches!(args.get(1), Some(Value::Null | Value::Undefined)) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_URL_PATTERN",
                    "Invalid URLPattern base URL",
                ));
            }

            let options = match args.get(1) {
                Some(Value::Object(options)) => Some(*options),
                _ => match args.get(2) {
                    Some(Value::Object(options)) => Some(*options),
                    _ => None,
                },
            };
            let ignore_case = match options {
                Some(options) => rusty_js_runtime::abstract_ops::to_boolean(
                    &rt.read_property(options, "ignoreCase")?,
                ),
                None => false,
            };
            let mut instance = Object::new_ordinary();
            instance.proto = Some(p);
            let instance = rt.alloc_object(instance);
            rt.set_engine_sentinel(instance, "__cruft_url_pattern_brand", Value::Boolean(true));
            for name in COMPONENTS {
                rt.object_set(instance, format!("__cruft_url_pattern_{name}"), sval("*"));
            }
            match args.first() {
                Some(Value::String(input)) => {
                    let input = input.as_str();
                    if let Some((scheme, rest)) = input.split_once("://") {
                        rt.object_set(
                            instance,
                            "__cruft_url_pattern_protocol".into(),
                            sval(scheme),
                        );
                        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
                        rt.object_set(
                            instance,
                            "__cruft_url_pattern_hostname".into(),
                            sval(
                                rest[..authority_end]
                                    .split('@')
                                    .last()
                                    .unwrap_or("")
                                    .split(':')
                                    .next()
                                    .unwrap_or(""),
                            ),
                        );
                        let tail = &rest[authority_end..];
                        if tail.starts_with('/') {
                            let path_end = tail.find(['?', '#']).unwrap_or(tail.len());
                            rt.object_set(
                                instance,
                                "__cruft_url_pattern_pathname".into(),
                                sval(&tail[..path_end]),
                            );
                        }
                    }
                }
                Some(Value::Object(input)) => {
                    for (name, value) in urlpattern_read_init(rt, *input)? {
                        if name != "baseURL" {
                            rt.object_set(
                                instance,
                                format!("__cruft_url_pattern_{name}"),
                                sval(&value),
                            );
                        }
                    }
                }
                _ => {}
            }
            let mut has_regexp = false;
            for name in COMPONENTS {
                let pattern = match rt.object_get(instance, &format!("__cruft_url_pattern_{name}"))
                {
                    Value::String(pattern) => pattern.as_str().to_string(),
                    _ => "*".to_string(),
                };
                has_regexp |=
                    urlpattern_compile_component(rt, instance, name, &pattern, ignore_case)?;
            }
            rt.set_engine_sentinel(
                instance,
                "__cruft_url_pattern_has_regexp",
                Value::Boolean(has_regexp),
            );
            Ok(Value::Object(instance))
        });
        rt.object_set(p, "constructor".into(), Value::Object(c));
        rt.object_set(c, "prototype".into(), Value::Object(p));
        rt.object_set(url_ns, "URLPattern".into(), Value::Object(c));
    }
    register_method(rt, url_ns, "fileURLToPathBuffer", |rt, args| {
        let source = match args.first() {
            Some(Value::String(value)) => value.as_str().to_string(),
            Some(Value::Object(id)) => get_via_str(rt, *id, "href").unwrap_or_else(|| {
                rusty_js_runtime::abstract_ops::to_string(args.first().unwrap())
                    .as_str()
                    .to_string()
            }),
            Some(value) => rusty_js_runtime::abstract_ops::to_string(value)
                .as_str()
                .to_string(),
            None => {
                return Err(RuntimeError::TypeError(
                    "url.fileURLToPathBuffer: missing argument".into(),
                ))
            }
        };
        let rest = source.strip_prefix("file://").unwrap_or(&source);
        let (host, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, ""),
        };
        if !host.is_empty() && host != "localhost" {
            return Err(invalid_file_url_host_error(rt));
        }
        let bytes = path.as_bytes();
        let mut output = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'%' {
                if index + 2 >= bytes.len()
                    || !bytes[index + 1].is_ascii_hexdigit()
                    || !bytes[index + 2].is_ascii_hexdigit()
                {
                    return Err(legacy_uri_error(rt));
                }
                let hex = |byte: u8| (byte as char).to_digit(16).unwrap() as u8;
                output.push(hex(bytes[index + 1]) * 16 + hex(bytes[index + 2]));
                index += 3;
            } else {
                output.push(bytes[index]);
                index += 1;
            }
        }
        Ok(crate::net::net_buffer_from_bytes(rt, &output))
    });
    register_method(rt, url_ns, "resolveObject", move |rt, args| {
        let source = args.first().cloned().unwrap_or(Value::Undefined);
        let target = arg_string(args, 1);
        match source {
            Value::String(from) => {
                if let Some(resolved) = legacy_empty_target(from.as_str(), &target) {
                    return Ok(sval(&resolved));
                }
                if let Some(resolved) = resolve_legacy_path(from.as_str(), &target) {
                    return Ok(sval(&resolved));
                }
                if let Some(resolved) = legacy_protocol_relative_root(from.as_str(), &target) {
                    return Ok(sval(&resolved));
                }
                if let Some(resolved) = legacy_special_triple_slash_relative(from.as_str(), &target)
                {
                    return Ok(sval(&resolved));
                }
                if let Some(resolved) = legacy_file_fragment_or_query(from.as_str(), &target) {
                    return Ok(sval(&resolved));
                }
                if let Some(resolved) = legacy_single_slash_file_relative(from.as_str(), &target) {
                    return Ok(sval(&resolved));
                }
                if let Some(resolved) = legacy_cross_scheme_special_target(from.as_str(), &target) {
                    return Ok(sval(&resolved));
                }
                if let Some(resolved) = legacy_same_authority_auth(from.as_str(), &target) {
                    return Ok(sval(&resolved));
                }
                if let Some(resolved) = legacy_opaque_scheme_relative(from.as_str(), &target) {
                    return Ok(sval(&resolved));
                }
                match rusty_js_url::join_to_href(from.as_str(), &target) {
                    Ok(href) => Ok(sval(&canonical_legacy_file_href(href))),
                    Err(_) => Ok(sval(&target)),
                }
            }
            Value::Object(from) => {
                let from = match rt.object_get(from, "__legacy_raw_href") {
                    Value::String(raw) => raw.to_string(),
                    _ => match format_legacy_url_object(rt, from)? {
                        Value::String(from) => from.to_string(),
                        _ => String::new(),
                    },
                };
                if let Some(resolved) = legacy_empty_target(&from, &target) {
                    let parse = rt.object_get(url_ns, "parse");
                    return rt.call_function(parse, Value::Object(url_ns), vec![sval(&resolved)]);
                }
                let legacy_resolved = resolve_legacy_path(&from, &target)
                    .or_else(|| legacy_protocol_relative_root(&from, &target))
                    .or_else(|| legacy_special_triple_slash_relative_raw(&from, &target))
                    .or_else(|| legacy_file_fragment_or_query(&from, &target))
                    .or_else(|| legacy_single_slash_file_relative(&from, &target))
                    .or_else(|| legacy_cross_scheme_special_target(&from, &target))
                    .or_else(|| legacy_same_authority_auth(&from, &target))
                    .or_else(|| legacy_opaque_scheme_relative(&from, &target));
                if let Some(resolved) = legacy_resolved {
                    let parse = rt.object_get(url_ns, "parse");
                    return rt.call_function(parse, Value::Object(url_ns), vec![sval(&resolved)]);
                }
                let href = canonical_legacy_file_href(
                    rusty_js_url::join_to_href(&from, &target).unwrap_or_else(|_| target.clone()),
                );
                let parse = rt.object_get(url_ns, "parse");
                rt.call_function(parse, Value::Object(url_ns), vec![sval(&href)])
            }
            _ => Ok(sval(&target)),
        }
    });
    rt.define_global_property("url", Value::Object(url_ns));
}

#[cfg(test)]
mod tests {
    use super::{
        node_domain_to_ascii, node_domain_to_unicode, raw_legacy_port, trim_legacy_url_input,
    };

    #[test]
    fn node_domain_helpers_normalize_numeric_hosts_after_idna() {
        for (input, expected) in [
            ("42", "0.0.0.42"),
            ("0x10", "0.0.0.16"),
            ("1.2.3", "1.2.0.3"),
            ("4294967296", ""),
            ("münich.example", "xn--mnich-kva.example"),
        ] {
            assert_eq!(node_domain_to_ascii(input), expected, "{input}");
        }
        assert_eq!(node_domain_to_unicode("42"), "0.0.0.42");
        assert_eq!(node_domain_to_unicode("münich.example"), "münich.example");
    }

    #[test]
    fn legacy_port_extracts_service_label_authority() {
        assert_eq!(
            raw_legacy_port("http://_jabber._tcp.google.com:80/test"),
            Some("80".to_string())
        );
    }

    #[test]
    fn legacy_url_input_trims_the_c0_url_code_point_set() {
        assert_eq!(
            trim_legacy_url_input("\u{8}http://example.test/\u{1f}"),
            "http://example.test/"
        );
    }
}
