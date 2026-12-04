use crate::commands::runtime::input::from_json;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::mutation::{self, Committed, DryRunPreview};
use crate::error::Result;
use crate::output::result_types::{ActionResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::component::CreateComponentParams;
use serde::Deserialize;

pub(super) struct CreateArgs<'a> {
    pub(super) from_json: Option<&'a str>,
    pub(super) product: Option<&'a str>,
    pub(super) name: Option<&'a str>,
    pub(super) description: Option<&'a str>,
    pub(super) default_assignee: Option<&'a str>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonCreateComponent {
    product: Option<String>,
    name: Option<String>,
    description: Option<String>,
    default_assignee: Option<String>,
}

pub(super) async fn handle(
    args: &CreateArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let params = build_create_params(args)?;
    let message = format!(
        "Would create component '{}' in product '{}'",
        params.name, params.product
    );
    mutation::run(
        ctx,
        w,
        DryRunPreview {
            resource: ResourceKind::Component,
            params,
            message,
        },
        |client, params| async move {
            let id = client.create_component(&params).await?;
            Ok(Committed {
                result: ActionResult::created(id, ResourceKind::Component),
                message: format!("Created component #{id} in product '{}'", params.product),
            })
        },
    )
    .await
}

fn build_create_params(args: &CreateArgs<'_>) -> Result<CreateComponentParams> {
    let input: JsonCreateComponent = from_json::read_object_or_default(args.from_json)?;
    Ok(CreateComponentParams {
        product: from_json::required_string(
            from_json::overlay(args.product, input.product),
            "product",
        )?,
        name: from_json::required_string(from_json::overlay(args.name, input.name), "name")?,
        description: from_json::required_string(
            from_json::overlay(args.description, input.description),
            "description",
        )?,
        default_assignee: from_json::required_string(
            from_json::overlay(args.default_assignee, input.default_assignee),
            "default_assignee",
        )?,
    })
}

#[cfg(test)]
#[path = "create_tests.rs"]
mod tests;
