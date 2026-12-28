//! Saved query management commands.
//!
//! Query operations (save/list/show/delete) are pure local file I/O.
//! Running, capturing and comparing queries require a network client.

use crate::cli::{DeleteArgs, QueryAction, ShowArgs};
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::saved;
use crate::config::Config;
use crate::error::Result;
use crate::output::resources::query::{write_query_detail, write_query_list, write_query_saved};
use crate::output::writers::Writers;
use crate::types::query::{SavedQuery, QUERY_FIELDS};
use crate::validation::fields::projection_for;

mod departures;
mod run;
mod save;
mod snapshot;
mod update;

pub(crate) async fn execute(
    action: &QueryAction,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    match action {
        QueryAction::Save(args) => save::handle(args, ctx, w),
        QueryAction::List { projection } => {
            let projection = projection_for(
                ctx.format(),
                projection.fields.as_deref(),
                projection.exclude_fields.as_deref(),
                QUERY_FIELDS,
                w.err,
            )?;
            saved::list(
                ctx,
                |config| &config.queries,
                |entries| write_query_list(entries, ctx.format(), &projection, w.out),
            )
        }
        QueryAction::Show(ShowArgs { name, projection }) => {
            let projection = projection_for(
                ctx.format(),
                projection.fields.as_deref(),
                projection.exclude_fields.as_deref(),
                &[&["name"], QUERY_FIELDS].concat(),
                w.err,
            )?;
            saved::show(
                ctx,
                "query",
                name,
                |config| &config.queries,
                |value| write_query_detail(name, value, ctx.format(), &projection, w.out),
            )
        }
        QueryAction::Update(args) => update::handle(args, ctx, w),
        QueryAction::Delete(DeleteArgs { name }) => saved::delete(
            ctx,
            "query",
            name,
            |config| &mut config.queries,
            || write_query_saved(name, "Deleted", ctx.format(), w.out),
        ),
        QueryAction::Snapshot { name, file } => snapshot::capture(name, file, ctx, w).await,
        QueryAction::Compare {
            name,
            file,
            explain_left,
        } => snapshot::compare(name, file, *explain_left, ctx, w).await,
        QueryAction::Run(args) => run::handle(args, ctx, w).await,
    }
}

fn resolve(name: &str, ctx: &CommandContext) -> Result<(SavedQuery, CommandContext)> {
    use crate::commands::runtime::invocation::context::InferredServer;

    let mut config = Config::load_at(ctx.config_path_override())?;
    let query = config
        .queries
        .remove(name)
        .ok_or_else(|| saved::missing("query", name))?;
    let selected = ctx.with_server_selection(
        query.server.as_deref(),
        InferredServer::SavedQuery(name.to_owned()),
    );
    Ok((query, selected))
}

/// The `order` clause to persist for a saved query: `Some` only when `--sort`
/// is given, so `query run` applies its own stable default otherwise.
fn explicit_sort_order(sort_args: &crate::cli::SortArgs) -> Option<String> {
    sort_args
        .sort
        .as_ref()
        .map(|_| crate::validation::build_order(sort_args.sort.as_deref(), sort_args.order))
}

#[derive(Clone, Copy)]
struct UrlQueryOverrides<'a> {
    limit: Option<u32>,
    fields: Option<&'a str>,
    exclude_fields: Option<&'a str>,
    creation_time: Option<&'a str>,
    last_change_time: Option<&'a str>,
    sort_args: &'a crate::cli::SortArgs,
}

fn saved_query_from_url(
    url_str: &str,
    overrides: UrlQueryOverrides<'_>,
    config: &Config,
) -> Result<SavedQuery> {
    let parsed = crate::commands::runtime::input::url_parser::parse_bugzilla_url(url_str, config)?;
    let mut query = parsed.query;
    query.limit = overrides.limit.or(query.limit);
    query.fields = overrides.fields.map(ToOwned::to_owned).or(query.fields);
    query.exclude_fields = overrides
        .exclude_fields
        .map(ToOwned::to_owned)
        .or(query.exclude_fields);
    query.creation_time = overrides
        .creation_time
        .map(ToOwned::to_owned)
        .or(query.creation_time);
    query.last_change_time = overrides
        .last_change_time
        .map(ToOwned::to_owned)
        .or(query.last_change_time);
    query.order = explicit_sort_order(overrides.sort_args);
    Ok(query)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

#[cfg(test)]
mod delete_tests;

#[cfg(test)]
mod list_tests;

#[cfg(test)]
mod show_tests;

#[cfg(test)]
mod test_helpers;

#[cfg(test)]
mod snapshot_tests;
