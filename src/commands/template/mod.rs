//! Template management commands.
//!
//! Template operations are pure local file I/O — no network client needed.

use crate::cli::TemplateAction;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::saved;
use crate::error::{BzrError, Result};
use crate::output::resources::template::{
    write_template_detail, write_template_list, write_template_saved,
};
use crate::output::writers::Writers;
use crate::types::template::{BugTemplate, TEMPLATE_FIELDS};
use crate::validation::fields::projection_for;

mod save;
mod update;

#[expect(
    clippy::unused_async,
    reason = "async for signature consistency with sibling execute fns"
)]
pub(crate) async fn execute(
    action: &TemplateAction,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    match action {
        TemplateAction::Save { name, fields } => save::handle(name, fields, ctx, w),
        TemplateAction::List { projection } => {
            let projection = projection_for(
                ctx.format(),
                projection.fields.as_deref(),
                projection.exclude_fields.as_deref(),
                TEMPLATE_FIELDS,
                w.err,
            )?;
            saved::list(
                ctx,
                |config| &config.templates,
                |entries| write_template_list(entries, ctx.format(), &projection, w.out),
            )
        }
        TemplateAction::Show { name, projection } => {
            let projection = projection_for(
                ctx.format(),
                projection.fields.as_deref(),
                projection.exclude_fields.as_deref(),
                &[&["name"], TEMPLATE_FIELDS].concat(),
                w.err,
            )?;
            saved::show(
                ctx,
                "template",
                name,
                |config| &config.templates,
                |value| write_template_detail(name, value, ctx.format(), &projection, w.out),
            )
        }
        TemplateAction::Update(args) => update::handle(args, ctx, w),
        TemplateAction::Delete { name } => saved::delete(
            ctx,
            "template",
            name,
            |config| &mut config.templates,
            || write_template_saved(name, "Deleted", ctx.format(), w.out),
        ),
    }
}

/// Validate template defaults that share parsing rules with `bug create`.
fn validate_template(template: &mut BugTemplate) -> Result<()> {
    template.deadline =
        crate::validation::parse_optional_date_only(template.deadline.as_deref(), "--deadline")?;
    crate::commands::runtime::input::flags::parse_flags(&template.flags)?;
    Ok(())
}

/// Reset the named field to unset. Most names match the long flag (kebab-case).
fn clear_template_field(template: &mut BugTemplate, field: &str) -> Result<()> {
    if template.clear_field(field) {
        return Ok(());
    }
    Err(BzrError::input_field(
        format!(
            "unknown --clear field '{field}'; valid fields: {}",
            BugTemplate::clearable_fields().join(", ")
        ),
        "--clear",
        None,
    ))
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

#[cfg(test)]
mod delete_tests;

#[cfg(test)]
mod list_tests;

#[cfg(test)]
mod show_tests;
