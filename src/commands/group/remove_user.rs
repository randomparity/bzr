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
        write_membership_preview(MembershipOperation::Remove, user, group, ctx, w);
        return Ok(());
    }
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    client.remove_user_from_group(user, group).await?;
    write_result(
        &MembershipResult::removed(user, group),
        &format!("Removed {user} from group '{group}'"),
        ctx.format(),
        w.out,
    );
    Ok(())
}

#[cfg(test)]
#[path = "remove_user_tests.rs"]
mod tests;
