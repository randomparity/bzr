//! Inventory from the canonical payload compiled into this binary.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::embedded::{self, EmbeddedFile};
use super::reader::Reader;
use super::{installer, reader};
use crate::cli::AgentTarget;
use crate::commands::skills::InstallScope;
use crate::error::{BzrError, Result};
use crate::output::resources::skills::{InstallationRecord, InstallationStatus, SkillRecord};
use InstallationStatus::{Foreign, Installed, Missing, Outdated};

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
            installations: Vec::new(),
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

pub(crate) fn inventory_for(
    agent: AgentTarget,
    scope: &InstallScope,
    home: Option<&Path>,
) -> Result<Vec<SkillRecord>> {
    let root = installer::selected_root(scope, home)?;
    if root.to_str().is_none() {
        #[expect(
            clippy::unnecessary_debug_formatting,
            reason = "escape non-Unicode input without displaying a different path"
        )]
        let message = format!(
            "resolve skill-list inspection root {root:?}: path is not Unicode; \
             use a Unicode home or project path"
        );
        return Err(BzrError::input(message));
    }
    if !root.is_absolute() {
        return Err(BzrError::input(
            "skill-list inspection requires an absolute root; use an absolute home or project path"
                .into(),
        ));
    }
    // The root is the user's choice, so links in it are resolved, as install does. Any other
    // root keeps its path, so resolving cannot turn a mapped Windows drive into a share path. A
    // link that cannot be resolved is inspected as given.
    let resolved = match Reader::open(root) {
        Err(error) if reader::is_unsafe(&error) => root.canonicalize().ok(),
        _ => None,
    };
    let resolved = resolved.unwrap_or_else(|| root.to_path_buf());
    let destinations = installer::destinations_for(agent, scope, home)?;
    let inspected = installer::destinations_for(agent, &InstallScope::Project(resolved), None)?;
    let mut records = inventory()?;
    for record in &mut records {
        let prefix = format!("{}/", record.name);
        let files: Vec<_> = embedded::files()
            .iter()
            .filter_map(|file| {
                file.relative_path
                    .strip_prefix(&prefix)
                    .map(|path| (path, file.bytes))
            })
            .collect();
        for (destination, inspected) in destinations.iter().zip(&inspected) {
            let path = destination.path.join(&record.name);
            record.installations.push(InstallationRecord {
                layout: destination.layout.into(),
                path: path.display().to_string(),
                status: inspect(&inspected.path.join(&record.name), &record.name, &files)?,
            });
        }
    }
    Ok(records)
}

fn inspect(path: &Path, name: &str, files: &[(&str, &[u8])]) -> Result<InstallationStatus> {
    let directory = match Reader::open(path) {
        Ok(reader) => reader,
        Err(error) if reader::is_unsafe(&error) => return Ok(Foreign),
        Err(error) if reader::is_missing(&error) => return Ok(Missing),
        Err(error) => return Err(inspection_error("open installed skill", path, &error)),
    };
    if !directory
        .metadata()
        .map_err(|error| inspection_error("read skill metadata", path, &error))?
        .is_dir()
    {
        return Ok(Foreign);
    }
    if !has_managed_sentinel(&directory, path, name)? {
        return Ok(Foreign);
    }
    compare(directory, path, files)
}

fn has_managed_sentinel(directory: &Reader, path: &Path, name: &str) -> Result<bool> {
    let sentinel_path = path.join(installer::SENTINEL);
    let sentinel = match directory
        .child(OsStr::new(installer::SENTINEL))
        .and_then(|file| file.read_limited(installer::SENTINEL_MAX_BYTES as u64 + 1))
    {
        Ok(bytes) => bytes,
        Err(error) if reader::is_unsafe(&error) || reader::is_missing(&error) => return Ok(false),
        Err(error) => {
            return Err(inspection_error(
                "read ownership sentinel",
                &sentinel_path,
                &error,
            ))
        }
    };
    Ok(sentinel.len() <= installer::SENTINEL_MAX_BYTES
        && installer::parse_sentinel(&sentinel, name))
}

struct Comparison<'a> {
    root: &'a Path,
    expected: BTreeMap<PathBuf, &'a [u8]>,
    found: BTreeSet<PathBuf>,
    different: bool,
    foreign: bool,
}

fn compare(directory: Reader, path: &Path, files: &[(&str, &[u8])]) -> Result<InstallationStatus> {
    let mut comparison = Comparison {
        root: path,
        expected: files
            .iter()
            .map(|(name, bytes)| (PathBuf::from(*name), *bytes))
            .collect(),
        found: BTreeSet::new(),
        different: false,
        foreign: false,
    };
    let mut pending = vec![(directory, PathBuf::new())];
    while let Some((directory, relative)) = pending.pop() {
        let parent_path = path.join(&relative);
        let names = directory
            .names()
            .map_err(|error| inspection_error("enumerate installed skill", &parent_path, &error))?;
        for name in names {
            if relative.as_os_str().is_empty() && name == installer::SENTINEL {
                continue;
            }
            comparison.child(&directory, relative.join(&name), &mut pending)?;
        }
    }
    Ok(if comparison.foreign {
        Foreign
    } else if comparison.different || comparison.found.len() != comparison.expected.len() {
        Outdated
    } else {
        Installed
    })
}

impl Comparison<'_> {
    fn child(
        &mut self,
        directory: &Reader,
        relative: PathBuf,
        pending: &mut Vec<(Reader, PathBuf)>,
    ) -> Result<()> {
        let path = self.root.join(&relative);
        let name = relative.file_name().ok_or_else(|| {
            BzrError::DataIntegrity(
                "inspect installed skill: directory enumeration returned an invalid child name"
                    .into(),
            )
        })?;
        let child = match directory.child(name) {
            Ok(child) => child,
            Err(error) if reader::is_unsafe(&error) => {
                self.foreign = true;
                return Ok(());
            }
            Err(error) if reader::is_missing(&error) => {
                self.different = true;
                return Ok(());
            }
            Err(error) => return Err(inspection_error("open installed payload", &path, &error)),
        };
        let metadata = child
            .metadata()
            .map_err(|error| inspection_error("read payload metadata", &path, &error))?;
        if metadata.is_dir() {
            self.different |= !self
                .expected
                .keys()
                .any(|file| file != &relative && file.starts_with(&relative));
            pending.push((child, relative));
        } else if let Some(bytes) = self.expected.get(&relative) {
            self.found.insert(relative);
            self.different |= !compare_file(&child, &path, bytes)?;
        } else {
            self.different = true;
        }
        Ok(())
    }
}

fn compare_file(file: &Reader, path: &Path, expected: &[u8]) -> Result<bool> {
    let actual = file
        .read_limited(expected.len() as u64 + 1)
        .map_err(|error| inspection_error("read installed payload", path, &error))?;
    Ok(actual == expected)
}

fn inspection_error(operation: &str, path: &Path, error: &io::Error) -> BzrError {
    BzrError::Io(io::Error::new(
        error.kind(),
        format!(
            "{operation} '{}': {error}; check filesystem access and retry inspection",
            path.display()
        ),
    ))
}

#[cfg(test)]
#[path = "inventory_tests.rs"]
mod tests;
