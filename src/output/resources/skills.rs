//! Presentation for bundled skill inventory and installation results.

use std::io::Write;

use serde::Serialize;

use crate::cli::AgentTarget;
use crate::output::formatting::{write_formatted, write_table_records};
use crate::output::result_types::ResourceKind;
use crate::types::output::OutputFormat;

/// One agent-layout destination populated by an installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SkillsDestinationResult {
    pub layout: String,
    pub path: String,
    pub installed: Vec<String>,
}

/// The complete successful result of a bundled skill installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SkillsInstallResult {
    pub resource: ResourceKind,
    pub action: String,
    pub agent: AgentTarget,
    pub scope: String,
    pub project: Option<String>,
    pub destinations: Vec<SkillsDestinationResult>,
}

/// Write a successful skill-install result in the selected output format.
pub(crate) fn write_skills_install<W: Write + ?Sized>(
    result: &SkillsInstallResult,
    format: OutputFormat,
    table_width: Option<usize>,
    out: &mut W,
) {
    write_formatted(result, format, out, |result, out| {
        let mut rows = Vec::new();
        for destination in &result.destinations {
            for skill in &destination.installed {
                rows.push(vec![skill.clone(), destination.path.clone()]);
            }
        }
        write_table_records(&["Skill", "Destination"], rows, table_width, out);
    });
}

/// One skill compiled into the running binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SkillRecord {
    pub name: String,
    pub description: String,
    pub source_version: String,
    pub source_commit: String,
    pub sha256: String,
}

/// Write the bundled inventory using the shared JSON/NDJSON conventions.
pub(crate) fn write_skills_list<W: Write + ?Sized>(
    records: &[SkillRecord],
    format: OutputFormat,
    table_width: Option<usize>,
    out: &mut W,
) {
    write_formatted(records, format, out, |records, out| {
        let rows = records.iter().map(|record| {
            vec![
                record.name.clone(),
                record.description.clone(),
                record.source_version.clone(),
                record.source_commit.clone(),
                record.sha256.clone(),
            ]
        });
        write_table_records(
            &["Skill", "Description", "Version", "Commit", "SHA-256"],
            rows,
            table_width,
            out,
        );
    });
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
