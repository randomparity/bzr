use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::shared::{list_per_bug, retain_bug_id, validate_permissive};
use crate::error::Result;
use crate::output::resources::comment::write_comments;
use crate::output::writers::Writers;

/// Arguments for `comment list`, bundled so the handler keeps one parameter per
/// concern -- mirrors `add::AddArgs`.
pub(super) struct ListArgs<'a> {
    pub bug_ids: &'a [u64],
    pub permissive: bool,
    pub since: Option<&'a str>,
    pub projection: &'a crate::cli::ProjectionArgs,
}

pub(super) async fn handle(
    args: &ListArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let ListArgs {
        bug_ids,
        permissive,
        since,
        projection: projection_args,
    } = *args;
    validate_permissive(bug_ids, permissive)?;
    let mut projection = crate::validation::fields::projection_for(
        ctx.format(),
        projection_args.fields.as_deref(),
        projection_args.exclude_fields.as_deref(),
        crate::types::comment::COMMENT_FIELDS,
        w.err,
    )?;
    retain_bug_id(&mut projection, bug_ids, "comment", w.err);
    let canonical_since = crate::validation::parse_optional_date(since, "--since")?;
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    list_per_bug(
        (bug_ids, permissive),
        ctx.format(),
        w,
        async |bug_id| {
            client
                .get_comments_since(bug_id, canonical_since.as_deref())
                .await
        },
        |comments, out| write_comments(comments, ctx.format(), &projection, out),
    )
    .await
}

#[cfg(test)]
#[path = "list_tests.rs"]
mod tests;
