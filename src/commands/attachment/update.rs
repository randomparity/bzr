use serde::Deserialize;

use crate::commands::runtime::input::from_json;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::{BzrError, Result};
use crate::output::escape_terminal_controls;
use crate::output::result_types::{write_result, ActionResult, DryRunResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::attachment::UpdateAttachmentParams;
use crate::types::output::OutputFormat;

#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(serde::Serialize))]
#[serde(deny_unknown_fields)]
struct JsonUpdateAttachment {
    id: Option<u64>,
    summary: Option<String>,
    file_name: Option<String>,
    content_type: Option<String>,
    is_obsolete: Option<bool>,
    is_patch: Option<bool>,
    is_private: Option<bool>,
    #[serde(default)]
    flags: Vec<String>,
}

pub(super) async fn handle(
    args: &crate::cli::AttachmentUpdateArgs,
    ctx: &CommandContext,
    format: OutputFormat,
    w: &mut Writers<'_>,
) -> Result<()> {
    let (id, params) = build_update_params(args)?;
    if ctx.dry_run() {
        preview_update(id, &params, format, w);
        return Ok(());
    }
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    client.update_attachment(id, &params).await?;
    write_result(
        &ActionResult::updated(id, ResourceKind::Attachment),
        &format!("Updated attachment #{id}"),
        format,
        w.out,
    );
    Ok(())
}

/// Report the request body that would be sent for attachment `id`.
#[expect(
    clippy::expect_used,
    reason = "the request body is made of strings, booleans and flags"
)]
fn preview_update(
    id: u64,
    params: &UpdateAttachmentParams,
    format: OutputFormat,
    w: &mut Writers<'_>,
) {
    let body = serde_json::to_value(params).expect("serializable to JSON");
    let fields: Vec<_> = body
        .as_object()
        .into_iter()
        .flatten()
        .map(|(field, value)| format!("{field}={value}"))
        .collect();
    write_result(
        &DryRunResult::new(ResourceKind::Attachment, &[id], params),
        &format!(
            "Would update attachment #{id}: {}",
            escape_terminal_controls(&fields.join(", "))
        ),
        format,
        w.out,
    );
}

/// Merge the command-line options over the `--from-json` object.
fn build_update_params(
    args: &crate::cli::AttachmentUpdateArgs,
) -> Result<(u64, UpdateAttachmentParams)> {
    let crate::cli::AttachmentUpdateArgs {
        from_json: source,
        id,
        summary,
        file_name,
        content_type,
        obsolete,
        no_obsolete,
        patch,
        no_patch,
        private,
        no_private,
        flag,
    } = args;
    let input: JsonUpdateAttachment = from_json::read_object_or_default(source.as_deref())?;
    let id = from_json::resolve_target(
        *id,
        input.id,
        "--from-json object cannot combine a positional attachment ID with JSON id",
        "--from-json object requires a positional attachment ID or an id field",
    )?;
    let flags = if flag.is_empty() { &input.flags } else { flag };
    let obsolete = super::resolve_bool_flag(*obsolete, *no_obsolete);
    let patch = super::resolve_bool_flag(*patch, *no_patch);
    let private = super::resolve_bool_flag(*private, *no_private);
    let params = UpdateAttachmentParams {
        summary: from_json::overlay(summary.as_deref(), input.summary),
        file_name: from_json::overlay(file_name.as_deref(), input.file_name),
        content_type: from_json::overlay(content_type.as_deref(), input.content_type),
        // None = leave unchanged; Some(b) = set explicitly.
        is_obsolete: from_json::overlay(obsolete, input.is_obsolete),
        is_patch: from_json::overlay(patch, input.is_patch),
        is_private: from_json::overlay(private, input.is_private),
        flags: crate::commands::runtime::input::flags::parse_flags(flags)?,
    };
    if !has_changes(&params) {
        return Err(BzrError::input(
            "no attachment fields to update; specify at least one of --summary, --file-name, \
             --content-type, --obsolete/--no-obsolete, --patch/--no-patch, \
             --private/--no-private, or --flag (or set them in --from-json)"
                .into(),
        ));
    }
    Ok((id, params))
}

fn has_changes(params: &UpdateAttachmentParams) -> bool {
    params.summary.is_some()
        || params.file_name.is_some()
        || params.content_type.is_some()
        || params.is_obsolete.is_some()
        || params.is_patch.is_some()
        || params.is_private.is_some()
        || !params.flags.is_empty()
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
