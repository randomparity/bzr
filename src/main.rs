use std::io::{IsTerminal, Write};
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser};
use tracing_subscriber::EnvFilter;

use bzr::cli::Cli;
use bzr::error::{self, BzrError, DispatchError};
use bzr::output::escape_terminal_controls;
use bzr::output::writers::{detected_stdout_width, resolve_table_width, TableWidth, Writers};
use bzr::types::OutputFormat;

// The functional suite exercises process startup and both output streams.
#[cfg_attr(test, mutants::skip)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Err(error) = validate_global_server_selection(&cli) {
        error.exit();
    }

    let filter =
        match tracing_filter_directive(cli.quiet, cli.verbose, std::env::var("RUST_LOG").is_ok()) {
            Some(directive) => EnvFilter::new(directive),
            None => EnvFilter::from_default_env(),
        };

    let stderr_ansi = tracing_ansi_enabled(
        cli.no_color,
        std::env::var_os("NO_COLOR").as_deref(),
        std::io::stderr().is_terminal(),
    );

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(stderr_ansi)
        .with_writer(std::io::stderr)
        .init();

    // Format and color selection use the original stdout destination.
    if cli.no_color || !std::io::stdout().is_terminal() {
        colored::control::set_override(false);
    }

    let format = match resolve_format(&cli) {
        Ok(f) => f,
        Err(e) => return handle_format_error(&e, &mut std::io::stderr()),
    };

    let quiet = cli.quiet && cfg!(any(unix, windows));

    let table_width = table_width_for_format(format, || {
        resolve_table_width(
            std::env::var_os("BZR_TABLE_WIDTH").as_deref(),
            if quiet { None } else { detected_stdout_width() },
        )
    });

    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    let mut sink = std::io::sink();
    let mut writers = if quiet {
        Writers::quiet(&mut sink, &mut err, table_width)
    } else {
        Writers::with_table_width(&mut out, &mut err, table_width)
    };

    if let Err(e) = bzr::dispatch(&cli, format, &mut writers).await {
        bzr::output::progress::error_event(
            cli.progress,
            writers.err,
            e.error_type(),
            e.exit_code(),
        );
        let _ = writeln!(writers.err, "{}", format_dispatch_error(&e, format));
        return exit_code(e.exit_code());
    }

    ExitCode::SUCCESS
}

fn table_width_for_format(
    format: OutputFormat,
    resolve: impl FnOnce() -> TableWidth,
) -> TableWidth {
    match format {
        OutputFormat::Table => resolve(),
        OutputFormat::Json | OutputFormat::Ndjson => TableWidth::default(),
    }
}

/// Convert the library's error code at the process boundary.
fn exit_code(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

/// Render a dispatch error for the user.
///
/// JSON-family output (`json` and `ndjson`) renders a structured error object
/// with `type`, `message`, and `exit_code` fields — one compact line, so an
/// `ndjson` stream stays parseable. Pretty `--json` additionally carries the
/// top-level `schema_version` envelope key (present iff the format is `Json`,
/// matching the success path); `ndjson` stays bare. Table output renders the
/// conventional `error: …` prefix.
fn format_dispatch_error(err: &DispatchError, format: OutputFormat) -> String {
    // Seed with the variant-specific structured keys, then write the three
    // universal keys LAST so a detail key can never clobber them.
    let mut error_object = err.structured_detail();
    error_object.insert("type".into(), err.error_type().into());
    error_object.insert("message".into(), err.to_string().into());
    error_object.insert("exit_code".into(), err.exit_code().into());
    let error_body = serde_json::Value::Object(error_object);
    let fallback = || r#"{"error":{"message":"serialization failed"}}"#.to_string();
    let formatted = match format {
        OutputFormat::Json => serde_json::to_string(&serde_json::json!({
            "schema_version": bzr::output::SCHEMA_VERSION,
            "error": error_body,
        }))
        .unwrap_or_else(|_| fallback()),
        OutputFormat::Ndjson => serde_json::to_string(&serde_json::json!({ "error": error_body }))
            .unwrap_or_else(|_| fallback()),
        OutputFormat::Table => format_table_error(err),
    };
    if format.is_json_family() {
        bzr::output::escape_json_bidi(&formatted)
    } else {
        formatted
    }
}

/// Render a `BzrError` in the conventional table-mode `error: …` line, escaping
/// any terminal controls the message carries (ADR 0070). Shared by the dispatch
/// error path and the format-resolution error path so the two cannot drift.
///
/// Escaping runs **per line**: several `BzrError` displays end in a bzr-authored,
/// multi-line remediation hint (the TLS trust hint in `tls::error::TLS_HINT`, the
/// "TLS certificate not trusted" body, the ISO-8601 flag rejection), and escaping the
/// whole display collapses those into one line of literal `\n`. The line structure is
/// bzr's own, so it is preserved; every other `Cc`/bidi character on each line is still
/// escaped. A server message that embeds its own newline therefore renders as an extra
/// stderr line rather than being flattened — a deliberate consequence recorded in
/// ADR 0070, since a free-form error line has no row structure to forge.
fn format_table_error(err: &impl std::fmt::Display) -> String {
    let body = err
        .to_string()
        .split('\n')
        .map(escape_terminal_controls)
        .collect::<Vec<_>>()
        .join("\n");
    format!("error: {body}")
}

/// Handle a format-resolution failure: write the escaped `error: …` rendering to
/// the given sink and return the process exit code. Split from `main` so the path is
/// unit-testable without spawning the binary.
fn handle_format_error(e: &BzrError, sink: &mut dyn Write) -> ExitCode {
    let _ = writeln!(sink, "{}", format_table_error(e));
    exit_code(e.exit_code())
}

/// Select the tracing filter directive based on CLI flags.
///
/// Returns `None` when `RUST_LOG` should be used (caller falls back to
/// `EnvFilter::from_default_env()`).
fn tracing_filter_directive(quiet: bool, verbose: u8, rust_log_set: bool) -> Option<&'static str> {
    if quiet {
        return Some("off");
    }
    if rust_log_set {
        return None;
    }
    Some(match verbose {
        0 => "bzr=warn",
        1 => "bzr=info",
        2 => "bzr=debug",
        _ => "bzr=trace",
    })
}

/// Decide whether the tracing subscriber may write ANSI escapes to stderr.
///
/// `tracing_subscriber::fmt` defaults ANSI on unless `NO_COLOR` holds a
/// non-empty value, and performs no terminal detection at all. An explicit
/// `with_ansi` call replaces that default outright, so this helper has to
/// re-apply the `NO_COLOR` rule rather than inherit it.
///
/// The stdout `colored` path (see `main`) is decided separately from stdout's
/// own terminal status, and treats any present `NO_COLOR` as off unless
/// `CLICOLOR_FORCE=1` outranks it; the two streams therefore disagree on an
/// empty value. See ADR 0058.
fn tracing_ansi_enabled(
    no_color_flag: bool,
    no_color_env: Option<&std::ffi::OsStr>,
    stderr_is_terminal: bool,
) -> bool {
    if no_color_flag || !stderr_is_terminal {
        return false;
    }
    no_color_env.is_none_or(std::ffi::OsStr::is_empty)
}

/// Resolve output format from flags, env var, and TTY detection.
///
/// Precedence: `--json` > `--output` > `BZR_OUTPUT` env > auto-detect
/// (JSON when stdout is not a TTY, table otherwise).
fn resolve_format(cli: &Cli) -> error::Result<OutputFormat> {
    if cli.json {
        if cli.output.is_some() {
            tracing::warn!("--output ignored because --json takes precedence");
        }
        return Ok(OutputFormat::Json);
    }
    if let Some(out) = cli.output {
        return Ok(out);
    }
    if let Ok(val) = std::env::var("BZR_OUTPUT") {
        return val.parse().map_err(BzrError::input);
    }
    if std::io::stdout().is_terminal() {
        Ok(OutputFormat::Table)
    } else {
        Ok(OutputFormat::Json)
    }
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;

fn validate_global_server_selection(cli: &Cli) -> Result<(), clap::Error> {
    // Clap checks conflicts before propagating globals across command levels.
    if cli.server.is_some() && cli.server_url.is_some() {
        return Err(Cli::command().error(
            clap::error::ErrorKind::ArgumentConflict,
            "--server cannot be used with --server-url",
        ));
    }
    Ok(())
}
