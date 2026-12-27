use clap::{Args, Subcommand};

use crate::types::bug::Overrides;

/// Argument IDs of the manually supplied filter flags on saved-query commands.
/// Centralized so the mutual-exclusivity lists on `--from-url` / `--search`
/// stay in sync when a filter flag is added or renamed (rather than
/// hand-maintaining two literal lists).
const FILTER_FLAG_ARGS: [&str; 16] = [
    "product",
    "component",
    "status",
    "assignee",
    "creator",
    "priority",
    "severity",
    "whiteboard",
    "target_milestone",
    "version",
    "op_sys",
    "platform",
    "resolution",
    "qa_contact",
    "url",
    "tag",
];

/// Arguments for `query save`.
#[derive(Debug, Args)]
pub(crate) struct SaveArgs {
    /// Query name
    pub name: String,
    /// Import query from a Bugzilla `buglist.cgi` URL.
    ///
    /// Parses the URL's query parameters into known filters
    /// where possible; unrecognized parameters are stored
    /// verbatim and passed through at run time. Mutually
    /// exclusive with `--search` and every filter flag.
    #[arg(long, conflicts_with = "search", conflicts_with_all = FILTER_FLAG_ARGS)]
    pub from_url: Option<String>,
    /// Free-text search query (creates a `search`-kind saved query).
    ///
    /// Mutually exclusive with `--from-url` and the structured
    /// filter flags. Stores the query as a free-text search;
    /// `bzr query run <name>` then issues the same search
    /// against the configured server.
    #[arg(long, conflicts_with_all = FILTER_FLAG_ARGS)]
    pub search: Option<String>,
    #[command(flatten)]
    pub filters: crate::cli::BugFilterArgs,
    #[command(flatten)]
    pub actor_filters: crate::cli::BugActorFilterArgs,
    /// Max number of results
    #[arg(long)]
    pub limit: Option<u32>,
    /// Only return these fields (comma-separated). Built-in fields and
    /// Bugzilla custom fields named `cf_*` are valid.
    #[arg(long)]
    pub fields: Option<String>,
    /// Exclude these fields (comma-separated), including custom `cf_*`
    /// fields when requested.
    #[arg(long)]
    pub exclude_fields: Option<String>,
    /// Filter to bugs created at or after this date (saved into the query).
    ///
    /// Accepts the same forms as `bzr bug list --created-since`.
    #[arg(long, value_name = "DATE")]
    pub created_since: Option<String>,
    /// Filter to bugs last modified at or after this date (saved into the query).
    ///
    /// Accepts the same forms as `bzr bug list --changed-since`.
    #[arg(long, value_name = "DATE")]
    pub changed_since: Option<String>,
    #[command(flatten)]
    pub sort_args: crate::cli::SortArgs,
}

/// Arguments for `query show`.
#[derive(Debug, Args)]
pub(crate) struct ShowArgs {
    /// Query name
    pub name: String,
    #[command(flatten)]
    pub projection: crate::cli::ProjectionArgs,
}

/// Arguments for `query delete`.
#[derive(Debug, Args)]
pub(crate) struct DeleteArgs {
    /// Query name
    pub name: String,
}

/// Arguments for `query update`.
#[derive(Debug, Args)]
pub(crate) struct UpdateArgs {
    /// Query name
    pub name: String,
    /// Refresh this saved query from a Bugzilla `buglist.cgi` URL.
    ///
    /// Replaces the saved query's URL-derived filters, raw passthrough params,
    /// source URL, and saved server. Mutually exclusive with manual filter
    /// flags, `--search`, and `--clear`.
    #[arg(long, conflicts_with = "search", conflicts_with = "clear")]
    #[arg(conflicts_with_all = FILTER_FLAG_ARGS)]
    pub from_url: Option<String>,
    /// Replace the free-text search
    #[arg(long, conflicts_with_all = FILTER_FLAG_ARGS)]
    pub search: Option<String>,
    #[command(flatten)]
    pub filters: crate::cli::BugFilterArgs,
    #[command(flatten)]
    pub actor_filters: crate::cli::BugActorFilterArgs,
    /// Replace the saved limit
    #[arg(long)]
    pub limit: Option<u32>,
    /// Replace the saved field selection (comma-separated)
    #[arg(long)]
    pub fields: Option<String>,
    /// Replace the saved field exclusion (comma-separated)
    #[arg(long)]
    pub exclude_fields: Option<String>,
    /// Replace the saved `creation_time` filter (same forms as `bzr bug list`)
    #[arg(long, value_name = "DATE")]
    pub created_since: Option<String>,
    /// Replace the saved `last_change_time` filter
    #[arg(long, value_name = "DATE")]
    pub changed_since: Option<String>,
    /// Reset a field to unset (repeatable). Names match the long flags.
    #[arg(long, value_name = "FIELD")]
    pub clear: Vec<String>,
    #[command(flatten)]
    pub sort_args: crate::cli::SortArgs,
}

/// Arguments for `query run`.
#[derive(Debug, Args)]
pub(crate) struct RunArgs {
    /// Query name
    pub name: String,
    /// Override the saved limit
    #[arg(long)]
    pub limit: Option<u32>,
    /// Print only the count of matching bugs.
    ///
    /// Requests id-only results and lifts the row limit, matching
    /// `bug list --count` / `bug search --count`. Cannot be combined
    /// with `--offset` or `--paginate`.
    #[arg(long)]
    pub count: bool,
    #[command(flatten)]
    pub field_args: crate::cli::FieldArgs,
    /// Override the saved `creation_time` filter for this run.
    ///
    /// Same accepted forms as `bzr bug list --created-since`.
    #[arg(long, value_name = "DATE")]
    pub created_since: Option<String>,
    /// Override the saved `last_change_time` filter for this run.
    ///
    /// Same accepted forms as `bzr bug list --changed-since`.
    #[arg(long, value_name = "DATE")]
    pub changed_since: Option<String>,
    #[command(flatten)]
    pub filters: crate::cli::BugFilterArgs,
    #[command(flatten)]
    pub actor_filters: crate::cli::BugActorFilterArgs,
    #[command(flatten)]
    pub sort_args: crate::cli::SortArgs,
    #[command(flatten)]
    pub page_args: crate::cli::PageArgs,
}

impl RunArgs {
    pub(crate) fn filter_overrides(&self) -> Overrides<'_> {
        fn supplied(values: &[String]) -> Option<&[String]> {
            (!values.is_empty()).then_some(values)
        }
        Overrides {
            product: supplied(&self.filters.product),
            component: supplied(&self.filters.component),
            status: supplied(&self.filters.status),
            priority: supplied(&self.filters.priority),
            severity: supplied(&self.filters.severity),
            whiteboard: supplied(&self.filters.whiteboard),
            target_milestone: supplied(&self.filters.target_milestone),
            version: supplied(&self.filters.version),
            op_sys: supplied(&self.filters.op_sys),
            platform: supplied(&self.filters.platform),
            resolution: supplied(&self.filters.resolution),
            qa_contact: supplied(&self.filters.qa_contact),
            url: supplied(&self.filters.url),
            tags: supplied(&self.filters.tag),
            assigned_to: supplied(&self.actor_filters.assignee),
            creator: supplied(&self.actor_filters.creator),
            ..Overrides::default()
        }
    }
}

#[derive(Subcommand)]
#[expect(
    clippy::doc_markdown,
    reason = "doc examples are literal shell commands; wrapping URLs in <> or identifiers in backticks would degrade copy-paste UX"
)]
pub(crate) enum QueryAction {
    /// Save a named query (filter flags or a Bugzilla URL) for later reuse.
    ///
    /// Three mutually exclusive input modes are supported. Filter
    /// flags (`--product`, `--component`, `--status`, ...) store a
    /// structured filter with the same semantics as `bzr bug list`.
    /// `--search "..."` stores a free-text search. `--from-url '...'`
    /// parses a Bugzilla `buglist.cgi` URL into known filters and
    /// preserves unrecognized parameters verbatim.
    ///
    /// `--limit`, `--fields`, and `--exclude-fields` are stored
    /// alongside the query and become run-time defaults; they can be
    /// overridden per invocation by the matching flags on
    /// `bzr query run`.
    ///
    /// `--created-since` / `--changed-since` save Bugzilla
    /// `creation_time` / `last_change_time` filters into the
    /// query. Same accepted forms as `bzr bug list --created-since`.
    /// Validated at save time; malformed input exits 7.
    ///
    /// Eight additional bzl-parity field filters are accepted with the
    /// same semantics as `bzr bug list --whiteboard` etc. (see
    /// bzr-bug-list(1) for syntax and substring vs exact match
    /// distinction).
    ///
    /// Examples:
    ///
    ///   bzr query save firefox-new --product Firefox --status NEW
    ///   bzr query save crashes --search "crash in tab"
    ///   bzr query save my-saved \
    ///     --from-url 'https://bz/buglist.cgi?product=Firefox'
    ///   bzr query save recent-firefox --product Firefox --changed-since 2026-04-01
    ///
    /// See bzr-query-run(1) to execute a saved query,
    /// bzr-query-list(1) for the inventory, and bzr-bug-list(1) for
    /// one-shot listing.
    #[command(verbatim_doc_comment)]
    Save(SaveArgs),
    /// List all saved queries.
    ///
    /// Prints each query's name, kind (list / search / url), and a
    /// short summary of its parameters. Use `--json` for a structured
    /// listing: an object whose keys are the query names.
    ///
    /// `--fields` and `--exclude-fields` select JSON keys inside each
    /// saved query, such as `kind` or `product`. Every query name stays
    /// in the output, also when a query has none of the selected fields,
    /// and `name` itself is not a field here. They do not select bug
    /// fields: a saved query stores that choice under its own keys
    /// `fields` and `exclude_fields`, and `bzr query run` applies it.
    ///
    /// Examples:
    ///
    ///   bzr query list
    ///   bzr query list --json | jq -r '.data | keys[]'
    ///   bzr query list --json --fields kind,product
    ///
    /// See bzr-query-show(1) for the full parameters of one query.
    #[command(verbatim_doc_comment)]
    List {
        #[command(flatten)]
        projection: crate::cli::ProjectionArgs,
    },

    /// Show the parameters of one saved query.
    ///
    /// Prints the query's name, kind, every stored parameter, and
    /// any raw URL pass-through values. Useful for verifying what
    /// `bzr query run <name>` will execute.
    ///
    /// `--fields` and `--exclude-fields` select the JSON keys to
    /// print: `name`, `kind` and the stored parameters. They do not
    /// select bug fields: the saved query stores that choice under its
    /// own keys `fields` and `exclude_fields`, and `bzr query run`
    /// applies it.
    ///
    /// Examples:
    ///
    ///   bzr query show firefox-new
    ///   bzr query show firefox-new --json
    ///   bzr query show firefox-new --json --fields kind,fields,exclude_fields
    ///
    /// See bzr-query-run(1) to execute and bzr-query-list(1) for
    /// the inventory.
    #[command(verbatim_doc_comment)]
    Show(ShowArgs),

    /// Delete a saved query.
    ///
    /// Removes the named query from the local config. Does not
    /// prompt for confirmation -- if you need recovery, restore the
    /// previous `~/.config/bzr/config.toml` from backup or re-create
    /// the query.
    ///
    /// Examples:
    ///
    ///   bzr query delete firefox-new
    ///
    /// See bzr-query-list(1) to verify the query exists first.
    #[command(verbatim_doc_comment)]
    Delete(DeleteArgs),

    /// Update fields of an existing saved query in place.
    ///
    /// Merges the supplied flags into the named query without
    /// re-specifying the rest: a filter flag (repeatable) replaces
    /// that field's saved list, a scalar flag (`--limit`,
    /// `--fields`, `--search`, `--created-since`, ...) replaces that
    /// value, and an omitted flag leaves it unchanged. Use
    /// `--clear <field>` (repeatable) to reset a saved field; valid
    /// names are the long flag names (`product`, `status`, `limit`,
    /// `fields`, `search`, `created-since`, `sort`, ...). At least
    /// one change is required, and the result must keep at least one
    /// filter set (exit 7 otherwise). URL pass-through params from a
    /// `--from-url` query are preserved. If a field is both set and
    /// cleared in one call, `--clear` wins.
    ///
    /// `--from-url` refreshes the saved query from a Bugzilla
    /// `buglist.cgi` URL, replacing URL-derived filters, raw
    /// pass-through params, source URL, and saved server. It is
    /// mutually exclusive with `--search`, manual filter flags, and
    /// `--clear`; `--limit`, `--fields`, date filters, and sorting
    /// may still be supplied as stored overrides.
    ///
    /// Examples:
    ///
    ///   bzr query update firefox-new --status ASSIGNED
    ///   bzr query update firefox-new --limit 100 --clear severity
    ///   bzr query update firefox-web --from-url 'https://bz/buglist.cgi?product=Firefox'
    ///
    /// See bzr-query-save(1) to create one and bzr-query-show(1) to
    /// inspect the result.
    #[command(verbatim_doc_comment)]
    Update(UpdateArgs),

    /// Run a saved query against a Bugzilla server.
    ///
    /// Reads the query's stored parameters (filter flags, free-text
    /// search, or parsed URL) and executes them against the
    /// configured server. Per-invocation overrides: `--limit`
    /// replaces the saved limit, `--fields` / `--exclude-fields`
    /// replace the saved field selections, and `--server` runs the
    /// query against a different server than the one current when
    /// the query was saved.
    ///
    /// The output format matches `bzr bug list` (table by default,
    /// JSON with `--json`).
    ///
    /// `--created-since` / `--changed-since` override the saved
    /// query's date filters for this run; passing them clears
    /// nothing (`None` keeps the saved value), matching the
    /// existing `--limit` / `--fields` override convention.
    ///
    /// All sixteen shared filters from `bzr bug list` are
    /// also overrideable here. Passing a flag replaces the saved
    /// list for that field; omitting it keeps the saved value.
    /// These overrides apply to this run only — to change a saved
    /// field permanently use `bzr query update <NAME>` (with
    /// `--clear <FIELD>` to reset one).
    ///
    /// Examples:
    ///
    ///   bzr query run firefox-new
    ///   bzr query run firefox-new --limit 10
    ///   bzr query run firefox-new --status ASSIGNED --tag triage
    ///   bzr query run firefox-new --server staging
    ///   bzr query run recent-firefox --changed-since 2026-05-01
    ///
    /// See bzr-query-save(1) to define a query, bzr-query-show(1)
    /// to inspect what will run, and bzr-bug-list(1) for ad-hoc
    /// listing without a saved query.
    #[command(verbatim_doc_comment)]
    Run(RunArgs),

    /// Save a complete observation in a new JSON file and print the match count.
    ///
    /// Ignores stored paging, sorting and field selection. Protect the file like
    /// the query itself. See bzr schema query-snapshot for its format.
    Snapshot {
        name: String,
        file: std::path::PathBuf,
    },

    /// Compare every current match with an unchanged query snapshot file.
    ///
    /// Reports IDs that entered, left or changed last_change_time. Use the same
    /// server, account and saved definition. See bzr schema query-comparison.
    Compare {
        name: String,
        file: std::path::PathBuf,
        /// Check current state and recorded changes for the first 20 departed IDs.
        ///
        /// Use a trusted file. Makes up to 40 extra requests and reports lookup
        /// failures separately. History is unavailable in XML-RPC mode.
        #[arg(long)]
        explain_left: bool,
    },
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
