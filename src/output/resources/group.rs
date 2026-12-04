use std::io::Write;

use colored::Colorize;
use serde::Serialize;

use crate::output::formatting::{
    escape_terminal_controls, opt_yes_no, write_field, write_formatted_projected,
    write_optional_field,
};
use crate::output::result_types::{ActionKind, ResourceKind};
use crate::types::group::GroupInfo;
use crate::types::output::OutputFormat;
use crate::validation::fields::FieldProjection;

pub fn write_group_info<W: Write + ?Sized>(
    group: &GroupInfo,
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_formatted_projected(group, format, projection, out, |group, out| {
        let _ = writeln!(
            out,
            "{} {}",
            "Group".bold(),
            escape_terminal_controls(group.name.as_deref().unwrap_or("unknown")).bold()
        );
        write_optional_field(out, "Description", group.description.as_deref());
        write_field(out, "Active", opt_yes_no(group.is_active));
        write_field(out, "ID", &group.id.to_string());
        if !group.membership.is_empty() {
            let _ = writeln!(out, "\n{}:", "Members".bold());
            for m in &group.membership {
                let real = escape_terminal_controls(m.real_name.as_deref().unwrap_or(""));
                let _ = writeln!(
                    out,
                    "  {} ({real})",
                    escape_terminal_controls(m.name.as_deref().unwrap_or("unknown"))
                );
            }
        }
    });
}

/// Typed result payload for relationship mutations (e.g. group membership).
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub(crate) struct MembershipResult {
    pub user: String,
    pub group: String,
    pub resource: ResourceKind,
    pub action: ActionKind,
}

impl MembershipResult {
    pub fn added(user: impl Into<String>, group: impl Into<String>) -> Self {
        Self {
            user: user.into(),
            group: group.into(),
            resource: ResourceKind::Group,
            action: ActionKind::Added,
        }
    }

    pub fn removed(user: impl Into<String>, group: impl Into<String>) -> Self {
        Self {
            user: user.into(),
            group: group.into(),
            resource: ResourceKind::Group,
            action: ActionKind::Removed,
        }
    }
}

#[cfg(test)]
#[path = "group_tests.rs"]
mod tests;
