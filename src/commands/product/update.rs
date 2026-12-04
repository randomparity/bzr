use serde::Deserialize;

use crate::commands::runtime::input::from_json;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::mutation::{self, Committed, DryRunPreview};
use crate::error::{BzrError, Result};
use crate::output::result_types::{ActionResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::product::UpdateProductParams;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonUpdateProduct {
    name: Option<String>,
    description: Option<String>,
    default_milestone: Option<String>,
    is_open: Option<bool>,
}

pub(super) struct UpdateArgs<'a> {
    pub(super) from_json: Option<&'a str>,
    pub(super) name: Option<&'a str>,
    pub(super) description: Option<&'a str>,
    pub(super) default_milestone: Option<&'a str>,
    pub(super) is_open: Option<bool>,
}

pub(super) async fn handle(
    args: &UpdateArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let (name, params) = build_params(args)?;
    let message = format!("Would update product '{name}'");
    mutation::run(
        ctx,
        w,
        DryRunPreview {
            resource: ResourceKind::Product,
            params,
            message,
        },
        move |client, params| async move {
            client.update_product(&name, &params).await?;
            Ok(Committed {
                result: ActionResult::updated_named(None, name.as_str(), ResourceKind::Product),
                message: format!("Updated product '{name}'"),
            })
        },
    )
    .await
}

fn build_params(args: &UpdateArgs<'_>) -> Result<(String, UpdateProductParams)> {
    let input: JsonUpdateProduct = from_json::read_object_or_default(args.from_json)?;
    let target = from_json::resolve_string_target(
        args.name,
        input.name,
        "--from-json object cannot combine positional product name with JSON name",
        "--from-json object requires a product name",
    )?;
    let params = UpdateProductParams {
        description: from_json::overlay(args.description, input.description),
        default_milestone: from_json::overlay(args.default_milestone, input.default_milestone),
        is_open: from_json::overlay(args.is_open, input.is_open),
    };
    validate_params(&params)?;
    Ok((target, params))
}

fn validate_params(params: &UpdateProductParams) -> Result<()> {
    if params.description.is_none()
        && params.default_milestone.is_none()
        && params.is_open.is_none()
    {
        return Err(BzrError::input(
            "no fields to update; specify at least one field to change".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
