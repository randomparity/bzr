//! Bug subcommand handlers, split per-action.

use crate::cli::BugAction;
use crate::commands::runtime::invocation::CommandCapabilities;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::search::fields::{
    validate_json_field_selection, validate_table_columns, warn_unknown_fields, ColumnSpec,
};
use crate::error::Result;
use crate::output::writers::Writers;
use crate::types::output::OutputFormat;

mod adjacency;
mod blockers;
mod clone;
mod compound;
mod create;
mod create_json;
mod external_bug;
mod history;
mod links;
mod list;
mod my;
mod possible_duplicates;
mod requests;
mod search;
mod tag;
mod undo;
mod update;
mod update_json;
mod verbs;
mod view;

/// The `--fields` / `--exclude-fields` column spec for the four field-bearing
/// bug actions, or `None` for actions that take no field selection.
fn bug_column_spec(action: &BugAction) -> Option<ColumnSpec<'_>> {
    let field_args = match action {
        BugAction::List(a) => &a.field_args,
        BugAction::My(a) => &a.field_args,
        BugAction::Search(a) => &a.field_args,
        BugAction::View(a) => &a.field_args,
        _ => return None,
    };
    Some(ColumnSpec::new(
        field_args.fields.as_deref(),
        field_args.exclude_fields.as_deref(),
    ))
}

#[must_use]
pub(crate) fn capabilities(action: &BugAction) -> CommandCapabilities {
    match action {
        BugAction::Adjacency(_)
        | BugAction::Blockers(_)
        | BugAction::List(_)
        | BugAction::View(_)
        | BugAction::Search(_)
        | BugAction::History(_)
        | BugAction::Links(_)
        | BugAction::PossibleDuplicates(_) => CommandCapabilities::anonymous(),
        BugAction::My(_) => CommandCapabilities::authenticated("bug my"),
        BugAction::Requests(args) if args.user.is_some() => CommandCapabilities::anonymous(),
        BugAction::Requests(_) => CommandCapabilities::authenticated("bug requests"),
        BugAction::Create(_) => CommandCapabilities::BUG_CREATE,
        BugAction::Clone(_) => CommandCapabilities::BUG_CLONE,
        BugAction::Undo { .. } => CommandCapabilities::BUG_UNDO,
        BugAction::Update(_) => CommandCapabilities::BUG_UPDATE,
        BugAction::Tag(_) => CommandCapabilities::BUG_TAG,
        BugAction::ExternalBug(_) => CommandCapabilities::BUG_EXTERNAL_BUG,
        BugAction::Resolve(_) => CommandCapabilities::BUG_RESOLVE,
        BugAction::Close(_) => CommandCapabilities::BUG_CLOSE,
        BugAction::Reopen(_) => CommandCapabilities::BUG_REOPEN,
        BugAction::Dup(_) => CommandCapabilities::BUG_DUP,
    }
}

/// Dispatch bug actions to their respective handlers.
pub(crate) async fn execute(
    action: &BugAction,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let format = ctx.format();
    update::validate_action(action)?;
    if let BugAction::Adjacency(args) = action {
        adjacency::validate(args)?;
    }

    // `--web` resolves the bug's URL from local config and opens (or prints)
    // it — no auth, no network, no field selection. Short-circuit before any
    // of the connect/validate machinery below.
    if let BugAction::View(args) = action {
        if args.web {
            return view::handle_web(&args.ids, ctx, format, w);
        }
    }

    // Resolve the field selection before any network I/O. A selection that
    // leaves nothing to show exits 7 deterministically — measured against the
    // five-column default in table mode, against the full field universe in
    // JSON mode (where output is trimmed gh-style to the selected keys). Either
    // way the exit code is independent of subcommand or server reachability.
    // `bug view` is exempt from this zero-field error in both modes: a sparse
    // (or empty `{}`) single-bug result is coherent, not an error. Custom
    // `cf_*` fields are recognized dynamic fields. Other unknown `--fields`
    // tokens warn once on stderr for JSON output and for `bug view` table
    // output, since those lenient paths would otherwise hide a typo.
    if let Some(spec) = bug_column_spec(action) {
        let is_view = matches!(action, BugAction::View(_));
        match format {
            OutputFormat::Table => {
                if is_view {
                    warn_unknown_fields(spec, w.err);
                } else {
                    validate_table_columns(spec)?;
                }
            }
            OutputFormat::Json | OutputFormat::Ndjson => {
                if !is_view {
                    validate_json_field_selection(spec)?;
                }
                warn_unknown_fields(spec, w.err);
            }
        }
    }

    // Search builds its own client because --from-url may resolve a different
    // server from the URL hostname. Skip the shared connect to avoid double
    // auth/version detection on every `bug search` invocation.
    if let BugAction::Search(args) = action {
        return search::handle(args, ctx, w).await;
    }

    match action {
        BugAction::Blockers(_)
        | BugAction::Adjacency(_)
        | BugAction::List(_)
        | BugAction::View(_)
        | BugAction::My(_) => execute_connected_read(action, ctx, format, w).await,
        BugAction::Requests(args) => requests::handle(args, ctx, w).await,
        BugAction::History(args) => history::handle(args, ctx, w).await,
        BugAction::PossibleDuplicates(args) => possible_duplicates::handle(args, ctx, w).await,
        BugAction::Links(args) => links::handle(args, ctx, w).await,
        BugAction::Create(args) => create::handle(args, ctx, w).await,
        BugAction::Clone(args) => clone::handle(args, ctx, w).await,
        BugAction::Undo { path } => undo::handle(path, ctx, w).await,
        BugAction::Update(args) => update::handle(args, ctx, w).await,
        BugAction::Tag(args) => tag::handle(args, ctx, w).await,
        BugAction::ExternalBug(args) => external_bug::handle(args, ctx, w).await,
        BugAction::Resolve(a) => verbs::resolve(a, ctx, w).await,
        BugAction::Close(a) => verbs::close(a, ctx, w).await,
        BugAction::Reopen(a) => verbs::reopen(a, ctx, w).await,
        BugAction::Dup(a) => verbs::dup(a, ctx, w).await,
        BugAction::Search(_) => unreachable!("handled above"),
    }
}

async fn execute_connected_read(
    action: &BugAction,
    ctx: &CommandContext,
    format: OutputFormat,
    w: &mut Writers<'_>,
) -> Result<()> {
    let client = crate::commands::runtime::shared::connect_and_configure(ctx).await?;
    match action {
        BugAction::Blockers(args) => blockers::handle(&client, args, format, w).await,
        BugAction::Adjacency(args) => adjacency::handle(&client, args, format, w).await,
        BugAction::List(args) => list::handle(&client, args, format, ctx.progress(), w).await,
        BugAction::View(args) => view::handle(&client, args, format, w).await,
        BugAction::My(args) => my::handle(&client, args, format, w).await,
        _ => unreachable!("only read actions are routed here"),
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
