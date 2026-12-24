mod collect;
pub mod comparison;
mod parse;
pub mod record;
pub mod report;

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{ensure, Context as _, Result};
use clap::Subcommand;

use comparison::Outcome;
use record::{Context, Run};

#[derive(Subcommand)]
pub enum Action {
    /// Build offline, measure executable targets, and check doctest coverage.
    Collect {
        /// Stable machine/runner label; change it when resources or Cargo config change.
        #[arg(long)]
        context: String,
        /// Fresh JSONL output path.
        #[arg(long)]
        jsonl: PathBuf,
        /// Fresh Markdown output path.
        #[arg(long)]
        markdown: PathBuf,
        /// Earlier JSONL records; read only.
        #[arg(long)]
        history: Option<PathBuf>,
        /// Measured repetitions after one discarded warmup.
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u16).range(1..))]
        runs: u16,
    },
    /// Compare one recorded run against optional earlier JSONL history offline.
    Compare {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        history: Option<PathBuf>,
        #[arg(long)]
        markdown: PathBuf,
    },
}

pub fn execute(action: Action) -> u8 {
    match execute_checked(action) {
        Ok(Outcome::Clean) => 0,
        Ok(Outcome::Warning) => 1,
        Ok(Outcome::Error) => 2,
        Err(error) => {
            eprintln!("test-runtime: {error:#}");
            2
        }
    }
}

fn execute_checked(action: Action) -> Result<Outcome> {
    match action {
        Action::Collect {
            context,
            jsonl,
            markdown,
            history,
            runs,
        } => {
            ensure!(
                !context.trim().is_empty(),
                "empty context; supply a stable runner label"
            );
            let root = collection_root()?;
            let history = load_history(history.as_deref())?;
            let mut record = new_run(&root, context, usize::from(runs))?;
            record::validate_history(&history, record.timestamp_ms)?;
            let mut json = fresh_output(&jsonl)?;
            let mut report = fresh_output(&markdown)?;
            if let Err(error) = collect::measure(&mut collect::NativeRunner, &mut record, &root) {
                record.failure = Some(format!("{error:#}"));
            }
            record.validate()?;
            let summary = comparison::compare(&record, &history)?;
            serde_json::to_writer(&mut json, &record).context("write runtime JSONL")?;
            writeln!(json).context("finish runtime JSONL")?;
            report
                .write_all(report::markdown(&record, &summary).as_bytes())
                .context("write Markdown summary")?;
            Ok(summary.outcome)
        }
        Action::Compare {
            input,
            history,
            markdown,
        } => {
            let current = load_records(&input)?;
            ensure!(
                current.len() == 1,
                "current input must contain exactly one run"
            );
            let history = load_history(history.as_deref())?;
            let summary = comparison::compare(&current[0], &history)?;
            fresh_output(&markdown)?
                .write_all(report::markdown(&current[0], &summary).as_bytes())
                .context("write comparison Markdown")?;
            Ok(summary.outcome)
        }
    }
}

fn collection_root() -> Result<PathBuf> {
    let compiled = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("missing workspace root; rebuild xtask")?
        .canonicalize()
        .context("locate the workspace that built xtask; rebuild xtask")?;
    let invocation = std::env::current_dir()
        .context("read invocation directory")?
        .canonicalize()
        .context("resolve invocation directory")?;
    ensure!(
        invocation == compiled,
        "run collect from the workspace that built this xtask; rebuild xtask for another checkout"
    );
    Ok(compiled)
}

fn load_records(path: &Path) -> Result<Vec<Run>> {
    let text =
        std::fs::read_to_string(path).context("read runtime input; supply readable UTF-8 JSONL")?;
    record::read_jsonl(&text)
}

fn load_history(path: Option<&Path>) -> Result<Vec<Run>> {
    path.map(load_records)
        .transpose()
        .map(Option::unwrap_or_default)
}

pub fn fresh_output(path: &Path) -> Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .context("create fresh runtime output; choose an absent path in an existing directory")
}

fn new_run(root: &Path, label: String, runs: usize) -> Result<Run> {
    let context = Context {
        label,
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        rustc: tool_output("rustc", &["--version"])?,
        cargo: tool_output("cargo", &["--version"])?,
        threads: std::thread::available_parallelism()
            .context("detect test thread count")?
            .get(),
        runs,
        policy: "debug-default-test-helpers-warmup1-v1".into(),
        steering_sha256: steering_hash(),
    };
    Ok(Run {
        schema_version: 1,
        timestamp_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_millis()
            .try_into()
            .context("timestamp overflow")?,
        commit: checkout_commit(root)?,
        context,
        build_seconds: None,
        doctest_check_seconds: None,
        targets: Vec::new(),
        doctests: Vec::new(),
        failure: None,
    })
}

fn checkout_commit(root: &Path) -> Result<String> {
    // Match build.rs: let Git discover this checkout and enforce its ownership policy.
    let mut git = Command::new("git");
    for key in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_WORK_TREE",
        "GIT_IMPLICIT_WORK_TREE",
        "GIT_CEILING_DIRECTORIES",
        "GIT_DISCOVERY_ACROSS_FILESYSTEM",
        "GIT_NAMESPACE",
        "GIT_REFERENCE_BACKEND",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_QUARANTINE_PATH",
        "GIT_REPLACE_REF_BASE",
        "GIT_NO_REPLACE_OBJECTS",
        "GIT_SHALLOW_FILE",
        "GIT_GRAFT_FILE",
    ] {
        git.env_remove(key);
    }
    let output = git
        .current_dir(root)
        .args([
            "rev-parse",
            "--is-inside-work-tree",
            "--show-prefix",
            "HEAD",
        ])
        .output()
        .context("invoke Git checkout identity")?;
    ensure!(
        output.status.success(),
        "Git checkout identity failed; check checkout access and ownership"
    );
    let text = String::from_utf8(output.stdout).context("Git identity is not UTF-8")?;
    let commit = text
        .strip_prefix("true\n\n")
        .or_else(|| text.strip_prefix("true\r\n\r\n"))
        .context("Git did not discover the workspace root; check checkout configuration")?
        .trim();
    ensure!(
        !commit.is_empty() && commit.lines().count() == 1,
        "invalid Git revision; check checkout configuration"
    );
    Ok(commit.into())
}

fn tool_output(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("invoke {program}"))?;
    ensure!(
        output.status.success(),
        "{program} metadata failed; check tool installation"
    );
    Ok(String::from_utf8(output.stdout)
        .context("tool metadata is not UTF-8")?
        .trim()
        .into())
}

fn steering_hash() -> String {
    let mut bytes = Vec::new();
    for name in [
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "RUSTDOCFLAGS",
        "CARGO_BUILD_TARGET",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
    ] {
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        if let Some(value) = std::env::var_os(name) {
            bytes.push(1);
            bytes.extend_from_slice(value.as_encoded_bytes());
        } else {
            bytes.push(0);
        }
        bytes.push(0);
    }
    crate::manifest::sha256_hex(&bytes)
}

#[cfg(test)]
mod test_helpers;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
