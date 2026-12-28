//! Only a complete stream of confirmed v1 records can authorize an undo.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::{de::DeserializeOwned, Deserialize};
use serde_json::Value;

use crate::error::{io_with_context, BzrError, Result};
use crate::types::query::Observation;

const LIMIT: u64 = 64 * 1024 * 1024;

pub(super) struct ReceiptFile {
    pub server: String,
    pub records: Vec<Record>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    version: u8,
    server: String,
    ids: Vec<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub id: u64,
    outcome: String,
    pub receipt: Receipt,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    pub last_change_time: String,
    pub changes: BTreeMap<String, Delta>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Delta {
    pub added: String,
    pub removed: String,
}

fn invalid(line: usize) -> BzrError {
    BzrError::input(format!(
        "Invalid undo receipt at line {line}. Use a complete v1 file with a receipt per ID."
    ))
}

fn decode<T: DeserializeOwned>(line: usize, bytes: &[u8]) -> Result<T> {
    let value = crate::client::strict_json(bytes).map_err(|_| invalid(line))?;
    // Serde also accepts positional arrays for structs. The file format does not.
    if !value.is_object() || (line > 1 && !object_receipt(&value)) {
        return Err(invalid(line));
    }
    serde_json::from_value(value).map_err(|_| invalid(line))
}

fn object_receipt(value: &Value) -> bool {
    value
        .pointer("/receipt/changes")
        .and_then(Value::as_object)
        .is_some_and(|map| {
            map.iter()
                .all(|(name, pair)| !name.is_empty() && pair.is_object())
        })
}

fn parse(bytes: &[u8]) -> Result<ReceiptFile> {
    let complete = bytes.strip_suffix(b"\n").ok_or_else(|| {
        BzrError::input(
            "Undo receipt is empty or truncated. Use a complete newline-terminated file.".into(),
        )
    })?;
    let mut lines = complete.split(|&b| b == b'\n');
    let header: Header = decode(1, lines.next().ok_or_else(|| invalid(1))?)?;
    if header.version != 1 || !(1..=1000).contains(&header.ids.len()) || header.ids.contains(&0) {
        return Err(invalid(1));
    }
    super::super::update::validate_unique_ids(header.ids.iter().copied())?;
    if crate::server_url::refuse_login(&header.server, "Undo receipt", None).is_err()
        || crate::server_url::inline_web_base(&header.server).is_none()
    {
        return Err(invalid(1));
    }

    let mut records = Vec::with_capacity(header.ids.len());
    for (index, id) in header.ids.into_iter().enumerate() {
        let line = index + 2;
        let record: Record = decode(line, lines.next().ok_or_else(|| invalid(line))?)?;
        if record.id != id
            || record.outcome != "confirmed"
            || !Observation::valid_time(&record.receipt.last_change_time)
        {
            return Err(invalid(line));
        }
        records.push(record);
    }
    if lines.next().is_some() {
        return Err(invalid(records.len() + 2));
    }
    Ok(ReceiptFile {
        server: header.server,
        records,
    })
}

pub(super) fn read(path: &Path) -> Result<ReceiptFile> {
    let io = |error| io_with_context("reading bug undo receipt", &error);
    let wrong_file = || BzrError::input("Use a regular undo receipt file up to 64 MiB.".into());
    if path == Path::new("-") || !path.metadata().map_err(io)?.is_file() {
        return Err(wrong_file());
    }
    let file = File::open(path).map_err(io)?;
    let info = file.metadata().map_err(io)?;
    if !info.is_file() || info.len() > LIMIT {
        return Err(wrong_file());
    }
    let mut data = Vec::new();
    if file.take(LIMIT + 1).read_to_end(&mut data).map_err(io)? as u64 > LIMIT {
        return Err(wrong_file());
    }
    parse(&data)
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
