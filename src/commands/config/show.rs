use crate::cli::ProjectionArgs;
use crate::commands::runtime::invocation::CommandContext;
use crate::config::Config;
use crate::error::Result;
use crate::output::resources::config::{write_config, ConfigView, CONFIG_FIELDS};
use crate::output::writers::Writers;
use crate::validation::fields::projection_for;

pub(super) fn handle(
    projection: &ProjectionArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let projection = projection_for(
        ctx.format(),
        projection.fields.as_deref(),
        projection.exclude_fields.as_deref(),
        CONFIG_FIELDS,
        w.err,
    )?;
    let config = Config::load_at(ctx.config_path_override())?;
    let path = Config::path_at(ctx.config_path_override())?;
    let view = ConfigView::from_config(&config, &path);
    write_config(&view, ctx.format(), &projection, w.out);
    Ok(())
}

#[cfg(test)]
#[path = "show_tests.rs"]
mod tests;
