
use std::str;

pub const MAX_HEADER_SECTION_BYTES: usize = 16 * 1024;
pub const MAX_HEADER_LINE_BYTES: usize = 8 * 1024;
pub const MAX_DECODED_BODY_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_CHUNK_COUNT: usize = 100_000;
pub const MAX_CHUNK_EXTENSION_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedRequest {
    pub method: String,
    pub target: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,

    pub trailers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestHead {
    pub method: String,
    pub target: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedResponse {
    pub version: String,
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    Truncated,
    BadStartLine(String),
    BadHeader(String),
    BadVersion(String),
    BadStatus(String),
    BadChunkEncoding(String),
    ContentLengthMismatch,
    LimitExceeded(String),
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodecError::Truncated => write!(f, "http-codec: truncated message"),
            CodecError::BadStartLine(s) => write!(f, "http-codec: bad start line: {}", s),
            CodecError::BadHeader(s) => write!(f, "http-codec: bad header: {}", s),
            CodecError::BadVersion(s) => write!(f, "http-codec: bad version: {}", s),
            CodecError::BadStatus(s) => write!(f, "http-codec: bad status: {}", s),
            CodecError::BadChunkEncoding(s) => write!(f, "http-codec: bad chunk-encoding: {}", s),
            CodecError::ContentLengthMismatch => write!(f, "http-codec: content-length mismatch"),
            CodecError::LimitExceeded(s) => write!(f, "http-codec: limit exceeded: {}", s),
        }
    }
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    find_header_end_from(bytes, 0)
}

fn find_header_end_from(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.len() < 4 {
        return None;
    }
    let needle = b"\r\n\r\n";
    let start = start.min(bytes.len().saturating_sub(4));
    for i in start..=bytes.len().saturating_sub(4) {
        if &bytes[i..i + 4] == needle {
            return Some(i + 4);
        }
    }
    None
}

fn validate_header_section(section: &[u8]) -> Result<(), CodecError> {
    if section.len() > MAX_HEADER_SECTION_BYTES {
        return Err(CodecError::LimitExceeded(format!(
            "header section exceeds {MAX_HEADER_SECTION_BYTES} bytes"
        )));
    }
    Ok(())
}

fn validate_header_buffer_len(len: usize) -> Result<(), CodecError> {
    if len > MAX_HEADER_SECTION_BYTES {
        return Err(CodecError::LimitExceeded(format!(
            "header section exceeds {MAX_HEADER_SECTION_BYTES} bytes"
        )));
    }
    Ok(())
}

fn case_insensitive_values<'a>(
    headers: &'a [(String, String)],
    name: &str,
) -> impl Iterator<Item = &'a str> {
    let lower = name.to_ascii_lowercase();
    headers
        .iter()
        .filter(move |(n, _)| n.to_ascii_lowercase() == lower)
        .map(|(_, v)| v.as_str())
}

fn is_field_name_byte(b: u8) -> bool {
    matches!(
        b,
        b'!' | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'\''
            | b'*'
            | b'+'
            | b'-'
            | b'.'
            | b'^'
            | b'_'
            | b'`'
            | b'|'
            | b'~'
            | b'0'..=b'9'
            | b'A'..=b'Z'
            | b'a'..=b'z'
    )
}

fn validate_header_name(name: &str) -> Result<(), CodecError> {
    if name.is_empty() {
        return Err(CodecError::BadHeader("empty header name".into()));
    }
    if !name.as_bytes().iter().all(|b| is_field_name_byte(*b)) {
        return Err(CodecError::BadHeader(format!(
            "invalid header name {}",
            name
        )));
    }
    Ok(())
}

fn validate_header_value(value: &str) -> Result<(), CodecError> {
    if value
        .as_bytes()
        .iter()
        .any(|b| matches!(*b, b'\r' | b'\n' | 0))
    {
        return Err(CodecError::BadHeader("invalid header value byte".into()));
    }
    Ok(())
}

fn validate_http_version(version: &str) -> Result<(), CodecError> {
    if matches!(version, "HTTP/1.0" | "HTTP/1.1") {
        Ok(())
    } else {
        Err(CodecError::BadVersion(version.to_string()))
    }
}

fn parse_headers(section: &[u8]) -> Result<Vec<(String, String)>, CodecError> {
    parse_headers_limited(section, MAX_HEADER_SECTION_BYTES)
}

fn parse_headers_limited(
    section: &[u8],
    max_header_bytes: usize,
) -> Result<Vec<(String, String)>, CodecError> {
    if section.len() > max_header_bytes {
        return Err(CodecError::LimitExceeded(format!(
            "header section exceeds {max_header_bytes} bytes"
        )));
    }
    let line_limit = if max_header_bytes > MAX_HEADER_SECTION_BYTES {
        max_header_bytes
    } else {
        MAX_HEADER_LINE_BYTES
    };
    let s = str::from_utf8(section)
        .map_err(|_| CodecError::BadHeader("non-UTF-8 header bytes".into()))?;
    let mut out = Vec::new();
    for line in s.split("\r\n") {
        if line.is_empty() {
            continue;
        }
        if line.len() > line_limit {
            return Err(CodecError::LimitExceeded(format!(
                "header line exceeds {line_limit} bytes"
            )));
        }
        let colon = line
            .find(':')
            .ok_or_else(|| CodecError::BadHeader(line.into()))?;
        let name_raw = &line[..colon];
        if name_raw != name_raw.trim() {
            return Err(CodecError::BadHeader(
                "whitespace before header colon".into(),
            ));
        }
        validate_header_name(name_raw)?;
        let value = line[colon + 1..].trim().to_string();
        validate_header_value(&value)?;
        let name = name_raw.to_string();
        out.push((name, value));
    }
    Ok(out)
}

fn checked_body_len(len: usize) -> Result<(), CodecError> {
    if len > MAX_DECODED_BODY_BYTES {
        return Err(CodecError::LimitExceeded(format!(
            "decoded body exceeds {MAX_DECODED_BODY_BYTES} bytes"
        )));
    }
    Ok(())
}

fn checked_add_body_len(current: usize, add: usize) -> Result<usize, CodecError> {
    let next = current
        .checked_add(add)
        .ok_or_else(|| CodecError::LimitExceeded("decoded body length overflow".into()))?;
    checked_body_len(next)?;
    Ok(next)
}

fn content_length(headers: &[(String, String)]) -> Result<Option<usize>, CodecError> {
    let mut seen: Option<&str> = None;
    for value in case_insensitive_values(headers, "content-length") {
        let normalized = value.trim();
        if let Some(prev) = seen {
            if prev != normalized {
                return Err(CodecError::BadHeader(
                    "conflicting content-length headers".into(),
                ));
            }
        } else {
            seen = Some(normalized);
        }
    }
    seen.map(|cl| {
        cl.parse()
            .map_err(|_| CodecError::BadHeader(format!("invalid content-length {}", cl)))
    })
    .transpose()
}

fn transfer_encoding(headers: &[(String, String)]) -> Result<Option<Vec<String>>, CodecError> {
    let values: Vec<&str> = case_insensitive_values(headers, "transfer-encoding").collect();
    if values.is_empty() {
        return Ok(None);
    }
    let mut tokens = Vec::new();
    for value in values {
        for token in value.split(',') {
            let token = token.trim();
            if token.is_empty() {
                return Err(CodecError::BadHeader(
                    "empty transfer-encoding token".into(),
                ));
            }
            tokens.push(token.to_ascii_lowercase());
        }
    }
    Ok(Some(tokens))
}

fn parse_chunk_size_line(line: &[u8]) -> Result<usize, CodecError> {
    let size_str = str::from_utf8(line)
        .map_err(|_| CodecError::BadChunkEncoding("non-UTF-8 chunk size".into()))?;
    let (size_hex, extension) = size_str
        .split_once(';')
        .map_or((size_str, None), |(size, extension)| {
            (size, Some(extension))
        });
    if extension.is_some_and(|extension| extension.len() > MAX_CHUNK_EXTENSION_BYTES) {
        return Err(CodecError::LimitExceeded(format!(
            "chunk extension exceeds {MAX_CHUNK_EXTENSION_BYTES} bytes"
        )));
    }
    if size_hex.is_empty() || !size_hex.as_bytes().iter().all(|b| b.is_ascii_hexdigit()) {
        return Err(CodecError::BadChunkEncoding(format!(
            "bad chunk size {}",
            size_hex
        )));
    }
    usize::from_str_radix(size_hex, 16)
        .map_err(|_| CodecError::BadChunkEncoding(format!("bad chunk size {}", size_hex)))
}

fn validate_chunk_size_prefix(prefix: &[u8]) -> Result<(), CodecError> {
    let line = prefix.strip_suffix(b"\r").unwrap_or(prefix);
    if line.is_empty() {
        return Ok(());
    }
    if line.iter().any(|byte| matches!(*byte, b'\r' | b'\n')) {
        return Err(CodecError::BadChunkEncoding(
            "invalid byte in chunk size prefix".into(),
        ));
    }
    let (size, extension) = match line.iter().position(|byte| *byte == b';') {
        Some(index) => (&line[..index], Some(&line[index + 1..])),
        None => (line, None),
    };
    if size.is_empty() || !size.iter().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(CodecError::BadChunkEncoding("bad chunk size prefix".into()));
    }
    if extension.is_some_and(|extension| extension.len() > MAX_CHUNK_EXTENSION_BYTES) {
        return Err(CodecError::LimitExceeded(format!(
            "chunk extension exceeds {MAX_CHUNK_EXTENSION_BYTES} bytes"
        )));
    }
    Ok(())
}

fn decode_framing(headers: &[(String, String)]) -> Result<Option<BodyFraming>, CodecError> {
    let te = transfer_encoding(headers)?;
    let cl = content_length(headers)?;
    if te.is_some() && cl.is_some() {
        return Err(CodecError::BadHeader(
            "content-length with transfer-encoding".into(),
        ));
    }
    if let Some(tokens) = te {
        if tokens.last().map(String::as_str) != Some("chunked") {
            return Err(CodecError::BadHeader(
                "transfer-encoding chunked must be final".into(),
            ));
        }
        if tokens.iter().any(|t| t != "chunked") {
            return Err(CodecError::BadHeader(
                "unsupported transfer-encoding".into(),
            ));
        }
        return Ok(Some(BodyFraming::Chunked));
    }
    if let Some(n) = cl {
        checked_body_len(n)?;
        Ok(Some(BodyFraming::Length(n)))
    } else {
        Ok(None)
    }
}

pub fn parse_request_head(bytes: &[u8]) -> Result<RequestHead, CodecError> {
    parse_request_head_with_limit(bytes, MAX_HEADER_SECTION_BYTES)
}

pub fn parse_request_head_with_limit(
    bytes: &[u8],
    max_header_bytes: usize,
) -> Result<RequestHead, CodecError> {
    let header_section = bytes;
    if header_section.len() > max_header_bytes {
        return Err(CodecError::LimitExceeded(format!(
            "header section exceeds {max_header_bytes} bytes"
        )));
    }
    let (start_line_bytes, headers_bytes): (&[u8], &[u8]) =
        match header_section.windows(2).position(|w| w == b"\r\n") {
            Some(crlf) => (&header_section[..crlf], &header_section[crlf + 2..]),
            None => (header_section, &[][..]),
        };
    let start_line = str::from_utf8(start_line_bytes)
        .map_err(|_| CodecError::BadStartLine("non-UTF-8 start line".into()))?;
    let parts: Vec<&str> = start_line.splitn(3, ' ').collect();
    if parts.len() != 3 {
        return Err(CodecError::BadStartLine(start_line.into()));
    }
    let method = parts[0].to_string();
    let target = parts[1].to_string();
    let version = parts[2].to_string();
    validate_http_version(&version)?;

    let headers = parse_headers_limited(headers_bytes, max_header_bytes)?;
    Ok(RequestHead {
        method,
        target,
        version,
        headers,
    })
}

pub fn parse_request(bytes: &[u8]) -> Result<ParsedRequest, CodecError> {
    parse_request_with_limit(bytes, MAX_HEADER_SECTION_BYTES)
}

pub fn parse_request_with_limit(
    bytes: &[u8],
    max_header_bytes: usize,
) -> Result<ParsedRequest, CodecError> {
    let header_end = find_header_end(bytes).ok_or(CodecError::Truncated)?;
    let head = parse_request_head_with_limit(&bytes[..header_end - 4], max_header_bytes)?;
    let body_section = &bytes[header_end..];
    let body = decode_body_exact(&head.headers, body_section)?;

    let is_chunked = head.headers.iter().any(|(k, v)| {
        k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked")
    });
    let trailers = if is_chunked {
        parse_chunked_trailers(body_section)
    } else {
        Vec::new()
    };
    Ok(ParsedRequest {
        method: head.method,
        target: head.target,
        version: head.version,
        headers: head.headers,
        body,
        trailers,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseHead {
    pub version: String,
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
}

fn parse_head_section(header_section: &[u8]) -> Result<ResponseHead, CodecError> {
    parse_head_section_limited(header_section, MAX_HEADER_SECTION_BYTES)
}

fn parse_head_section_limited(
    header_section: &[u8],
    max_header_bytes: usize,
) -> Result<ResponseHead, CodecError> {
    if header_section.len() > max_header_bytes {
        return Err(CodecError::LimitExceeded(format!(
            "header section exceeds {max_header_bytes} bytes"
        )));
    }
    let (status_line_bytes, headers_bytes): (&[u8], &[u8]) =
        match header_section.windows(2).position(|w| w == b"\r\n") {
            Some(crlf) => (&header_section[..crlf], &header_section[crlf + 2..]),
            None => (header_section, &[][..]),
        };
    let status_line = str::from_utf8(status_line_bytes)
        .map_err(|_| CodecError::BadStartLine("non-UTF-8 status line".into()))?;
    let parts: Vec<&str> = status_line.splitn(3, ' ').collect();
    if parts.len() < 2 {
        return Err(CodecError::BadStartLine(status_line.into()));
    }
    let version = parts[0].to_string();
    if !matches!(version.as_str(), "HTTP/0.9" | "HTTP/1.0" | "HTTP/1.1") {
        return Err(CodecError::BadVersion(version));
    }
    let status: u16 = parts[1]
        .parse()
        .map_err(|_| CodecError::BadStatus(parts[1].into()))?;
    let reason = if parts.len() == 3 {
        parts[2].to_string()
    } else {
        String::new()
    };
    let headers = parse_headers_limited(headers_bytes, max_header_bytes)?;
    Ok(ResponseHead {
        version,
        status,
        reason,
        headers,
    })
}

pub fn parse_response(bytes: &[u8]) -> Result<ParsedResponse, CodecError> {
    let header_end = find_header_end(bytes).ok_or(CodecError::Truncated)?;
    let head = parse_head_section(&bytes[..header_end - 4])?;
    let body = decode_body_exact(&head.headers, &bytes[header_end..])?;
    Ok(ParsedResponse {
        version: head.version,
        status: head.status,
        reason: head.reason,
        headers: head.headers,
        body,
    })
}

fn decode_body(headers: &[(String, String)], body_bytes: &[u8]) -> Result<Vec<u8>, CodecError> {
    match decode_framing(headers)? {
        Some(BodyFraming::Chunked) => return chunked_decode(body_bytes),
        Some(BodyFraming::Length(n)) => {
            checked_body_len(n)?;
            if body_bytes.len() < n {
                return Err(CodecError::ContentLengthMismatch);
            }
            return Ok(body_bytes[..n].to_vec());
        }
        Some(BodyFraming::Empty) => return Ok(Vec::new()),
        Some(BodyFraming::Eof) | None => {}
    }
    checked_body_len(body_bytes.len())?;
    Ok(body_bytes.to_vec())
}

fn decode_body_exact(
    headers: &[(String, String)],
    body_bytes: &[u8],
) -> Result<Vec<u8>, CodecError> {
    match decode_framing(headers)? {
        Some(BodyFraming::Length(n)) if body_bytes.len() != n => {
            Err(CodecError::ContentLengthMismatch)
        }
        _ => decode_body(headers, body_bytes),
    }
}

pub fn message_consumed_len(bytes: &[u8]) -> Result<usize, CodecError> {
    message_consumed_len_with_limit(bytes, MAX_HEADER_SECTION_BYTES)
}

pub fn message_consumed_len_with_limit(
    bytes: &[u8],
    max_header_bytes: usize,
) -> Result<usize, CodecError> {
    let header_end = find_header_end(bytes).ok_or(CodecError::Truncated)?;
    let header_section = &bytes[..header_end - 4];
    if header_section.len() > max_header_bytes {
        return Err(CodecError::LimitExceeded(format!(
            "header section exceeds {max_header_bytes} bytes"
        )));
    }
    let (_, headers_bytes): (&[u8], &[u8]) =
        match header_section.windows(2).position(|w| w == b"\r\n") {
            Some(crlf) => (&header_section[..crlf], &header_section[crlf + 2..]),
            None => (header_section, &[][..]),
        };
    let headers = parse_headers_limited(headers_bytes, max_header_bytes)?;
    match decode_framing(&headers)? {
        Some(BodyFraming::Length(n)) => {
            if bytes[header_end..].len() < n {
                return Err(CodecError::ContentLengthMismatch);
            }
            Ok(header_end + n)
        }
        Some(BodyFraming::Chunked) => {
            chunked_consumed_len(&bytes[header_end..]).map(|n| header_end + n)
        }
        _ => Ok(header_end),
    }
}

pub fn try_serialize_request_with(
    method: &str,
    target: &str,
    headers: &[(String, String)],
    body: &[u8],
    allow_auto_content_length: bool,
) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    out.extend_from_slice(method.as_bytes());
    out.push(b' ');
    out.extend_from_slice(target.as_bytes());
    out.extend_from_slice(b" HTTP/1.1\r\n");
    let auto_content_length = allow_auto_content_length
        && !(body.is_empty() && method_omits_bodyless_content_length(method));
    write_headers(&mut out, headers, body.len(), auto_content_length)?;
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(body);
    Ok(out)
}

pub fn try_serialize_request(
    method: &str,
    target: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    out.extend_from_slice(method.as_bytes());
    out.push(b' ');
    out.extend_from_slice(target.as_bytes());
    out.extend_from_slice(b" HTTP/1.1\r\n");

    let auto_content_length = !(body.is_empty() && method_omits_bodyless_content_length(method));
    write_headers(&mut out, headers, body.len(), auto_content_length)?;
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(body);
    Ok(out)
}

fn method_omits_bodyless_content_length(method: &str) -> bool {
    matches!(
        method.to_ascii_uppercase().as_str(),
        "GET" | "HEAD" | "DELETE" | "OPTIONS" | "TRACE" | "CONNECT"
    )
}

pub fn serialize_request(
    method: &str,
    target: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Vec<u8> {
    try_serialize_request(method, target, headers, body).expect("invalid HTTP request header")
}

pub fn try_serialize_response(
    status: u16,
    reason: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    out.extend_from_slice(b"HTTP/1.1 ");
    out.extend_from_slice(status.to_string().as_bytes());
    out.push(b' ');
    out.extend_from_slice(reason.as_bytes());
    out.extend_from_slice(b"\r\n");

    write_headers(&mut out, headers, body.len(), true)?;
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(body);
    Ok(out)
}

pub fn try_serialize_response_head(
    status: u16,
    reason: &str,
    headers: &[(String, String)],
) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    out.extend_from_slice(b"HTTP/1.1 ");
    out.extend_from_slice(status.to_string().as_bytes());
    out.push(b' ');
    out.extend_from_slice(reason.as_bytes());
    out.extend_from_slice(b"\r\n");
    write_headers(&mut out, headers, 0, false)?;
    out.extend_from_slice(b"\r\n");
    Ok(out)
}

pub fn serialize_response(
    status: u16,
    reason: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Vec<u8> {
    try_serialize_response(status, reason, headers, body).expect("invalid HTTP response header")
}

fn write_headers(
    out: &mut Vec<u8>,
    headers: &[(String, String)],
    body_len: usize,
    auto_content_length: bool,
) -> Result<(), CodecError> {
    let mut has_cl = false;
    let mut has_te = false;
    for (n, v) in headers {
        validate_header_name(n)?;
        validate_header_value(v)?;
        let lower = n.to_ascii_lowercase();
        if lower == "content-length" {
            has_cl = true;
        }
        if lower == "transfer-encoding" {
            has_te = true;
        }
        out.extend_from_slice(n.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(v.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    if has_cl && has_te {
        return Err(CodecError::BadHeader(
            "content-length with transfer-encoding".into(),
        ));
    }

    if auto_content_length && !has_cl && !has_te {
        out.extend_from_slice(b"Content-Length: ");
        out.extend_from_slice(body_len.to_string().as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    Ok(())
}

pub fn chunked_encode(chunks: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for c in chunks {
        out.extend_from_slice(format!("{:X}\r\n", c.len()).as_bytes());
        out.extend_from_slice(c);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"0\r\n\r\n");
    out
}

pub fn parse_chunked_trailers(bytes: &[u8]) -> Vec<(String, String)> {
    let mut trailers = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let Some(rel) = bytes[i..].windows(2).position(|w| w == b"\r\n") else {
            return trailers;
        };
        let line_end = rel + i;
        let Ok(size) = parse_chunk_size_line(&bytes[i..line_end]) else {
            return trailers;
        };
        i = line_end + 2;
        if size == 0 {
            loop {
                let Some(rel2) = bytes[i..].windows(2).position(|w| w == b"\r\n") else {
                    break;
                };
                if rel2 == 0 {
                    break;
                }
                let line = &bytes[i..i + rel2];
                if let Some(colon) = line.iter().position(|&b| b == b':') {
                    let name = String::from_utf8_lossy(&line[..colon]).trim().to_string();
                    let val = String::from_utf8_lossy(&line[colon + 1..])
                        .trim()
                        .to_string();
                    if !name.is_empty() {
                        trailers.push((name, val));
                    }
                }
                i += rel2 + 2;
            }
            return trailers;
        }
        i += size;
        if i + 2 > bytes.len() {
            return trailers;
        }
        i += 2;
    }
    trailers
}

pub fn chunked_decode(bytes: &[u8]) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut chunks = 0usize;
    while i < bytes.len() {

        let line_end = bytes[i..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or(CodecError::Truncated)?
            + i;
        let size = parse_chunk_size_line(&bytes[i..line_end])?;
        i = line_end + 2;
        if size == 0 {

            if !bytes[i..].starts_with(b"\r\n") {

                bytes[i..]
                    .windows(2)
                    .position(|w| w == b"\r\n")
                    .ok_or_else(|| CodecError::BadChunkEncoding("missing terminator".into()))?;
            }
            return Ok(out);
        }
        if chunks >= MAX_CHUNK_COUNT {
            return Err(CodecError::LimitExceeded(format!(
                "chunk count exceeds {MAX_CHUNK_COUNT}"
            )));
        }
        chunks += 1;
        checked_add_body_len(out.len(), size)?;
        if i + size > bytes.len() {
            return Err(CodecError::BadChunkEncoding(
                "chunk size exceeds remaining bytes".into(),
            ));
        }
        out.extend_from_slice(&bytes[i..i + size]);
        i += size;

        if i + 2 > bytes.len() {
            return Err(CodecError::BadChunkEncoding(
                "incomplete: chunk CRLF not yet received".into(),
            ));
        }
        if &bytes[i..i + 2] != b"\r\n" {
            return Err(CodecError::BadChunkEncoding(
                "chunk not followed by CRLF".into(),
            ));
        }
        i += 2;
    }
    Err(CodecError::BadChunkEncoding(
        "no zero-chunk terminator".into(),
    ))
}

fn chunked_consumed_len(bytes: &[u8]) -> Result<usize, CodecError> {
    let mut i = 0;
    let mut chunks = 0usize;
    let mut decoded = 0usize;
    while i < bytes.len() {
        let line_end = bytes[i..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or(CodecError::Truncated)?
            + i;
        let size = parse_chunk_size_line(&bytes[i..line_end])?;
        i = line_end + 2;
        if size == 0 {
            if bytes[i..].starts_with(b"\r\n") {
                return Ok(i + 2);
            }
            let term = bytes[i..]
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .ok_or_else(|| CodecError::BadChunkEncoding("missing terminator".into()))?;
            return Ok(i + term + 4);
        }
        if chunks >= MAX_CHUNK_COUNT {
            return Err(CodecError::LimitExceeded(format!(
                "chunk count exceeds {MAX_CHUNK_COUNT}"
            )));
        }
        chunks += 1;
        decoded = checked_add_body_len(decoded, size)?;
        if i + size + 2 > bytes.len() {
            return Err(CodecError::Truncated);
        }
        i += size;
        if &bytes[i..i + 2] != b"\r\n" {
            return Err(CodecError::BadChunkEncoding(
                "chunk not followed by CRLF".into(),
            ));
        }
        i += 2;
    }
    Err(CodecError::Truncated)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyFraming {

    Chunked,

    Length(usize),

    Eof,

    Empty,
}

pub fn body_framing(head: &ResponseHead) -> Result<BodyFraming, CodecError> {

    if head.status < 200 || head.status == 204 || head.status == 304 {
        return Ok(BodyFraming::Empty);
    }
    decode_framing(&head.headers).map(|framing| framing.unwrap_or(BodyFraming::Eof))
}

pub fn request_body_framing(head: &RequestHead) -> Result<BodyFraming, CodecError> {
    Ok(decode_framing(&head.headers)?.unwrap_or(BodyFraming::Empty))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChunkState {

    Size,

    Data(usize),

    DataCrlf,

    Trailer,
}

pub struct ResponseDecoder {
    buf: Vec<u8>,
    header_scan_start: usize,
    head: Option<ResponseHead>,
    framing: BodyFraming,

    emitted: usize,
    chunks_seen: usize,
    chunk: ChunkState,
    complete: bool,

    closed: bool,

    trailers: Vec<(String, String)>,

    informational: Vec<ResponseHead>,
    max_header_bytes: usize,
}

impl Default for ResponseDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl ResponseDecoder {
    pub fn new() -> Self {
        ResponseDecoder {
            buf: Vec::new(),
            header_scan_start: 0,
            head: None,
            framing: BodyFraming::Eof,
            emitted: 0,
            chunks_seen: 0,
            chunk: ChunkState::Size,
            complete: false,
            closed: false,
            trailers: Vec::new(),
            informational: Vec::new(),
            max_header_bytes: MAX_HEADER_SECTION_BYTES,
        }
    }

    pub fn set_max_header_bytes(&mut self, max_header_bytes: usize) {
        self.max_header_bytes = max_header_bytes;
    }

    pub fn trailers(&self) -> &[(String, String)] {
        &self.trailers
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn validate_start_prefix(bytes: &[u8]) -> Result<(), CodecError> {

        let bytes = &bytes[bytes
            .iter()
            .take_while(|b| matches!(**b, b'\r' | b'\n'))
            .count()..];
        const HTTP_PREFIX: &[u8] = b"HTTP/";
        let checked = bytes.len().min(HTTP_PREFIX.len());
        if bytes[..checked] != HTTP_PREFIX[..checked] {
            return Err(CodecError::BadStartLine(
                "expected HTTP response start".into(),
            ));
        }
        Ok(())
    }

    pub fn unconsumed_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn close(&mut self) {
        self.closed = true;
        if self.head.is_some() && matches!(self.framing, BodyFraming::Eof) && self.buf.is_empty() {
            self.complete = true;
        }
    }

    pub fn take_informational(&mut self) -> Vec<ResponseHead> {
        std::mem::take(&mut self.informational)
    }

    pub fn head(&mut self) -> Result<Option<&ResponseHead>, CodecError> {
        while self.head.is_none() {
            let Some(end) = find_header_end_from(&self.buf, self.header_scan_start) else {
                if self.buf.len().saturating_sub(3) > self.max_header_bytes {
                    return Err(CodecError::LimitExceeded(format!(
                        "header section exceeds {} bytes",
                        self.max_header_bytes
                    )));
                }
                if self.closed && !self.buf.is_empty() {
                    return Err(CodecError::Truncated);
                }
                self.header_scan_start = self.buf.len().saturating_sub(3);
                return Ok(None);
            };
            let head = parse_head_section_limited(&self.buf[..end - 4], self.max_header_bytes)?;

            if (100..200).contains(&head.status) && head.status != 101 {
                self.buf.drain(..end);
                self.header_scan_start = 0;
                self.informational.push(head);
                continue;
            }
            self.framing = body_framing(&head)?;
            self.buf.drain(..end);
            if matches!(self.framing, BodyFraming::Empty | BodyFraming::Length(0)) {
                self.complete = true;
            }
            self.head = Some(head);
        }
        Ok(self.head.as_ref())
    }

    pub fn framing(&mut self) -> Result<Option<BodyFraming>, CodecError> {
        if self.head()?.is_none() {
            return Ok(None);
        }
        Ok(Some(self.framing))
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn read_body(&mut self) -> Result<Vec<u8>, CodecError> {
        if self.head()?.is_none() || self.complete {
            return Ok(Vec::new());
        }
        match self.framing {
            BodyFraming::Empty => Ok(Vec::new()),
            BodyFraming::Length(n) => {
                checked_body_len(n)?;
                let want = n - self.emitted;
                let take = want.min(self.buf.len());
                let out: Vec<u8> = self.buf.drain(..take).collect();
                self.emitted += take;
                if self.emitted == n {
                    self.complete = true;
                } else if self.closed {
                    return Err(CodecError::ContentLengthMismatch);
                }
                Ok(out)
            }
            BodyFraming::Eof => {
                checked_add_body_len(self.emitted, self.buf.len())?;
                let out: Vec<u8> = self.buf.drain(..).collect();
                self.emitted += out.len();

                if self.closed {
                    self.complete = true;
                }
                Ok(out)
            }
            BodyFraming::Chunked => self.read_chunked(),
        }
    }

    fn read_chunked(&mut self) -> Result<Vec<u8>, CodecError> {
        let mut out = Vec::new();
        loop {
            match self.chunk {
                ChunkState::Size => {
                    let Some(line_end) = self.buf.windows(2).position(|w| w == b"\r\n") else {
                        validate_chunk_size_prefix(&self.buf)?;
                        if self.closed {
                            return Err(CodecError::BadChunkEncoding(
                                "connection closed mid chunk-size".into(),
                            ));
                        }
                        return Ok(out);
                    };
                    let size = parse_chunk_size_line(&self.buf[..line_end])?;
                    self.buf.drain(..line_end + 2);
                    self.chunk = if size == 0 {
                        ChunkState::Trailer
                    } else {
                        if self.chunks_seen >= MAX_CHUNK_COUNT {
                            return Err(CodecError::LimitExceeded(format!(
                                "chunk count exceeds {MAX_CHUNK_COUNT}"
                            )));
                        }
                        self.chunks_seen += 1;
                        checked_add_body_len(self.emitted, size)?;
                        ChunkState::Data(size)
                    };
                }
                ChunkState::Data(remaining) => {
                    if self.buf.is_empty() {
                        if self.closed {
                            return Err(CodecError::BadChunkEncoding(
                                "connection closed mid chunk".into(),
                            ));
                        }
                        return Ok(out);
                    }
                    let take = remaining.min(self.buf.len());
                    checked_add_body_len(self.emitted, take)?;
                    out.extend(self.buf.drain(..take));
                    self.emitted += take;
                    self.chunk = if take == remaining {
                        ChunkState::DataCrlf
                    } else {
                        ChunkState::Data(remaining - take)
                    };
                }
                ChunkState::DataCrlf => {
                    if self.buf.len() < 2 {
                        return Ok(out);
                    }
                    if &self.buf[..2] != b"\r\n" {
                        return Err(CodecError::BadChunkEncoding("missing chunk CRLF".into()));
                    }
                    self.buf.drain(..2);
                    self.chunk = ChunkState::Size;
                }
                ChunkState::Trailer => {

                    loop {
                        let Some(rel) = self.buf.windows(2).position(|w| w == b"\r\n") else {
                            return Ok(out);
                        };
                        if rel == 0 {
                            self.buf.drain(..2);
                            self.complete = true;
                            return Ok(out);
                        }
                        let line: Vec<u8> = self.buf.drain(..rel + 2).collect();
                        if let Some(colon) = line.iter().position(|&b| b == b':') {
                            let name = String::from_utf8_lossy(&line[..colon]).trim().to_string();
                            let val = String::from_utf8_lossy(&line[colon + 1..rel])
                                .trim()
                                .to_string();
                            if !name.is_empty() {
                                self.trailers.push((name, val));
                            }
                        }
                    }
                }
            }
        }
    }
}

pub struct RequestDecoder {
    buf: Vec<u8>,
    header_scan_start: usize,
    head: Option<RequestHead>,
    framing: BodyFraming,
    emitted: usize,
    chunks_seen: usize,
    chunk: ChunkState,
    complete: bool,
    closed: bool,
    trailers: Vec<(String, String)>,
    max_header_bytes: usize,
}

impl Default for RequestDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl RequestDecoder {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            header_scan_start: 0,
            head: None,
            framing: BodyFraming::Empty,
            emitted: 0,
            chunks_seen: 0,
            chunk: ChunkState::Size,
            complete: false,
            closed: false,
            trailers: Vec::new(),
            max_header_bytes: MAX_HEADER_SECTION_BYTES,
        }
    }

    pub fn set_max_header_bytes(&mut self, max_header_bytes: usize) {
        self.max_header_bytes = max_header_bytes;
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn unconsumed_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn trailers(&self) -> &[(String, String)] {
        &self.trailers
    }

    pub fn close(&mut self) {
        self.closed = true;
        if self.head.is_some() && matches!(self.framing, BodyFraming::Empty) {
            self.complete = true;
        }
    }

    pub fn head(&mut self) -> Result<Option<&RequestHead>, CodecError> {
        if self.head.is_none() {
            let Some(end) = find_header_end_from(&self.buf, self.header_scan_start) else {
                if self.buf.len().saturating_sub(3) > self.max_header_bytes {
                    return Err(CodecError::LimitExceeded(format!(
                        "header section exceeds {} bytes",
                        self.max_header_bytes
                    )));
                }
                if self.closed && !self.buf.is_empty() {
                    return Err(CodecError::Truncated);
                }
                self.header_scan_start = self.buf.len().saturating_sub(3);
                return Ok(None);
            };
            let head = parse_request_head_with_limit(&self.buf[..end - 4], self.max_header_bytes)?;
            self.framing = request_body_framing(&head)?;
            self.buf.drain(..end);
            if matches!(self.framing, BodyFraming::Empty | BodyFraming::Length(0)) {
                self.complete = true;
            }
            self.head = Some(head);
        }
        Ok(self.head.as_ref())
    }

    pub fn framing(&mut self) -> Result<Option<BodyFraming>, CodecError> {
        if self.head()?.is_none() {
            return Ok(None);
        }
        Ok(Some(self.framing))
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn read_body(&mut self) -> Result<Vec<u8>, CodecError> {
        if self.head()?.is_none() || self.complete {
            return Ok(Vec::new());
        }
        match self.framing {
            BodyFraming::Empty => Ok(Vec::new()),
            BodyFraming::Length(n) => {
                checked_body_len(n)?;
                let take = (n - self.emitted).min(self.buf.len());
                let out: Vec<u8> = self.buf.drain(..take).collect();
                self.emitted += take;
                if self.emitted == n {
                    self.complete = true;
                } else if self.closed {
                    return Err(CodecError::ContentLengthMismatch);
                }
                Ok(out)
            }
            BodyFraming::Chunked => self.read_chunked(),
            BodyFraming::Eof => unreachable!("request framing never resolves to EOF"),
        }
    }

    fn read_chunked(&mut self) -> Result<Vec<u8>, CodecError> {
        let mut out = Vec::new();
        loop {
            match self.chunk {
                ChunkState::Size => {
                    let Some(line_end) = self.buf.windows(2).position(|w| w == b"\r\n") else {
                        validate_chunk_size_prefix(&self.buf)?;
                        if self.closed {
                            return Err(CodecError::BadChunkEncoding(
                                "connection closed mid chunk-size".into(),
                            ));
                        }
                        return Ok(out);
                    };
                    let size = parse_chunk_size_line(&self.buf[..line_end])?;
                    self.buf.drain(..line_end + 2);
                    self.chunk = if size == 0 {
                        ChunkState::Trailer
                    } else {
                        if self.chunks_seen >= MAX_CHUNK_COUNT {
                            return Err(CodecError::LimitExceeded(format!(
                                "chunk count exceeds {MAX_CHUNK_COUNT}"
                            )));
                        }
                        self.chunks_seen += 1;
                        checked_add_body_len(self.emitted, size)?;
                        ChunkState::Data(size)
                    };
                }
                ChunkState::Data(remaining) => {
                    if self.buf.is_empty() {
                        if self.closed {
                            return Err(CodecError::BadChunkEncoding(
                                "connection closed mid chunk".into(),
                            ));
                        }
                        return Ok(out);
                    }
                    let take = remaining.min(self.buf.len());
                    checked_add_body_len(self.emitted, take)?;
                    out.extend(self.buf.drain(..take));
                    self.emitted += take;
                    self.chunk = if take == remaining {
                        ChunkState::DataCrlf
                    } else {
                        ChunkState::Data(remaining - take)
                    };
                }
                ChunkState::DataCrlf => {
                    if self.buf.len() < 2 {
                        return Ok(out);
                    }
                    if &self.buf[..2] != b"\r\n" {
                        return Err(CodecError::BadChunkEncoding("missing chunk CRLF".into()));
                    }
                    self.buf.drain(..2);
                    self.chunk = ChunkState::Size;
                }
                ChunkState::Trailer => loop {
                    let Some(rel) = self.buf.windows(2).position(|w| w == b"\r\n") else {
                        if self.closed {
                            return Err(CodecError::BadChunkEncoding(
                                "connection closed mid trailer".into(),
                            ));
                        }
                        return Ok(out);
                    };
                    if rel == 0 {
                        self.buf.drain(..2);
                        self.complete = true;
                        return Ok(out);
                    }
                    let line: Vec<u8> = self.buf.drain(..rel + 2).collect();
                    if let Some(colon) = line.iter().position(|&b| b == b':') {
                        let name = String::from_utf8_lossy(&line[..colon]).trim().to_string();
                        let value = String::from_utf8_lossy(&line[colon + 1..rel])
                            .trim()
                            .to_string();
                        if !name.is_empty() {
                            self.trailers.push((name, value));
                        }
                    }
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_decoder_admits_a_fragmented_head_and_waits_for_declared_body() {
        let mut decoder = RequestDecoder::new();
        decoder.push(b"POST /upload HTTP/1.1\r\nHost: example.test\r\nContent-");
        assert!(decoder
            .head()
            .expect("incomplete head is admissible")
            .is_none());

        decoder.push(b"Length: 5\r\n\r\nab");
        assert_eq!(
            decoder.head().expect("complete head").expect("head").target,
            "/upload"
        );
        assert_eq!(
            decoder.framing().expect("framing"),
            Some(BodyFraming::Length(5))
        );
        assert_eq!(decoder.read_body().expect("first body prefix"), b"ab");
        assert!(!decoder.is_complete());

        decoder.push(b"cde");
        assert_eq!(decoder.read_body().expect("second body prefix"), b"cde");
        assert!(decoder.is_complete());
    }

    #[test]
    fn request_decoder_uses_empty_framing_without_body_headers() {
        let mut decoder = RequestDecoder::new();
        decoder.push(b"GET / HTTP/1.1\r\nHost: example.test\r\n\r\nnext");
        assert_eq!(
            decoder.framing().expect("framing"),
            Some(BodyFraming::Empty)
        );
        assert!(decoder.is_complete());
        assert_eq!(decoder.unconsumed_bytes(), b"next");
    }

    #[test]
    fn request_decoder_decodes_chunked_prefixes_and_trailers() {
        let mut decoder = RequestDecoder::new();
        decoder.push(b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc");
        assert_eq!(decoder.read_body().expect("first chunk prefix"), b"abc");
        assert!(!decoder.is_complete());
        decoder.push(b"\r\n0\r\nX-Trace: yes\r\n\r\n");
        assert_eq!(decoder.read_body().expect("terminator"), b"");
        assert!(decoder.is_complete());
        assert_eq!(
            decoder.trailers(),
            &[("X-Trace".to_string(), "yes".to_string())]
        );
    }

    #[test]
    fn request_head_accepts_a_valid_content_length_prefix_before_body_completion() {
        let head = parse_request_head(
            b"POST /upload HTTP/1.1\r\nHost: example.test\r\nContent-Length: 12\r\n",
        )
        .expect("valid request head");
        assert_eq!(head.method, "POST");
        assert_eq!(head.target, "/upload");
        assert_eq!(head.version, "HTTP/1.1");
        assert_eq!(head.headers.len(), 2);
        assert_eq!(
            parse_request(
                b"POST /upload HTTP/1.1\r\nHost: example.test\r\nContent-Length: 12\r\n\r\npart"
            ),
            Err(CodecError::ContentLengthMismatch)
        );
    }

    #[test]
    fn request_head_keeps_malformed_start_lines_out_of_incremental_admission() {
        assert!(matches!(
            parse_request_head(b"POST /upload\r\nHost: example.test"),
            Err(CodecError::BadStartLine(_))
        ));
    }
}
