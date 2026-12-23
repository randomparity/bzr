//! Output formatting modules.
//!
//! Command modules import resource writers from their owning leaf module so
//! unused facade exports do not accumulate as output formats change.

/// Version of the `--json` output contract: the versioned envelope with optional
/// result metadata, plus the payload shapes inside `data`. Bumped manually per the JSON
/// Output Stability policy in `docs/bzr-cli.md`, independent of the crate
/// version. Present in `--json` output only (never `--output ndjson`).
pub const SCHEMA_VERSION: &str = "4.0.10";

mod formatting;
pub(crate) mod pagination;
pub mod progress;
pub(crate) mod resources;
pub(crate) mod result_types;
pub mod writers;

/// Terminal-control escaping, re-exported for the command layer and the binary (ADR
/// 0070). The `formatting` module is private; this is the public path.
pub use formatting::escape_terminal_controls;

/// Standard bidi escaping for serialized JSON, shared with the binary (ADR 0072).
pub use formatting::escape_json_bidi;
