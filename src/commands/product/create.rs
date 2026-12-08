use serde::Deserialize;

use crate::commands::runtime::input::from_json;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::mutation::{self, Committed, DryRunPreview};
use crate::error::Result;
use crate::output::result_types::{ActionResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::product::CreateProductParams;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonCreateProduct {
    name: Option<String>,
    description: Option<String>,
    version: Option<String>,
    is_open: Option<bool>,
}

pub(super) struct CreateArgs<'a> {
    pub(super) from_json: Option<&'a str>,
    pub(super) name: Option<&'a str>,
    pub(super) description: Option<&'a str>,
    pub(super) version: Option<&'a str>,
    pub(super) is_open: Option<bool>,
}

pub(super) async fn handle(
    args: &CreateArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let params = build_params(args)?;
    let message = format!("Would create product '{}'", params.name);
    mutation::run(
        ctx,
        w,
        DryRunPreview {
            resource: ResourceKind::Product,
            params,
            message,
        },
        |client, params| async move {
            let id = client.create_product(&params).await?;
            Ok(Committed {
                result: ActionResult::created_named(
                    id,
                    params.name.as_str(),
                    ResourceKind::Product,
                ),
                message: format!("Created product #{id} '{}'", params.name),
            })
        },
    )
    .await
}

fn build_params(args: &CreateArgs<'_>) -> Result<CreateProductParams> {
    let input: JsonCreateProduct = from_json::read_object_or_default(args.from_json)?;
    Ok(CreateProductParams {
        name: from_json::required_string(from_json::overlay(args.name, input.name), "name")?,
        description: from_json::required_string(
            from_json::overlay(args.description, input.description),
            "description",
        )?,
        version: from_json::overlay(args.version, input.version)
            .unwrap_or_else(|| "unspecified".to_string()),
        is_open: from_json::overlay(args.is_open, input.is_open).unwrap_or(true),
    })
}

#[cfg(test)]
#[path = "create_tests.rs"]
mod tests;
