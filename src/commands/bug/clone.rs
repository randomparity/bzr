use crate::cli::CloneArgs;
use crate::client::BugzillaClient;
use crate::commands::runtime::input::flags::parse_flags;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::escape_terminal_controls;
use crate::output::resources::bug::{CompoundCreateResult, SubStepFailure};
use crate::output::result_types::{write_result, ActionResult, DryRunResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::bug::CreateBugParams;
use crate::types::comment::AddCommentParams;
use crate::types::output::OutputFormat;
use crate::validation::parse_optional_date_only;

pub(super) async fn handle(
    args: &CloneArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let format = ctx.format();
    let CloneArgs {
        id,
        summary,
        product,
        component,
        version,
        description,
        description_file,
        priority,
        severity,
        assignee,
        op_sys,
        platform,
        create_fields,
        no_comment,
        add_depends_on,
        add_blocks,
        no_cc,
        no_keywords,
    } = args;

    let description =
        resolve_description_override(description.as_deref(), description_file.as_deref())?;
    let flags = parse_flags(&create_fields.flag)?;
    let deadline = parse_optional_date_only(create_fields.deadline.as_deref(), "--deadline")?;
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;

    // Fetch source bug with all fields needed for cloning
    let source = client.get_bug(id, None, None).await?;

    let clone_description =
        resolve_source_description(&client, source.id, description.as_deref()).await?;
    let source_product = required_source_field(source.product, "product")?;
    let clone_component =
        resolve_required_clone_field(component.as_ref(), source.component, "component")?;
    let source_summary = required_source_field(source.summary, "summary")?;

    let mut blocks = Vec::new();
    if *add_blocks {
        blocks.push(source.id);
    }
    let mut depends_on = Vec::new();
    if *add_depends_on {
        depends_on.push(source.id);
    }

    let params = CreateBugParams {
        product: product.clone().unwrap_or(source_product),
        component: clone_component,
        summary: summary.clone().unwrap_or(source_summary),
        version: resolve_optional_clone_field(version.as_ref(), source.version, "version")?
            .unwrap_or_else(|| "unspecified".to_string()),
        description: clone_description,
        priority: priority.clone().or(source.priority),
        severity: severity.clone().or(source.severity),
        assigned_to: assignee.clone().or(source.assigned_to),
        op_sys: op_sys.clone().or(source.op_sys),
        platform: platform.clone().or(source.platform),
        url: create_fields.url.clone().or(source.url),
        whiteboard: create_fields.whiteboard.clone().or(source.whiteboard),
        target_milestone: create_fields
            .target_milestone
            .clone()
            .or(source.target_milestone),
        deadline: deadline.or(source.deadline),
        blocks,
        depends_on,
        cc: clone_list(source.cc, &create_fields.cc, *no_cc),
        keywords: clone_list(source.keywords, &create_fields.keywords, *no_keywords),
        groups: create_fields.groups.clone(),
        flags,
        ..Default::default()
    };

    if ctx.dry_run() {
        write_clone_dry_run(source.id, &params, format, w);
        return Ok(());
    }

    let new_id = client.create_bug(&params).await?;

    // Preserve the recovery ID if the supplementary comment fails, so a caller
    // can finish that step without cloning again and creating a duplicate.
    let mut failures = Vec::new();
    if !*no_comment {
        let params = AddCommentParams {
            text: format!("Cloned from bug #{}", source.id),
            is_private: false,
        };
        if let Err(e) = client.add_comment(new_id, &params).await {
            let _ = writeln!(
                w.err,
                "warning: created bug #{new_id} but failed to add the \
                 \"Cloned from bug #{}\" comment: {}",
                source.id,
                escape_terminal_controls(&e.to_string())
            );
            failures.push(SubStepFailure::comment(e.to_string()));
        }
    }

    write_clone_result(source.id, new_id, failures, format, w)
}

fn write_clone_result(
    source_id: u64,
    new_id: u64,
    failures: Vec<SubStepFailure>,
    format: OutputFormat,
    w: &mut Writers<'_>,
) -> Result<()> {
    let message = format!("Cloned bug #{source_id} → #{new_id}");
    if !failures.is_empty() {
        let failed_count = failures.len();
        write_result(
            &CompoundCreateResult::new(new_id, failures),
            &message,
            format,
            w.out,
        );
        return crate::commands::runtime::mutation::ensure_batch_complete(1, failed_count);
    }
    write_result(
        &ActionResult::created(new_id, ResourceKind::Bug),
        &message,
        format,
        w.out,
    );
    Ok(())
}

fn resolve_description_override(
    description: Option<&str>,
    file: Option<&std::path::Path>,
) -> Result<Option<String>> {
    use crate::commands::runtime::shared::{
        classify_body_source, materialize_body_source, BodySource,
    };
    let source = match (description, file) {
        (Some(text), None) => BodySource::Literal(text.to_string()),
        (inline, file) => {
            classify_body_source(inline, file, "--description", "--description-file")?
        }
    };
    materialize_body_source(source, "--description-file")
}

async fn resolve_source_description(
    client: &BugzillaClient,
    source_id: u64,
    explicit: Option<&str>,
) -> Result<Option<String>> {
    if let Some(description) = explicit {
        return Ok(Some(description.to_string()));
    }
    let comments = client.get_comments_since(source_id, None).await?;
    Ok(comments
        .into_iter()
        .find(|comment| comment.count == Some(0))
        .and_then(|comment| comment.text))
}

fn required_source_field(value: Option<String>, field: &str) -> Result<String> {
    value.ok_or_else(|| {
        crate::error::BzrError::DataIntegrity(format!("source bug missing {field} field"))
    })
}

fn optional_single_source_field(value: Option<Vec<String>>, field: &str) -> Result<Option<String>> {
    let Some(values) = value else {
        return Ok(None);
    };
    match values.as_slice() {
        [] => Ok(None),
        [value] => Ok(Some(value.clone())),
        _ => Err(crate::error::BzrError::DataIntegrity(format!(
            "source bug has multiple {field} values; supply --{field} explicitly"
        ))),
    }
}

fn required_single_source_field(value: Option<Vec<String>>, field: &str) -> Result<String> {
    optional_single_source_field(value, field)?.ok_or_else(|| {
        crate::error::BzrError::DataIntegrity(format!("source bug missing {field} field"))
    })
}

fn resolve_required_clone_field(
    explicit: Option<&String>,
    source: Option<Vec<String>>,
    field: &str,
) -> Result<String> {
    match explicit {
        Some(value) => Ok(value.clone()),
        None => required_single_source_field(source, field),
    }
}

fn resolve_optional_clone_field(
    explicit: Option<&String>,
    source: Option<Vec<String>>,
    field: &str,
) -> Result<Option<String>> {
    match explicit {
        Some(value) => Ok(Some(value.clone())),
        None => optional_single_source_field(source, field),
    }
}

fn clone_list(
    source_values: Vec<String>,
    override_values: &[String],
    omit_source: bool,
) -> Vec<String> {
    if omit_source {
        Vec::new()
    } else if override_values.is_empty() {
        source_values
    } else {
        override_values.to_vec()
    }
}

/// Emit the would-be clone payload without writing, marked `"action":"dry-run"`.
/// The clone creates a new bug, so `ids` is empty; `changes` carries the
/// resolved `CreateBugParams` (built from the fetched source bug).
fn write_clone_dry_run(
    source_id: u64,
    params: &CreateBugParams,
    format: OutputFormat,
    w: &mut Writers<'_>,
) {
    write_result(
        &DryRunResult::new(ResourceKind::Bug, &[], params),
        &format!("Dry run: would clone bug #{source_id} (no bug created)"),
        format,
        w.out,
    );
}

#[cfg(test)]
#[path = "clone_tests.rs"]
mod tests;
