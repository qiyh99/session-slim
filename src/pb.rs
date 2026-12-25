use anyhow::{bail, Result};

/// A single lossless Protobuf wire field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PbField {
    pub field_num: u32,
    pub wire_type: u8,
    pub value: PbValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PbValue {
    Varint(u64),
    Fixed64([u8; 8]),
    Bytes(Vec<u8>),
    Fixed32([u8; 4]),
}

pub fn decode_varint(buf: &[u8], pos: &mut usize) -> Result<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= buf.len() {
            bail!("unexpected EOF while decoding varint");
        }
        let b = buf[*pos];
        *pos += 1;
        if shift >= 64 || (shift == 63 && b > 1) {
            bail!("varint overflow");
        }
        val |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift += 7;
    }
}

pub fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

pub fn parse_message(buf: &[u8]) -> Result<Vec<PbField>> {
    let mut pos = 0;
    let mut fields = Vec::new();
    while pos < buf.len() {
        let tag = decode_varint(buf, &mut pos)?;
        let field_num = (tag >> 3) as u32;
        let wire_type = (tag & 7) as u8;
        if field_num == 0 {
            bail!("invalid protobuf field_num 0");
        }
        let value = match wire_type {
            0 => PbValue::Varint(decode_varint(buf, &mut pos)?),
            1 => {
                if pos + 8 > buf.len() {
                    bail!("unexpected EOF for fixed64");
                }
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&buf[pos..pos + 8]);
                pos += 8;
                PbValue::Fixed64(arr)
            }
            2 => {
                let len = decode_varint(buf, &mut pos)? as usize;
                if pos + len > buf.len() {
                    bail!("unexpected EOF for length-delimited field");
                }
                let bytes = buf[pos..pos + len].to_vec();
                pos += len;
                PbValue::Bytes(bytes)
            }
            5 => {
                if pos + 4 > buf.len() {
                    bail!("unexpected EOF for fixed32");
                }
                let mut arr = [0u8; 4];
                arr.copy_from_slice(&buf[pos..pos + 4]);
                pos += 4;
                PbValue::Fixed32(arr)
            }
            other => bail!("unsupported wire type {other}"),
        };
        fields.push(PbField {
            field_num,
            wire_type,
            value,
        });
    }
    Ok(fields)
}

pub fn encode_message(fields: &[PbField]) -> Vec<u8> {
    let mut out = Vec::new();
    for f in fields {
        let tag = ((f.field_num as u64) << 3) | (f.wire_type as u64);
        encode_varint(tag, &mut out);
        match &f.value {
            PbValue::Varint(v) => encode_varint(*v, &mut out),
            PbValue::Fixed64(b) => out.extend_from_slice(b),
            PbValue::Bytes(b) => {
                encode_varint(b.len() as u64, &mut out);
                out.extend_from_slice(b);
            }
            PbValue::Fixed32(b) => out.extend_from_slice(b),
        }
    }
    out
}

pub fn get_varint(fields: &[PbField], field_num: u32) -> Option<u64> {
    fields.iter().find_map(|f| match (&f.value, f.field_num == field_num) {
        (PbValue::Varint(v), true) => Some(*v),
        _ => None,
    })
}

pub fn get_bytes(fields: &[PbField], field_num: u32) -> Option<&[u8]> {
    fields.iter().find_map(|f| match (&f.value, f.field_num == field_num) {
        (PbValue::Bytes(b), true) => Some(b.as_slice()),
        _ => None,
    })
}

/// Set or remove a varint field (if `omit_if_zero` and `val == 0`, removes it per proto3).
pub fn set_varint(fields: &mut Vec<PbField>, field_num: u32, val: u64, omit_if_zero: bool) {
    if omit_if_zero && val == 0 {
        fields.retain(|f| f.field_num != field_num);
        return;
    }
    if let Some(existing) = fields.iter_mut().find(|f| f.field_num == field_num) {
        existing.wire_type = 0;
        existing.value = PbValue::Varint(val);
    } else {
        fields.push(PbField {
            field_num,
            wire_type: 0,
            value: PbValue::Varint(val),
        });
        fields.sort_by_key(|f| f.field_num);
    }
}

pub fn set_bytes(fields: &mut Vec<PbField>, field_num: u32, data: Vec<u8>) {
    if let Some(existing) = fields.iter_mut().find(|f| f.field_num == field_num) {
        existing.wire_type = 2;
        existing.value = PbValue::Bytes(data);
    } else {
        fields.push(PbField {
            field_num,
            wire_type: 2,
            value: PbValue::Bytes(data),
        });
        fields.sort_by_key(|f| f.field_num);
    }
}

/// Extract printable UTF-8 substrings from a protobuf blob for inspection (truncated previews).
pub fn extract_printable_snippets(buf: &[u8], min_len: usize, max_snippets: usize) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(fields) = parse_message(buf) {
        collect_str_snippets(&fields, min_len, max_snippets, 100, 0, &mut out);
    }
    out
}

/// Extract full printable UTF-8 strings from a protobuf blob (for full detail viewer).
pub fn extract_full_strings(buf: &[u8], min_len: usize, max_items: usize) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(fields) = parse_message(buf) {
        collect_str_snippets(&fields, min_len, max_items, 8000, 0, &mut out);
    }
    out
}

fn collect_str_snippets(
    fields: &[PbField],
    min_len: usize,
    max_snippets: usize,
    max_chars_each: usize,
    depth: usize,
    out: &mut Vec<String>,
) {
    if out.len() >= max_snippets || depth > 5 {
        return;
    }
    for f in fields {
        if out.len() >= max_snippets {
            break;
        }
        if let PbValue::Bytes(b) = &f.value {
            if let Ok(s) = std::str::from_utf8(b) {
                let clean: String = if max_chars_each <= 200 {
                    s.chars()
                        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
                        .collect()
                } else {
                    s.to_string()
                };
                let trimmed = clean.trim();
                let is_mostly_printable = !trimmed.is_empty()
                    && trimmed
                        .chars()
                        .all(|c| !c.is_control() || c == '\n' || c == '\r' || c == '\t');
                let is_uuid = trimmed.len() == 36 && trimmed.chars().filter(|&c| c == '-').count() == 4;
                if is_mostly_printable && trimmed.chars().count() >= min_len && !is_uuid {
                    if b.len() >= 2 && parse_message(b).is_ok() && trimmed.chars().any(|c| c == '$') {
                        if let Ok(sub) = parse_message(b) {
                            collect_str_snippets(&sub, min_len, max_snippets, max_chars_each, depth + 1, out);
                            continue;
                        }
                    }
                    let preview: String = trimmed.chars().take(max_chars_each).collect();
                    out.push(preview);
                    continue;
                }
            }
            if b.len() >= 2 {
                if let Ok(sub) = parse_message(b) {
                    collect_str_snippets(&sub, min_len, max_snippets, max_chars_each, depth + 1, out);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_patch() {
        let orig = vec![
            PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(b"traj-1".to_vec()) },
            PbField { field_num: 2, wire_type: 0, value: PbValue::Varint(15) },
            PbField { field_num: 3, wire_type: 0, value: PbValue::Varint(4) },
            PbField { field_num: 4, wire_type: 2, value: PbValue::Bytes(b"casc-1".to_vec()) },
        ];
        let raw = encode_message(&orig);
        let mut parsed = parse_message(&raw).unwrap();
        assert_eq!(parsed, orig);
        set_varint(&mut parsed, 2, 0, true);
        set_varint(&mut parsed, 3, 2, true);
        let reencoded = encode_message(&parsed);
        let reparsed = parse_message(&reencoded).unwrap();
        assert_eq!(get_varint(&reparsed, 2), None);
        assert_eq!(get_varint(&reparsed, 3), Some(2));
        assert_eq!(get_bytes(&reparsed, 1), Some(b"traj-1".as_slice()));
        assert_eq!(get_bytes(&reparsed, 4), Some(b"casc-1".as_slice()));
    }
}
