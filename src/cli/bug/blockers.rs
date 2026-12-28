use clap::Args;

pub const LONG_ABOUT: &str = r"Show one shortest path to each open blocker of a bug.

Follow depends_on through open prerequisites. A blocker with no open
prerequisites of its own is marked 'no' in the OPEN CHILDREN column.
An incomplete report cannot establish that the root is clear.

Read-only. Works without credentials on public servers. See
bzr schema bug-blockers for the JSON and NDJSON payload.

Examples

  bzr bug blockers 12345
  bzr --json bug blockers 12345 --depth 2 --max-bugs 20";

#[derive(Args, Debug)]
pub(crate) struct BlockersArgs {
    /// Root bug ID.
    #[arg(value_parser = clap::value_parser!(u64).range(1..=i64::MAX as u64))]
    pub id: u64,
    /// Maximum distance from the root, in hops (1–10).
    #[arg(long, value_name = "N", default_value_t = 5,
        value_parser = clap::value_parser!(u8).range(1..=10))]
    pub depth: u8,
    /// Distinct bug reads, including the root and failed lookups (1–100).
    #[arg(long, value_name = "N", default_value_t = 100,
        value_parser = clap::value_parser!(u8).range(1..=100))]
    pub max_bugs: u8,
}

#[cfg(test)]
#[path = "blockers_tests.rs"]
mod tests;
