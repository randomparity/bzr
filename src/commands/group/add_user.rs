use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::resources::group::MembershipResult;
use crate::output::result_types::write_result;
use crate::output::writers::Writers;
use crate::server_url::encode_rest_identifier;

use super::{write_membership_preview, MembershipOperation};

pub(super) async fn handle(
    user: &str,
    group: &str,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    encode_rest_identifier(user, "user")?;
    if ctx.dry_run() {
        write_membership_preview(MembershipOperation::Add, user, group, ctx, w);
        return Ok(());
    }
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    client.add_user_to_group(user, group).await?;
    write_result(
        &MembershipResult::added(user, group),
        &format!("Added {user} to group '{group}'"),
        ctx.format(),
        w.out,
    );
    Ok(())
}

#[cfg(test)]
#[path = "add_user_tests.rs"]
mod tests;
