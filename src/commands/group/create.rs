use serde::Deserialize;

use crate::commands::runtime::input::from_json;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::mutation::{self, Committed, DryRunPreview};
use crate::error::Result;
use crate::output::result_types::{ActionResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::group::CreateGroupParams;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonCreateGroup {
    name: Option<String>,
    description: Option<String>,
    is_active: Option<bool>,
}

pub(super) struct CreateArgs<'a> {
    pub(super) from_json: Option<&'a str>,
    pub(super) name: Option<&'a str>,
    pub(super) description: Option<&'a str>,
    pub(super) is_active: Option<bool>,
}

pub(super) async fn handle(
    args: &CreateArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let params = build_params(args)?;
    let message = format!("Would create group '{}'", params.name);
    mutation::run(
        ctx,
        w,
        DryRunPreview {
            resource: ResourceKind::Group,
            params,
            message,
        },
        |client, params| async move {
            let id = client.create_group(&params).await?;
            Ok(Committed {
                result: ActionResult::created_named(id, params.name.as_str(), ResourceKind::Group),
                message: format!("Created group #{id} '{}'", params.name),
            })
        },
    )
    .await
}

fn build_params(args: &CreateArgs<'_>) -> Result<CreateGroupParams> {
    let input: JsonCreateGroup = from_json::read_object_or_default(args.from_json)?;
    Ok(CreateGroupParams {
        name: from_json::required_string(from_json::overlay(args.name, input.name), "name")?,
        description: from_json::required_string(
            from_json::overlay(args.description, input.description),
            "description",
        )?,
        is_active: from_json::overlay(args.is_active, input.is_active).unwrap_or(true),
    })
}

#[cfg(test)]
#[path = "create_tests.rs"]
mod tests;
