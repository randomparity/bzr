//! Build helpers for the `bzr` workspace.
//!
//! Currently exposes a single `man` subcommand that generates roff manpages
//! for `bzr` and all of its subcommands by introspecting the clap-derive CLI
//! tree at `bzr::cli::Cli`.
//!
//! Run via `cargo run -p xtask -- man [--out DIR]`. Regeneration reconciles
//! against the output directory's `.bzr-manpages-v1` record; see
//! `docs/dev/manpages.md`.

mod manifest;
mod manpages;

use std::path::{Path, PathBuf};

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
    /// Generate roff manpages for `bzr` and all subcommands.
    Man {
        /// Output directory; created if missing. Defaults to `man/man1` at the
        /// workspace root so packagers can consume a stable path.
        #[arg(long, default_value = "man/man1")]
        out: PathBuf,
    },
}

fn main() -> Result<()> {
    let xtask = Xtask::parse();
    match xtask.cmd {
        XtaskCmd::Man { out } => generate_man(&out),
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
