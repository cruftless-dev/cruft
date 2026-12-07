fn posix_extname_from_base_for_parse_name(base: &str) -> &str {
    match base.rfind('.') {
        Some(0) => "",
        Some(1) if base.as_bytes().first() == Some(&b'.') && base.len() == 2 => "",
        Some(i) => &base[i..],
        None => "",
    }
}

pub(super) fn path_posix_is_absolute(path: &str) -> bool {
    path.as_bytes().first() == Some(&b'/')
}

pub(super) fn posix_parse_name_for_host_bridge(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path = {
        let trimmed = path.trim_end_matches('/');
        if trimmed.is_empty() {
            "/"
        } else {
            trimmed
        }
    };
    let base = match path.rfind('/') {
        Some(i) => &path[i + 1..],
        None => path,
    };
    let ext = posix_extname_from_base_for_parse_name(base);
    if !ext.is_empty() && base.ends_with(ext) {
        base[..base.len() - ext.len()].to_string()
    } else {
        base.to_string()
    }
}
