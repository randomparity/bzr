use serde::Deserialize;

use crate::commands::runtime::input::from_json;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::shared::{
    connect_and_configure, require_server_capability, RED_HAT_EXTENSION,
};
use crate::error::{BzrError, Result};
use crate::output::result_types::write_result;
use crate::output::writers::Writers;
use crate::types::component::UpdateComponentParams;

pub(super) struct UpdateArgs<'a> {
    pub(super) from_json: Option<&'a str>,
    pub(super) product: Option<&'a str>,
    pub(super) component: Option<&'a str>,
    pub(super) description: Option<&'a str>,
    pub(super) default_assignee: Option<&'a str>,
    pub(super) is_active: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(serde::Serialize))]
#[serde(deny_unknown_fields)]
struct JsonUpdateComponent {
    product: Option<String>,
    component: Option<String>,
    description: Option<String>,
    default_assignee: Option<String>,
    is_active: Option<bool>,
}

#[derive(Debug)]
struct ResolvedUpdate {
    product: String,
    component: String,
    description: Option<String>,
    default_assignee: Option<String>,
    is_active: Option<bool>,
}

pub(super) async fn handle(
    args: &UpdateArgs<'_>,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let input = build_update_input(args)?;
    let params = UpdateComponentParams {
        product: &input.product,
        component: &input.component,
        description: input.description.as_deref(),
        default_assignee: input.default_assignee.as_deref(),
        is_active: input.is_active,
    };
    if ctx.dry_run() {
        write_result(
            &serde_json::json!({
                "resource": "component",
                "action": "dry-run",
                "product": params.product,
                "component": params.component,
                "changes": {
                    "description": params.description,
                    "default_assignee": params.default_assignee,
                    "is_active": params.is_active,
                },
            }),
            &format!(
                "Would update component '{}' in product '{}'",
                params.component, params.product
            ),
            ctx.format(),
            w.out,
        );
        return Ok(());
    }
    let client = connect_and_configure(ctx).await?;
    if client.auth_mode() == crate::types::AuthMode::Token {
        return Err(BzrError::Auth(
            "component update uses XML-RPC and requires an API key; login tokens support REST only"
                .into(),
        ));
    }
    require_server_capability(ctx, &client, RED_HAT_EXTENSION, "component update").await?;
    client.update_component(params).await?;
    write_result(
        &serde_json::json!({
            "resource": "component",
            "action": "updated",
            "product": input.product,
            "component": input.component,
        }),
        &format!(
            "Updated component '{}' in product '{}'",
            input.component, input.product
        ),
        ctx.format(),
        w.out,
    );
    Ok(())
}

fn resolve_target(cli: Option<&str>, json: Option<String>, name: &str) -> Result<String> {
    let value = match (cli, json) {
        (Some(cli), Some(json)) => {
            if cli != json {
                return Err(BzrError::input_field(
                    format!("--{name} conflicts with --from-json '{name}'; use matching targets"),
                    name,
                    None,
                ));
            }
            json
        }
        (Some(value), None) => value.to_string(),
        (None, Some(value)) => value,
        (None, None) => {
            return Err(BzrError::input_field(
                format!("'{name}' is required; set --{name} or --from-json '{name}'"),
                name,
                None,
            ))
        }
    };
    if value.trim().is_empty() {
        return Err(BzrError::input_field(
            format!("--{name} must not be empty"),
            format!("--{name}"),
            None,
        ));
    }
    Ok(value)
}

fn build_update_input(args: &UpdateArgs<'_>) -> Result<ResolvedUpdate> {
    let input: JsonUpdateComponent = from_json::read_object_or_default(args.from_json)?;
    let input = ResolvedUpdate {
        product: resolve_target(args.product, input.product, "product")?,
        component: resolve_target(args.component, input.component, "component")?,
        description: from_json::overlay(args.description, input.description),
        default_assignee: from_json::overlay(args.default_assignee, input.default_assignee),
        is_active: from_json::overlay(args.is_active, input.is_active),
    };
    if input.description.is_none() && input.default_assignee.is_none() && input.is_active.is_none()
    {
        return Err(BzrError::input(
            "no fields to update; specify --description, --default-assignee, or --is-active \
             (or set them in --from-json)"
                .into(),
        ));
    }
    Ok(input)
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
