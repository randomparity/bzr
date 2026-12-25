//! Whoami command — shows the authenticated user's identity.

use crate::cli::ProjectionArgs;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::resources::user::write_whoami;
use crate::output::writers::Writers;
use crate::types::user::{WhoamiOutput, WHOAMI_FIELDS};

pub(crate) async fn execute(
    projection: &ProjectionArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let projection = crate::validation::fields::projection_for(
        ctx.format(),
        projection.fields.as_deref(),
        projection.exclude_fields.as_deref(),
        WHOAMI_FIELDS,
        w.err,
    )?;
    let client = super::runtime::shared::connect_and_configure(ctx).await?;
    let identity = client.whoami().await?;
    let output = WhoamiOutput {
        identity,
        server_name: client.server_name().to_string(),
        auth_mode: client.auth_mode(),
    };
    write_whoami(&output, ctx.format(), &projection, w.out);
    Ok(())
}

#[cfg(test)]
#[path = "whoami_tests.rs"]
mod tests;
