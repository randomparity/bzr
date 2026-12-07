use crate::client::UserDetailLevel;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::resources::user::write_users;
use crate::output::writers::Writers;

pub(super) async fn handle(
    query: &str,
    details: bool,
    projection_args: &crate::cli::ProjectionArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let projection = crate::commands::user::list_projection(projection_args, ctx, w)?;
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    let detail_level = UserDetailLevel::from_details(details);
    let users = client.search_users(query, detail_level).await?;
    write_users(&users, detail_level, ctx.format(), &projection, w);
    Ok(())
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
