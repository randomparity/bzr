//! Presentation for bundled skill inventory and installation results.

use std::io::Write;

use serde::Serialize;

use crate::cli::AgentTarget;
use crate::output::formatting::{escape_terminal_controls, write_formatted, write_table_records};
use crate::output::result_types::{ActionKind, ResourceKind};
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

/// What an installation would do with one destination or skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PreviewAction {
    Create,
    Use,
    Replace,
    Refuse,
}

impl PreviewAction {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Use => "use",
            Self::Replace => "replace",
            Self::Refuse => "refuse",
        }
    }
}

/// A check that an installation completes only with a write or a lock (ADR 0263).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum UnverifiedCheck {
    WriteAccess,
    Lock,
    StagingPermissions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct UnverifiedItem {
    pub check: UnverifiedCheck,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SkillPreview {
    pub name: String,
    pub action: PreviewAction,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct DestinationPreview {
    pub layout: String,
    pub path: String,
    pub action: PreviewAction,
    pub reason: Option<String>,
    pub skills: Vec<SkillPreview>,
    pub unverified: Vec<UnverifiedItem>,
}

/// The planned actions of a bundled skill installation that was not performed.
#[derive(Debug, Serialize)]
pub(crate) struct SkillsInstallPreview {
    pub resource: ResourceKind,
    pub action: ActionKind,
    pub agent: AgentTarget,
    pub scope: String,
    pub project: Option<String>,
    pub refused: bool,
    pub destinations: Vec<DestinationPreview>,
}

/// Write an installation preview in the selected output format.
pub(crate) fn write_skills_install_preview<W: Write + ?Sized>(
    preview: &SkillsInstallPreview,
    format: OutputFormat,
    table_width: Option<usize>,
    out: &mut W,
) {
    write_formatted(preview, format, out, |preview, out| {
        let rows = preview.destinations.iter().flat_map(|destination| {
            destination.skills.iter().map(|skill| {
                vec![
                    skill.name.clone(),
                    destination.path.clone(),
                    skill.action.as_str().into(),
                    skill.reason.clone().unwrap_or_default(),
                ]
            })
        });
        let headers = ["Skill", "Destination", "Action", "Reason"];
        write_table_records(&headers, rows, table_width, out);
        for destination in &preview.destinations {
            let path = escape_terminal_controls(&destination.path);
            if destination.action == PreviewAction::Create {
                let _ = writeln!(out, "Would create directory: {path}");
            }
            for item in &destination.unverified {
                let detail = escape_terminal_controls(&item.detail);
                let _ = writeln!(out, "Not verified for {path}: {detail}");
            }
        }
        if preview.refused {
            let _ = writeln!(out, "The install would stop without installing any skill.");
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum InstallationStatus {
    Installed,
    Outdated,
    Missing,
    Foreign,
}

impl InstallationStatus {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Outdated => "outdated",
            Self::Missing => "missing",
            Self::Foreign => "foreign",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct InstallationRecord {
    pub layout: String,
    pub path: String,
    pub status: InstallationStatus,
}

/// One skill compiled into the running binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SkillRecord {
    pub name: String,
    pub description: String,
    pub source_version: String,
    pub source_commit: String,
    pub sha256: String,
    pub installations: Vec<InstallationRecord>,
}

/// Write the bundled inventory using the shared JSON/NDJSON conventions.
pub(crate) fn write_skills_list<W: Write + ?Sized>(
    records: &[SkillRecord],
    format: OutputFormat,
    table_width: Option<usize>,
    out: &mut W,
) {
    write_formatted(records, format, out, |records, out| {
        let scoped = records
            .iter()
            .any(|record| !record.installations.is_empty());
        let mut rows = Vec::new();
        for record in records {
            let fields = vec![
                record.name.clone(),
                record.description.clone(),
                record.source_version.clone(),
                record.source_commit.clone(),
                record.sha256.clone(),
            ];
            if scoped {
                for installation in &record.installations {
                    let mut row = fields.clone();
                    row.extend([
                        installation.layout.clone(),
                        installation.path.clone(),
                        installation.status.as_str().into(),
                    ]);
                    rows.push(row);
                }
            } else {
                rows.push(fields);
            }
        }
        let headers = if scoped {
            vec![
                "Skill",
                "Description",
                "Version",
                "Commit",
                "SHA-256",
                "Layout",
                "Destination",
                "Status",
            ]
        } else {
            vec!["Skill", "Description", "Version", "Commit", "SHA-256"]
        };
        write_table_records(&headers, rows, table_width, out);
    });
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
