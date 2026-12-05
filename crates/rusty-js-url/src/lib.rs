
pub mod host;
pub mod state_machine;
pub mod url;

pub use url::{Path, Url};

pub fn parse(input: &str, base: Option<&str>) -> Result<Url, ()> {
    let base_url = match base {
        Some(b) => Some(state_machine::parse(b, None)?),
        None => None,
    };
    state_machine::parse(input, base_url.as_ref())
}

pub fn parse_to_href(input: &str, base: Option<&str>) -> Result<String, ()> {
    parse(input, base).map(|u| u.serialize())
}

pub fn can_parse(input: &str, base: Option<&str>) -> bool {
    parse(input, base).is_ok()
}

pub fn parse_or_none(input: &str, base: Option<&str>) -> Option<Url> {
    parse(input, base).ok()
}

pub fn join_to_href(base: &str, input: &str) -> Result<String, ()> {
    parse_to_href(input, Some(base))
}

pub fn set_component_href(href: &str, which: &str, val: &str) -> Option<String> {
    if which == "href" {
        return parse_to_href(val, None).ok();
    }
    let mut u = parse(href, None).ok()?;
    if u.set_component(which, val) {
        Some(u.serialize())
    } else {
        None
    }
}

pub fn path_to_file_href(path: &str, windows: bool) -> Result<String, ()> {

    let file_path_set = rusty_js_percent_encoding::PATH
        .with(b'%')
        .with(b'[')
        .with(b']')
        .with(b'\\')
        .with(b'|')
        .with(b'~');
    if !windows {
        if !path.starts_with('/') {
            return Err(());
        }
        let encoded = rusty_js_percent_encoding::encode(path.as_bytes(), &file_path_set);
        return Ok(format!("file://{encoded}"));
    }

    let bytes = path.as_bytes();
    let absolute_windows = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    let unc = path.starts_with("\\\\");
    if !absolute_windows && !unc {
        return Err(());
    }

    if !path.starts_with("\\\\?\\") {
        if let Some(tail) = path.strip_prefix("\\\\") {
            return windows_unc_file_href(tail, &file_path_set);
        }
    }

    let normalized = if let Some(rest) = path.strip_prefix("\\\\?\\UNC\\") {
        format!("//{rest}").replace('\\', "/")
    } else if let Some(rest) = path.strip_prefix("\\\\?\\") {
        rest.replace('\\', "/")
    } else {
        path.replace('\\', "/")
    };
    let encoded = rusty_js_percent_encoding::encode(normalized.as_bytes(), &file_path_set);
    if normalized.starts_with("//") {
        let authority_and_path = encoded.trim_start_matches('/');
        let (host, rest) = authority_and_path.split_once('/').ok_or(())?;
        if host.is_empty() || rest.is_empty() {
            return Err(());
        }
        Ok(format!("file://{host}/{rest}"))
    } else {
        Ok(format!("file:///{}", encoded))
    }
}

fn windows_unc_file_href(
    tail: &str,
    file_path_set: &rusty_js_percent_encoding::EncodeSet,
) -> Result<String, ()> {
    let mut host = String::new();
    let mut chars = tail.char_indices();
    let mut share_start = None;
    let mut discarded_hostname_tail = false;

    while let Some((index, ch)) = chars.next() {
        if ch == '\\' {
            share_start = Some(index + ch.len_utf8());
            break;
        }
        if matches!(ch, '#' | '?' | '/') {
            discarded_hostname_tail = true;
            continue;
        }
        if discarded_hostname_tail {
            continue;
        }
        if matches!(ch, '\n' | '\r' | '\t') {
            continue;
        }
        host.push(ch);
    }

    let share = share_start
        .and_then(|start| tail.get(start..))
        .filter(|share| !share.is_empty())
        .ok_or(())?;
    if host.is_empty() {
        return Err(());
    }

    if host
        .bytes()
        .any(|byte| byte <= b' ' || matches!(byte, b'@' | b':' | b'[' | b']'))
    {
        return Err(());
    }
    let encoded =
        rusty_js_percent_encoding::encode(share.replace('\\', "/").as_bytes(), file_path_set);
    Ok(format!("file://{host}/{encoded}"))
}

#[cfg(test)]
mod tests {
    use super::path_to_file_href;

    #[test]
    fn file_paths_preserve_the_selected_grammar_before_encoding() {
        assert_eq!(
            path_to_file_href("/tmp/a\\b%[c]~|d", false).unwrap(),
            "file:///tmp/a%5Cb%25%5Bc%5D%7E%7Cd"
        );
        assert_eq!(
            path_to_file_href(r"C:\tmp\a b", true).unwrap(),
            "file:///C:/tmp/a%20b"
        );
    }

    #[test]
    fn file_paths_project_windows_unc_authority() {
        assert_eq!(
            path_to_file_href(r"\\server\share\folder", true).unwrap(),
            "file://server/share/folder"
        );
        assert!(path_to_file_href(r"\\server", true).is_err());
    }

    #[test]
    fn windows_unc_hostname_state_terminators_keep_the_share_boundary() {
        assert_eq!(
            path_to_file_href(r"\\host#name\share\file.txt", true).unwrap(),
            "file://host/share/file.txt"
        );
        assert_eq!(
            path_to_file_href(r"\\host?name\share\file.txt", true).unwrap(),
            "file://host/share/file.txt"
        );
        assert_eq!(
            path_to_file_href(r"\\host/name\share\file.txt", true).unwrap(),
            "file://host/share/file.txt"
        );
        assert_eq!(
            path_to_file_href("\\\\host\nname\\share\\file.txt", true).unwrap(),
            "file://hostname/share/file.txt"
        );
    }

    #[test]
    fn windows_unc_rejects_non_hostname_authority_characters() {
        for path in [
            r"\\exa mple\share\file.txt",
            r"\\host@name\share\file.txt",
            r"\\host:name\share\file.txt",
            r"\\host[name\share\file.txt",
            r"\\host]name\share\file.txt",
        ] {
            assert!(path_to_file_href(path, true).is_err(), "{path}");
        }
    }
}
