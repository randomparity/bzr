use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::resources::attachment::write_attachment;
use crate::output::writers::Writers;

pub(super) async fn handle(
    ctx: &CommandContext,
    attachment_id: u64,
    projection_args: &crate::cli::ProjectionArgs,
    w: &mut Writers<'_>,
) -> Result<()> {
    let format = ctx.format();
    let projection = crate::validation::fields::projection_for(
        format,
        projection_args.fields.as_deref(),
        projection_args.exclude_fields.as_deref(),
        crate::types::attachment::ATTACHMENT_FIELDS,
        w.err,
    )?;
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    let attachment = client.get_attachment_metadata(attachment_id).await?;
    write_attachment(&attachment, format, &projection, w.out);
    Ok(())
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
