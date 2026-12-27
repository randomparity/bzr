use clap::Args;

pub const LONG_ABOUT: &str = r#"Find possible duplicates via XML-RPC in every API mode.

Check a proposed report before filing, or supply an existing bug ID
to search for other bugs with a similar summary. Choose exactly one
of --summary and --id. The optional --product filters matching reports
before Bugzilla follows duplicate links to their visible originals.

Read-only. Use an API key or anonymous access where supported. Results
are advisory and may be incomplete. An empty result cannot establish
uniqueness. JSON data is an array of candidates, and NDJSON gives one
record per line. See bzr schema duplicate-candidate for the row fields.

A summary with no word longer than two characters exits 7.
A REST login token cannot authorize this lookup (exit 9). Explicit
--api xmlrpc or --api hybrid with a token fails configuration (exit 3).
An unavailable XML-RPC method or endpoint exits 15.

Examples

  bzr bug possible-duplicates --summary "Printer stops" --product Core
  bzr --json bug possible-duplicates --id 12345

See bzr-bug-links(1) for recorded relationships."#;

#[derive(Args, Debug)]
pub(crate) struct PossibleDuplicatesArgs {
    /// Proposed summary with at least one word longer than two characters.
    ///
    /// For an existing bug, use `--id` instead.
    #[arg(
        long,
        required_unless_present = "id",
        conflicts_with = "id",
        value_name = "TEXT"
    )]
    pub summary: Option<String>,

    /// Look up this bug's summary and exclude the bug itself.
    ///
    /// For a draft report, use `--summary` instead.
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    pub id: Option<u64>,

    /// Restrict matching reports to this product. Originals can be in another product.
    #[arg(long, value_name = "NAME")]
    pub product: Option<String>,
}
