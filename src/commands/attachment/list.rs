use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::shared::{list_per_bug, retain_bug_id, validate_permissive};
use crate::error::Result;
use crate::output::resources::attachment::write_attachments;
use crate::output::writers::Writers;

pub(super) async fn handle(
    (bug_ids, permissive): (&[u64], bool),
    projection_args: &crate::cli::ProjectionArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    validate_permissive(bug_ids, permissive)?;
    let format = ctx.format();
    let mut projection = crate::validation::fields::projection_for(
        format,
        projection_args.fields.as_deref(),
        projection_args.exclude_fields.as_deref(),
        crate::types::attachment::ATTACHMENT_FIELDS,
        w.err,
    )?;
    retain_bug_id(&mut projection, bug_ids, "attachment", w.err);
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;

    let multi = bug_ids.len() > 1;
    list_per_bug(
        (bug_ids, permissive),
        format,
        w,
        async |bug_id| {
            let mut attachments = client.list_attachments(bug_id).await?;
            // A server may omit the field. One bug's output keeps the `null`.
            if multi {
                for attachment in &mut attachments {
                    attachment.bug_id.get_or_insert(bug_id);
                }
            }
            Ok(attachments)
        },
        |attachments, out| write_attachments(attachments, format, &projection, out),
    )
    .await
}

#[cfg(test)]
#[path = "list_tests.rs"]
mod tests;
