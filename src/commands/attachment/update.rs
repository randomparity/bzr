use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::escape_terminal_controls;
use crate::output::result_types::{write_result, ActionResult, DryRunResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::attachment::UpdateAttachmentParams;
use crate::types::output::OutputFormat;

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

fn build_update_params(
    args: &crate::cli::AttachmentUpdateArgs,
) -> Result<(u64, UpdateAttachmentParams)> {
    let crate::cli::AttachmentUpdateArgs {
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
    let flags = crate::commands::runtime::input::flags::parse_flags(flag)?;
    let params = UpdateAttachmentParams {
        summary: summary.clone(),
        file_name: file_name.clone(),
        content_type: content_type.clone(),
        // None = leave unchanged; Some(b) = set explicitly.
        is_obsolete: super::resolve_bool_flag(*obsolete, *no_obsolete),
        is_patch: super::resolve_bool_flag(*patch, *no_patch),
        is_private: super::resolve_bool_flag(*private, *no_private),
        flags,
    };
    Ok((*id, params))
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
