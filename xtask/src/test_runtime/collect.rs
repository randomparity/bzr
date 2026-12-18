#[cfg(test)]
#[path = "collect_tests.rs"]
mod tests;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::{ensure, Context as _, Result};

use super::parse::{artifacts, doctests, inventory, Inventory};
use super::record::{median, Counts, Run, Target};

#[derive(Clone)]
pub struct Invocation {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: BTreeMap<OsString, OsString>,
    pub merge_stderr: bool,
}

pub struct ProcessResult {
    pub success: bool,
    pub text: String,
    pub seconds: f64,
}

pub trait Runner {
    fn run(&mut self, invocation: Invocation) -> Result<ProcessResult>;
}

pub struct NativeRunner;

impl Runner for NativeRunner {
    fn run(&mut self, invocation: Invocation) -> Result<ProcessResult> {
        let mut output = tempfile::tempfile().context("create child output capture")?;
        let errors = tempfile::tempfile().context("create child error capture")?;
        let mut command = Command::new(invocation.program);
        command
            .args(invocation.args)
            .current_dir(invocation.cwd)
            .envs(invocation.env)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?);
        if invocation.merge_stderr {
            command.stderr(output.try_clone()?);
        } else {
            command.stderr(errors);
        }
        let started = Instant::now();
        let status = command
            .status()
            .context("start/wait for child; check tool availability")?;
        let seconds = started.elapsed().as_secs_f64();
        output.seek(SeekFrom::Start(0))?;
        let mut text = String::new();
        output
            .read_to_string(&mut text)
            .context("read child UTF-8 output")?;
        Ok(ProcessResult {
            success: status.success(),
            text,
            seconds,
        })
    }
}

pub fn cargo_call(root: &Path, args: &[&str]) -> Invocation {
    Invocation {
        program: "cargo".into(),
        args: args.iter().map(OsString::from).collect(),
        cwd: root.to_path_buf(),
        env: BTreeMap::from([("CARGO_TERM_COLOR".into(), "never".into())]),
        merge_stderr: false,
    }
}

pub fn measure(runner: &mut impl Runner, run: &mut Run, root: &Path) -> Result<()> {
    let metadata = runner
        .run(cargo_call(
            root,
            &[
                "metadata",
                "--locked",
                "--offline",
                "--no-deps",
                "--format-version",
                "1",
            ],
        ))
        .context("workspace metadata")?;
    ensure!(
        metadata.success,
        "workspace metadata failed; check cached dependencies"
    );
    let mut inventory = inventory(&metadata.text)?;
    let build = runner
        .run(cargo_call(
            &inventory.root,
            &[
                "test",
                "--locked",
                "--offline",
                "--workspace",
                "--features",
                "test-helpers",
                "--no-run",
                "--message-format=json",
            ],
        ))
        .context("build phase")?;
    run.build_seconds = Some(build.seconds);
    ensure!(
        build.success,
        "build phase failed; run the workspace build to diagnose"
    );
    artifacts(&build.text, &mut inventory).context("build artifact inventory")?;
    for executable in &inventory.targets {
        let path = executable
            .path
            .as_ref()
            .context("missing executable after build validation")?;
        let mut invocation = Invocation {
            program: path.as_os_str().to_owned(),
            args: ["--quiet", "--color", "never", "--test-threads"]
                .into_iter()
                .map(OsString::from)
                .chain(std::iter::once(run.context.threads.to_string().into()))
                .collect(),
            cwd: executable.cwd.clone(),
            env: BTreeMap::new(),
            merge_stderr: false,
        };
        invocation.env.insert(
            "CARGO_MANIFEST_DIR".into(),
            executable.cwd.as_os_str().to_owned(),
        );
        if let Some(binaries) = inventory.binaries.get(&executable.package) {
            for (name, path) in binaries {
                invocation
                    .env
                    .insert(name.into(), path.as_os_str().to_owned());
            }
        }
        let (counts, seconds) = execute_repeats(runner, &invocation, run.context.runs)
            .with_context(|| format!("execution {}", executable.id))?;
        run.targets.push(Target {
            id: executable.id.clone(),
            counts,
            median_seconds: median(&seconds),
            seconds,
        });
    }
    check_doctests(runner, run, &inventory)
}

fn check_doctests(runner: &mut impl Runner, run: &mut Run, inventory: &Inventory) -> Result<()> {
    let mut invocation = cargo_call(
        &inventory.root,
        &[
            "test",
            "--locked",
            "--offline",
            "--workspace",
            "--features",
            "test-helpers",
            "--doc",
            "--",
            "--quiet",
            "--color",
            "never",
        ],
    );
    invocation.merge_stderr = true;
    let docs = runner.run(invocation).context("doctest coverage phase")?;
    run.doctest_check_seconds = Some(docs.seconds);
    ensure!(
        docs.success,
        "doctest coverage failed; run workspace doctests to diagnose"
    );
    run.doctests = doctests(&docs.text, inventory).context("doctest coverage parsing")?;
    Ok(())
}

fn execute_repeats(
    runner: &mut impl Runner,
    invocation: &Invocation,
    runs: usize,
) -> Result<(Counts, Vec<f64>)> {
    let mut counts = None;
    let mut seconds = Vec::new();
    for index in 0..=runs {
        let output = runner.run(invocation.clone())?;
        ensure!(
            output.success,
            "test process failed at repetition {index}; fix failing target"
        );
        let current = super::parse::summary(&output.text)?;
        if let Some(previous) = &counts {
            ensure!(
                previous == &current,
                "test counts changed across repetitions"
            );
        } else {
            counts = Some(current);
        }
        if index > 0 {
            seconds.push(output.seconds);
        }
    }
    Ok((counts.context("no warmup result")?, seconds))
}
