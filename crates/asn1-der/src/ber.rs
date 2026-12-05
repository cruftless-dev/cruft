use crate::{enc_tlv, validate_tag, DerError};

#[derive(Debug, Clone, PartialEq)]
pub enum BerError {
    Der(DerError),
    MissingEndOfContents,
    UnexpectedEndOfContents,
}

pub fn normalize_containers(input: &[u8]) -> Result<Vec<u8>, BerError> {
    fn value(input: &[u8], depth: usize) -> Result<(Vec<u8>, usize), BerError> {
        if depth >= 64 {
            return Err(BerError::Der(DerError::MaxDepthExceeded));
        }
        let tag = *input
            .first()
            .ok_or(BerError::Der(DerError::UnexpectedEnd))?;
        if tag == 0 {
            return Err(BerError::UnexpectedEndOfContents);
        }
        validate_tag(tag).map_err(BerError::Der)?;
        let first = *input.get(1).ok_or(BerError::Der(DerError::UnexpectedEnd))?;
        if first == 0xff {
            return Err(BerError::Der(DerError::InvalidLength));
        }
        let mut header = 2usize;
        let length = if first == 0x80 {
            if tag & 0x20 == 0 {
                return Err(BerError::Der(DerError::InvalidLength));
            }
            None
        } else if first < 0x80 {
            Some(first as usize)
        } else {
            let count = (first & 0x7f) as usize;
            let bytes = input
                .get(header..header + count)
                .ok_or(BerError::Der(DerError::UnexpectedEnd))?;
            let mut length = 0usize;
            for byte in bytes {
                length = length
                    .checked_mul(256)
                    .and_then(|n| n.checked_add(*byte as usize))
                    .ok_or(BerError::Der(DerError::InvalidLength))?;
            }
            header += count;
            Some(length)
        };
        let end = match length {
            Some(length) => Some(
                header
                    .checked_add(length)
                    .filter(|end| *end <= input.len())
                    .ok_or(BerError::Der(DerError::UnexpectedEnd))?,
            ),
            None => None,
        };
        if tag & 0x20 == 0 {
            let end = end.expect("primitive lengths are definite");
            return Ok((enc_tlv(tag, &input[header..end]), end));
        }
        let mut cursor = header;
        let mut content = Vec::new();
        loop {
            if let Some(end) = end {
                if cursor == end {
                    return Ok((enc_tlv(tag, &content), cursor));
                }
            } else {
                if input.get(cursor..cursor + 2) == Some(&[0, 0]) {
                    return Ok((enc_tlv(tag, &content), cursor + 2));
                }
                if cursor == input.len() {
                    return Err(BerError::MissingEndOfContents);
                }
            }
            let (child, used) = value(&input[cursor..end.unwrap_or(input.len())], depth + 1)?;
            content.extend_from_slice(&child);
            cursor += used;
        }
    }
    let (output, used) = value(input, 0)?;
    if used != input.len() {
        return Err(BerError::Der(DerError::TrailingData));
    }
    Ok(output)
}
