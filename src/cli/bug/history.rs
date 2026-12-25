use clap::Args;

pub const LONG_ABOUT: &str = r"Show the change history for one or more bugs.

Prints every recorded change to the bug's fields (status,
assignee, comments added, attachments, etc.) in chronological
order, including the user who made each change. Use `--since`
(ISO 8601 date or datetime) to limit the output to changes
after a given point, and `--field` to keep only changes to
the named fields.

Multi-ID: the bugs are read one at a time in argument order,
and a repeated ID is printed again. Table output separates
them with a `Bug #N` header. JSON output stays one flat array
in which each record also carries `bug_id`. Single-ID records
have no `bug_id`.

`--field` chooses changes; `--fields` chooses JSON keys. With
both, the changes are filtered first. On a multi-ID call
`bug_id` is kept even when `--fields` or `--exclude-fields`
would drop it; a note goes to stderr when that happens. With
one ID the record has no `bug_id`, so `--fields bug_id` alone
prints empty objects and `--exclude-fields bug_id` changes
nothing.

`--permissive` (multi-ID only) reports missing or
inaccessible bugs as one line each on stderr plus a count,
and exits 0. Without it the first such failure aborts.
Authentication, transport, TLS and data-integrity failures
always abort. Skipped bugs appear only on stderr, so check it
before treating an absent bug as unchanged.

Examples:

  bzr bug history 12345
  bzr bug history 12345 --since 2026-01-01
  bzr bug history 12345 --since 2026-04-15T00:00:00Z --json
  bzr bug history 12345 12346 --field target_milestone --json
  bzr bug history 12345 12346 --field status --field assignee
  bzr bug history 12345 12346 --permissive
  bzr bug history 12345 --field status --json --fields when,new_value

See bzr-bug-view(1) for the current state of a bug.";

/// Arguments for `bug history`.
#[derive(Args, Debug)]
pub(crate) struct HistoryArgs {
    /// Bug ID(s)
    #[arg(required = true, num_args = 1..)]
    pub ids: Vec<u64>,
    /// Only show changes after this date (ISO 8601)
    #[arg(long)]
    pub since: Option<String>,
    /// Only show changes to this field; repeat to match any of several.
    ///
    /// Compared without regard to case with the field names
    /// that history reports, after resolving the aliases bzr
    /// accepts elsewhere (`bug_status`, `assignee`). Custom
    /// `cf_*` fields work too. Flag changes are reported as
    /// `flagtypes.name`. A name that history does not use
    /// matches nothing and is not an error. To choose which JSON
    /// keys are printed, use `--fields`.
    #[arg(long, value_name = "NAME")]
    pub field: Vec<String>,
    /// Continue past per-bug failures (multi-ID only).
    ///
    /// Missing or inaccessible bugs are reported one per line
    /// on stderr and the command exits 0. Without this flag the
    /// first per-bug failure aborts. Rejected with exit code 7
    /// when only one bug ID is given.
    #[arg(long)]
    pub permissive: bool,
    #[command(flatten)]
    pub projection: crate::cli::ProjectionArgs,
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
