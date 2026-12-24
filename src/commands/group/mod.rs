//! Group subcommand handlers, split per action.

use crate::cli::GroupAction;
use crate::commands::runtime::invocation::CommandCapabilities;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::escape_terminal_controls;
use crate::output::result_types::{write_result, DryRunResult, ResourceKind};
use crate::output::writers::Writers;
use serde::Serialize;

mod add_user;
mod create;
mod list_users;
mod remove_user;
mod update;
mod view;

pub(crate) async fn execute(
    action: &GroupAction,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    match action {
        GroupAction::AddUser { group, user } => add_user::handle(user, group, ctx, w).await,
        GroupAction::RemoveUser { group, user } => remove_user::handle(user, group, ctx, w).await,
        GroupAction::ListUsers {
            group,
            details,
            projection,
        } => list_users::handle(group, *details, projection, ctx, w).await,
        GroupAction::View { group, projection } => view::handle(group, projection, ctx, w).await,
        GroupAction::Create {
            from_json,
            name,
            description,
            is_active,
        } => {
            let args = create::CreateArgs {
                from_json: from_json.as_deref(),
                name: name.as_deref(),
                description: description.as_deref(),
                is_active: *is_active,
            };
            create::handle(&args, ctx, w).await
        }
        GroupAction::Update {
            from_json,
            group,
            description,
            is_active,
        } => {
            let args = update::UpdateArgs {
                from_json: from_json.as_deref(),
                group: group.as_deref(),
                description: description.as_deref(),
                is_active: *is_active,
            };
            update::handle(&args, ctx, w).await
        }
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum MembershipOperation {
    Add,
    Remove,
}

/// The `changes` object of a membership preview: the requested operation and the
/// values as typed, not the request body, which carries the user only in its URL.
#[derive(Serialize)]
struct MembershipChanges<'a> {
    operation: MembershipOperation,
    user: &'a str,
    group: &'a str,
}

fn write_membership_preview(
    operation: MembershipOperation,
    user: &str,
    group: &str,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) {
    let changes = MembershipChanges {
        operation,
        user,
        group,
    };
    let (verb, preposition) = match operation {
        MembershipOperation::Add => ("add", "to"),
        MembershipOperation::Remove => ("remove", "from"),
    };
    write_result(
        &DryRunResult::new(ResourceKind::Group, &[], &changes),
        &format!(
            "Would {verb} user '{}' {preposition} group '{}'",
            escape_terminal_controls(user),
            escape_terminal_controls(group)
        ),
        ctx.format(),
        w.out,
    );
}

#[must_use]
pub(crate) fn capabilities(action: &GroupAction) -> CommandCapabilities {
    match action {
        GroupAction::ListUsers { .. } | GroupAction::View { .. } => {
            CommandCapabilities::anonymous()
        }
        GroupAction::AddUser { .. } => CommandCapabilities::GROUP_ADD_USER,
        GroupAction::RemoveUser { .. } => CommandCapabilities::GROUP_REMOVE_USER,
        GroupAction::Create { .. } => CommandCapabilities::GROUP_CREATE,
        GroupAction::Update { .. } => CommandCapabilities::GROUP_UPDATE,
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
