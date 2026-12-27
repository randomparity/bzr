use crate::cli::TagArgs;
use crate::client::BugzillaClient;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::shared::describe_tag_changes;
use crate::error::{BzrError, Result};
use crate::output::resources::bug::BugTagResult;
use crate::output::result_types::{write_result, DryRunResult, ResourceKind};
use crate::output::writers::Writers;
use serde::Serialize;

/// The `changes` object of a preview, in the shape `comment tag` previews use.
#[derive(Serialize)]
struct BugTagChanges<'a> {
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    add: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    remove: &'a [String],
}

pub(super) async fn handle(
    args: &TagArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    if args.add.is_empty() && args.remove.is_empty() {
        return Err(BzrError::input(
            "no bug tag changes; specify --add or --remove".into(),
        ));
    }
    BugzillaClient::validate_xmlrpc_bug_id(args.id)?;
    if ctx.dry_run() {
        let changes = BugTagChanges {
            add: &args.add,
            remove: &args.remove,
        };
        write_result(
            &DryRunResult::new(ResourceKind::Bug, &[args.id], &changes),
            &format!(
                "Would update tags on bug #{}: {}",
                args.id,
                describe_tag_changes(&args.add, &args.remove)
            ),
            ctx.format(),
            w.out,
        );
        return Ok(());
    }
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    if client.auth_mode() == crate::types::AuthMode::Token {
        return Err(BzrError::Auth(
            "bug tag uses XML-RPC and requires an API key; login tokens support REST only".into(),
        ));
    }
    client
        .update_bug_tags(args.id, &args.add, &args.remove)
        .await?;
    write_result(
        &BugTagResult::new(args.id, &args.add, &args.remove),
        &format!("Updated tags on bug #{}", args.id),
        ctx.format(),
        w.out,
    );
    Ok(())
}

#[cfg(test)]
#[path = "tag_tests.rs"]
mod tests;
