//! Build helpers for the `bzr` workspace.
//!
//! Generates manpages from the clap tree, measures Rust test targets offline and
//! records GitHub workflow durations.
//!
//! Run via `cargo run -p xtask -- man [--out DIR]`. Regeneration reconciles
//! against the output directory's `.bzr-manpages-v1` record; see
//! `docs/dev/manpages.md`.

mod ci_timing;
mod manifest;
mod manpages;
mod test_runtime;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use clap::{CommandFactory, Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask", about = "Internal build helpers for bzr")]
struct Xtask {
    #[command(subcommand)]
    cmd: XtaskCmd,
}

#[derive(Subcommand)]
enum XtaskCmd {
    /// Record new GitHub workflow durations and compare them with history offline.
    CiTiming(ci_timing::Args),
    /// Measure Rust test targets and compare saved runs offline.
    TestRuntime {
        #[command(subcommand)]
        action: test_runtime::Action,
    },
    /// Generate roff manpages for `bzr` and all subcommands.
    Man {
        /// Output directory; created if missing. Defaults to `man/man1` at the
        /// workspace root so packagers can consume a stable path.
        #[arg(long, default_value = "man/man1")]
        out: PathBuf,
    },
}

fn main() -> Result<ExitCode> {
    let xtask = Xtask::parse();
    match xtask.cmd {
        XtaskCmd::Man { out } => generate_man(&out).map(|()| ExitCode::SUCCESS),
        XtaskCmd::CiTiming(args) => Ok(ExitCode::from(ci_timing::execute(&args))),
        XtaskCmd::TestRuntime { action } => Ok(ExitCode::from(test_runtime::execute(action))),
    }
}

fn generate_man(out: &Path) -> Result<()> {
    let cmd = <bzr::cli::Cli as CommandFactory>::command();
    let summary = manpages::generate(cmd, out)?;
    eprintln!(
        "wrote {}, unchanged {}, removed {} manpages in {}",
        summary.written,
        summary.unchanged,
        summary.removed,
        out.display()
    );
    for (name, reason) in &summary.kept {
        eprintln!("kept stale {name}: {reason}; no longer tracked");
    }
    Ok(())
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
