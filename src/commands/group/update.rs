use serde::Deserialize;

use crate::commands::runtime::input::from_json;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::mutation::{self, Committed, DryRunPreview};
use crate::error::{BzrError, Result};
use crate::output::result_types::{ActionResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::group::UpdateGroupParams;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonUpdateGroup {
    group: Option<String>,
    description: Option<String>,
    is_active: Option<bool>,
}

pub(super) struct UpdateArgs<'a> {
    pub(super) from_json: Option<&'a str>,
    pub(super) group: Option<&'a str>,
    pub(super) description: Option<&'a str>,
    pub(super) is_active: Option<bool>,
}

pub(super) async fn handle(
    args: &UpdateArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let (group, params) = build_params(args)?;
    let message = format!("Would update group '{group}'");
    mutation::run(
        ctx,
        w,
        DryRunPreview {
            resource: ResourceKind::Group,
            params,
            message,
        },
        move |client, params| async move {
            client.update_group(&group, &params).await?;
            Ok(Committed {
                result: ActionResult::updated_named(None, group.as_str(), ResourceKind::Group),
                message: format!("Updated group '{group}'"),
            })
        },
    )
    .await
}

fn build_params(args: &UpdateArgs<'_>) -> Result<(String, UpdateGroupParams)> {
    let input: JsonUpdateGroup = from_json::read_object_or_default(args.from_json)?;
    let target = from_json::resolve_string_target(
        args.group,
        input.group,
        "--from-json object cannot combine positional group with JSON group",
        "--from-json object requires a group",
    )?;
    let params = UpdateGroupParams {
        description: from_json::overlay(args.description, input.description),
        is_active: from_json::overlay(args.is_active, input.is_active),
    };
    validate_params(&params)?;
    Ok((target, params))
}

fn validate_params(params: &UpdateGroupParams) -> Result<()> {
    if params.description.is_none() && params.is_active.is_none() {
        return Err(BzrError::input(
            "no fields to update; specify at least one field to change".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
