//! Inventory from the canonical payload compiled into this binary.

use std::collections::BTreeSet;

use sha2::{Digest as _, Sha256};

use super::embedded::{self, EmbeddedFile};
use crate::error::{BzrError, Result};
use crate::output::resources::skills::SkillRecord;

pub(crate) fn inventory() -> Result<Vec<SkillRecord>> {
    records_from_payload(embedded::files())
}

fn records_from_payload(files: &[EmbeddedFile]) -> Result<Vec<SkillRecord>> {
    let mut names = BTreeSet::new();
    for file in files {
        if let Some((name, _)) = file.relative_path.split_once('/') {
            names.insert(name);
        }
    }
    let mut records = Vec::new();
    for name in names {
        let prefix = format!("{name}/");
        let mut payload: Vec<_> = files
            .iter()
            .filter(|file| file.relative_path.starts_with(&prefix))
            .collect();
        payload.sort_by_key(|file| file.relative_path);
        let entrypoint = format!("{name}/SKILL.md");
        let entry = payload
            .iter()
            .find(|file| file.relative_path == entrypoint)
            .ok_or_else(|| metadata_error(name, "missing SKILL.md"))?;
        records.push(SkillRecord {
            name: name.into(),
            description: description(name, entry.bytes)?,
            source_version: env!("CARGO_PKG_VERSION").into(),
            source_commit: env!("BZR_GIT_SHA").into(),
            sha256: digest(&payload),
        });
    }
    Ok(records)
}

fn description(name: &str, bytes: &[u8]) -> Result<String> {
    let invalid = || metadata_error(name, "malformed SKILL.md description frontmatter");
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    let mut lines = text.lines();
    if lines.next() != Some("---") {
        return Err(invalid());
    }
    let mut description = None;
    for line in lines {
        if line == "---" {
            return description.ok_or_else(invalid);
        }
        if let Some(value) = line.strip_prefix("description:") {
            let value = value.strip_prefix(' ').ok_or_else(invalid)?;
            if value.trim().is_empty() || description.is_some() {
                return Err(invalid());
            }
            description = Some(value.to_owned());
        }
    }
    Err(invalid())
}

fn metadata_error(name: &str, reason: &str) -> BzrError {
    BzrError::DataIntegrity(format!(
        "read metadata for bundled skill '{name}': {reason}; rebuild from canonical skills"
    ))
}

fn digest(files: &[&EmbeddedFile]) -> String {
    let mut digest = Sha256::new();
    for file in files {
        for bytes in [file.relative_path.as_bytes(), file.bytes] {
            digest.update((bytes.len() as u64).to_be_bytes());
            digest.update(bytes);
        }
    }
    format!("{:x}", digest.finalize())
}

#[cfg(test)]
#[path = "inventory_tests.rs"]
mod tests;
