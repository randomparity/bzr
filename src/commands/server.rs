use crate::cli::ServerAction;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::resources::server::{
    write_server_capabilities, write_server_info, SERVER_INFO_FIELDS,
};
use crate::output::writers::Writers;
use crate::types::capabilities::SERVER_CAPABILITIES_FIELDS;

pub(crate) async fn execute(
    action: &ServerAction,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let format = ctx.format();
    let (projection, known) = match action {
        ServerAction::Info { projection } => (projection, SERVER_INFO_FIELDS),
        ServerAction::Capabilities { projection } => (projection, SERVER_CAPABILITIES_FIELDS),
    };
    let projection = crate::validation::fields::projection_for(
        format,
        projection.fields.as_deref(),
        projection.exclude_fields.as_deref(),
        known,
        w.err,
    )?;
    let client = super::runtime::shared::connect_and_configure(ctx).await?;

    match action {
        ServerAction::Info { .. } => {
            let info = client.server_info().await?;
            write_server_info(&info, format, &projection, w.out);
        }
        ServerAction::Capabilities { .. } => {
            let caps = client.server_capabilities().await?;
            write_server_capabilities(&caps, format, &projection, w.out);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
