//! The `.bzr-manpages-v1` ownership record (ADR 0144).
//!
//! The record lists every page the generator installed in its output directory,
//! keyed by literal basename, with the SHA-256 of the installed bytes. Only a
//! page whose name and bytes match the record is the generator's to replace or
//! remove.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use sha2::{Digest, Sha256};

/// Reserved file name of the ownership record inside an output directory.
pub const MANIFEST_NAME: &str = ".bzr-manpages-v1";

const HEADER: &str = "BZR-MANPAGES 1";
const HASH_LEN: usize = 64;

/// Generated page basenames: `bzr.1` or `bzr-<seg>(-<seg>)*.1`, `seg` = `[a-z0-9]+`.
pub fn is_page_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".1") else {
        return false;
    };
    if stem == "bzr" {
        return true;
    }
    stem.strip_prefix("bzr-").is_some_and(|rest| {
        rest.split('-').all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
    })
}

/// Lowercase hexadecimal SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(HASH_LEN), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Recorded pages: basename to lowercase SHA-256 hex.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub entries: BTreeMap<String, String>,
}

impl Manifest {
    /// Parses a record, returning the first violation as the error reason.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|text| text.is_ascii())
            .ok_or("record is not ASCII text")?;
        let body = text
            .strip_suffix('\n')
            .ok_or("record does not end with a line feed")?;
        let mut lines = body.split('\n');
        if lines.next() != Some(HEADER) {
            return Err(format!("first line is not `{HEADER}`"));
        }
        let mut manifest = Self::default();
        for (index, line) in lines.enumerate() {
            let (hash, name) = parse_entry(line)
                .ok_or_else(|| format!("line {} is not `<sha256>\\t<page>`", index + 2))?;
            if manifest.entries.insert(name.into(), hash.into()).is_some() {
                return Err(format!("page {name} is recorded twice"));
            }
        }
        Ok(manifest)
    }

    /// Canonical text: header, then one entry per page in lexical order.
    pub fn render(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for (name, hash) in &self.entries {
            let _ = writeln!(text, "{hash}\t{name}");
        }
        text
    }
}

fn parse_entry(line: &str) -> Option<(&str, &str)> {
    let (hash, name) = line.split_once('\t')?;
    let hash_ok = hash.len() == HASH_LEN
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    (hash_ok && is_page_name(name)).then_some((hash, name))
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
