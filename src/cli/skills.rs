//! Command-line arguments for listing and installing bzr's bundled agent skills.

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;

/// A supported agent layout selected by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
#[value(rename_all = "lower")]
pub(crate) enum AgentTarget {
    Standard,
    Bob,
    Codex,
    Claude,
    All,
}

/// Arguments for `skills install`.
#[derive(Debug, Args)]
pub(crate) struct InstallArgs {
    /// Agent layout to receive every bundled bzr skill.
    #[arg(long, value_enum)]
    pub agent: AgentTarget,

    /// Install into the selected agent's global skill directory.
    #[arg(long, conflicts_with = "project")]
    pub global: bool,

    /// Install below this existing project directory.
    #[arg(long, value_name = "PATH", conflicts_with = "global")]
    pub project: Option<PathBuf>,
}

#[derive(Debug, Default, Args)]
pub(crate) struct SkillsListArgs {
    /// Inspect this agent layout; requires one explicit scope.
    #[arg(long, value_enum, requires = "list_scope")]
    pub agent: Option<AgentTarget>,
    /// Inspect global installations without creating directories.
    #[arg(
        long,
        requires = "agent",
        conflicts_with = "project",
        group = "list_scope"
    )]
    pub global: bool,
    /// Inspect installations below this project; the path itself may be a link.
    #[arg(
        long,
        value_name = "PATH",
        requires = "agent",
        conflicts_with = "global",
        group = "list_scope"
    )]
    pub project: Option<PathBuf>,
}

/// Manage bzr's bundled coding-agent skills.
#[derive(Debug, Subcommand)]
pub(crate) enum SkillsAction {
    /// List bundled skills, optionally inspecting installed content without writes.
    ///
    /// Unscoped listing works offline without resolving installation roots.
    /// Inspection requires --agent and exactly one of --global or --project PATH.
    /// It reports installed, outdated, missing or foreign from actual content.
    /// The home or project path may be a link. Links and reparse points below it
    /// are never followed. Inspection never writes or locks; concurrent changes
    /// can yield a mixed observation.
    ///
    /// Examples:
    ///
    ///   bzr skills list
    ///   bzr --json skills list
    ///   bzr --output ndjson skills list
    ///   bzr skills list --agent all --project .
    #[command(verbatim_doc_comment)]
    List(SkillsListArgs),

    /// Install every bundled bzr skill for one agent layout.
    ///
    /// Select the agent with `--agent` and one scope with `--global` or
    /// `--project <PATH>`. `--project .` uses the current directory. Omitting
    /// scope is accepted by the parser so execution can offer terminal-aware,
    /// copyable guidance without reading stdin.
    ///
    /// Examples:
    ///
    ///   bzr skills install --agent codex --global
    ///   bzr skills install --agent all --project .
    ///   bzr skills install --agent all --project . --dry-run
    ///
    /// `--dry-run` reports the planned action for each destination and skill
    /// (create, replace or refuse) and what it cannot verify, without a write or
    /// a lock. When the install would refuse a target, the report is still
    /// printed and the exit code is that of the first refusal (10, or 6 for an
    /// I/O error).
    /// `replace` discards local edits; `skills list` shows which copies differ.
    ///
    /// The install payload is embedded in the running binary, so this command
    /// works offline and never contacts a Bugzilla server.
    #[command(verbatim_doc_comment)]
    Install(InstallArgs),
}
