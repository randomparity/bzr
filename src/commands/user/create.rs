use serde::Deserialize;

use crate::commands::runtime::input::from_json;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::mutation::{self, Committed, DryRunPreview};
use crate::error::Result;
use crate::output::result_types::{ActionResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::user::CreateUserParams;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonCreateUser {
    email: Option<String>,
    login: Option<String>,
    full_name: Option<String>,
    password: Option<String>,
}

pub(super) struct CreateArgs<'a> {
    pub(super) from_json: Option<&'a str>,
    pub(super) email: Option<&'a str>,
    pub(super) login: Option<&'a str>,
    pub(super) full_name: Option<&'a str>,
    pub(super) password: Option<&'a str>,
}

pub(super) async fn handle(
    args: &CreateArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let params = build_params(args)?;
    let message = format!("Would create user '{}'", params.email);
    mutation::run(
        ctx,
        w,
        DryRunPreview {
            resource: ResourceKind::User,
            params,
            message,
        },
        |client, params| async move {
            let id = client.create_user(&params).await?;
            Ok(Committed {
                result: ActionResult::created_named(id, params.email.as_str(), ResourceKind::User),
                message: format!("Created user #{id} ({})", params.email),
            })
        },
    )
    .await
}

fn build_params(args: &CreateArgs<'_>) -> Result<CreateUserParams> {
    let input: JsonCreateUser = from_json::read_object_or_default(args.from_json)?;
    Ok(CreateUserParams {
        email: from_json::required_string(from_json::overlay(args.email, input.email), "email")?,
        login: from_json::overlay(args.login, input.login),
        full_name: from_json::overlay(args.full_name, input.full_name),
        password: from_json::overlay(args.password, input.password),
    })
}

#[cfg(test)]
#[path = "create_tests.rs"]
mod tests;
