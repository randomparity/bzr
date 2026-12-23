use std::io::Write;

use colored::Colorize;
use serde::Serialize;

use crate::output::formatting::{
    escape_terminal_controls, opt_yes_no, truncate, write_field, write_formatted_projected,
    write_optional_field, write_records_or_empty, TableSpec, DESCRIPTION_TRUNCATE_WIDTH,
};
use crate::output::result_types::{ActionKind, ResourceKind};
use crate::types::component::{Component, UpdateComponentParams};
use crate::types::output::OutputFormat;
use crate::validation::fields::FieldProjection;

/// Component identity after a successful update.
#[derive(Debug, Serialize)]
pub(crate) struct ComponentUpdateResult<'a> {
    resource: ResourceKind,
    action: ActionKind,
    product: &'a str,
    component: &'a str,
}

impl<'a> ComponentUpdateResult<'a> {
    pub(crate) fn new(product: &'a str, component: &'a str) -> Self {
        Self {
            resource: ResourceKind::Component,
            action: ActionKind::Updated,
            product,
            component,
        }
    }
}

/// Nullable requested fields, retaining nulls for unspecified values.
#[derive(Debug, Serialize)]
struct ComponentUpdateChanges<'a> {
    description: Option<&'a str>,
    default_assignee: Option<&'a str>,
    is_active: Option<bool>,
}

/// Preview of a component update without a network mutation.
#[derive(Debug, Serialize)]
pub(crate) struct ComponentUpdateDryRunResult<'a> {
    resource: ResourceKind,
    action: ActionKind,
    product: &'a str,
    component: &'a str,
    changes: ComponentUpdateChanges<'a>,
}

impl<'a> ComponentUpdateDryRunResult<'a> {
    pub(crate) fn new(params: &UpdateComponentParams<'a>) -> Self {
        Self {
            resource: ResourceKind::Component,
            action: ActionKind::DryRun,
            product: params.product,
            component: params.component,
            changes: ComponentUpdateChanges {
                description: params.description,
                default_assignee: params.default_assignee,
                is_active: params.is_active,
            },
        }
    }
}

const COMPONENT_HEADERS: &[&str] = &["ID", "NAME", "DESCRIPTION", "ASSIGNEE", "ACTIVE"];

fn component_record(c: &Component) -> Vec<String> {
    vec![
        c.id.to_string(),
        c.name.clone().unwrap_or_default(),
        truncate(
            c.description.as_deref().unwrap_or(""),
            DESCRIPTION_TRUNCATE_WIDTH,
        ),
        c.default_assignee
            .clone()
            .unwrap_or_else(|| "-".to_string()),
        opt_yes_no(c.is_active).to_string(),
    ]
}

/// Render a flat list of components (id, name, description, assignee,
/// active). JSON output is the full `Component` array.
pub fn write_components<W: Write + ?Sized>(
    items: &[Component],
    format: OutputFormat,
    projection: &FieldProjection,
    table_width: Option<usize>,
    out: &mut W,
) {
    write_formatted_projected(items, format, projection, out, |items, out| {
        write_records_or_empty(
            items,
            TableSpec {
                empty_msg: "No components found.",
                headers: COMPONENT_HEADERS,
            },
            component_record,
            table_width,
            out,
        );
    });
}

/// Render one component's detail. JSON output is the `Component` object.
pub fn write_component<W: Write + ?Sized>(
    c: &Component,
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_formatted_projected(c, format, projection, out, |c, out| {
        let _ = writeln!(
            out,
            "{} {}",
            "Component".bold(),
            escape_terminal_controls(c.name.as_deref().unwrap_or("unknown")).bold()
        );
        write_field(out, "ID", &c.id.to_string());
        if let Some(description) = c.description.as_deref().filter(|value| !value.is_empty()) {
            write_field(out, "Description", description);
        }
        write_optional_field(out, "Default assignee", c.default_assignee.as_deref());
        write_field(out, "Active", opt_yes_no(c.is_active));
    });
}

#[cfg(test)]
#[path = "component_tests.rs"]
mod tests;
