//! Minimal reader for dBase III tables (the `.dbf` part of a shapefile).
//!
//! Natural Earth ships its attribute tables as `.dbf` files. Only character
//! (`C`) and numeric (`N`) fields are needed here; other types are read as
//! trimmed text.

use std::collections::BTreeMap;

/// One field of the table header.
struct Field {
    name: String,
    offset: usize,
    length: usize,
}

/// A parsed table: field values by field name, one map per record.
pub struct Table {
    /// Records in file order, deleted records skipped.
    pub records: Vec<BTreeMap<String, String>>,
}

/// Parses a dBase III table.
///
/// # Errors
/// A readable message if the header is truncated or inconsistent.
pub fn parse(bytes: &[u8]) -> Result<Table, String> {
    let u16_at = |at: usize| -> Result<usize, String> {
        bytes
            .get(at..at + 2)
            .map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
            .ok_or_else(|| "dbf: truncated header".to_string())
    };
    let record_count = bytes
        .get(4..8)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or("dbf: truncated header")?;
    let header_len = u16_at(8)?;
    let record_len = u16_at(10)?;

    let mut fields = Vec::new();
    let mut offset = 1; // Byte 0 of each record is the deletion flag.
    let mut at = 32;
    while bytes.get(at).copied().ok_or("dbf: unterminated field list")? != 0x0d {
        let descriptor = bytes.get(at..at + 32).ok_or("dbf: truncated field descriptor")?;
        let name_end = descriptor[..11].iter().position(|&b| b == 0).unwrap_or(11);
        let name = String::from_utf8_lossy(&descriptor[..name_end]).into_owned();
        let length = usize::from(descriptor[16]);
        fields.push(Field { name, offset, length });
        offset += length;
        at += 32;
    }
    if offset != record_len {
        return Err(format!(
            "dbf: fields add up to {offset} bytes, records are {record_len}"
        ));
    }

    let mut records = Vec::with_capacity(record_count);
    for index in 0..record_count {
        let start = header_len + index * record_len;
        let record = bytes
            .get(start..start + record_len)
            .ok_or_else(|| format!("dbf: record {index} is truncated"))?;
        if record[0] == b'*' {
            continue;
        }
        let values = fields
            .iter()
            .map(|f| {
                let raw = &record[f.offset..f.offset + f.length];
                (f.name.clone(), String::from_utf8_lossy(raw).trim().to_string())
            })
            .collect();
        records.push(values);
    }
    Ok(Table { records })
}
