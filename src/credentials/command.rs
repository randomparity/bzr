//! A bounded, invocation-local credential command.
mod lifecycle;
mod pipe;
use lifecycle::RunningChild;

use std::fmt;
use std::io;
#[cfg(windows)]
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

use crate::error::{BzrError, Result};

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_BYTES: usize = 16 * 1024;

#[derive(Default)]
pub(crate) struct CommandCache(Mutex<Attempt>);

impl fmt::Debug for CommandCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CommandCache")
    }
}

#[derive(Default)]
enum Attempt {
    #[default]
    Fresh,
    Started,
    Finished {
        name: String,
        url: String,
        argv: Vec<String>,
        result: std::result::Result<String, String>,
    },
}

impl CommandCache {
    pub(super) async fn resolve(&self, name: &str, url: &str, argv: &[String]) -> Result<String> {
        let mut attempt = self.0.lock().await;
        match &*attempt {
            Attempt::Finished {
                name: previous,
                url: origin,
                argv: args,
                result,
            } if previous == name && origin == url && args == argv => {
                return result.clone().map_err(BzrError::config);
            }
            Attempt::Started | Attempt::Finished { .. } => {
                return Err(BzrError::config(
                    "credential command already attempted for this invocation; retry the command",
                ));
            }
            Attempt::Fresh => {}
        }
        *attempt = Attempt::Started;
        let result = run(argv, TIMEOUT).await.map_err(|reason| {
            format!(
                "server {name:?} credential helper {:?}: {reason}",
                argv.first().map_or("", String::as_str)
            )
        });
        *attempt = Attempt::Finished {
            name: name.into(),
            url: url.into(),
            argv: argv.to_owned(),
            result: result.clone(),
        };
        result.map_err(BzrError::config)
    }
}

#[cfg(windows)]
fn executable(program: &str) -> io::Result<PathBuf> {
    use std::ffi::OsStr;
    let program = Path::new(program);
    let program = match program.extension() {
        None => program.with_extension("exe"),
        Some(ext) if ext.eq_ignore_ascii_case(OsStr::new("exe")) => program.to_path_buf(),
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "use a native .exe helper",
            ))
        }
    };
    if program.is_absolute() {
        return Ok(program);
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&program))
        .find(|path| path.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "install the helper on PATH or use its absolute .exe path",
            )
        })
}

async fn run(argv: &[String], timeout: Duration) -> std::result::Result<String, String> {
    let (program, args) = argv
        .split_first()
        .ok_or("configure a nonempty helper argv")?;
    let start = Instant::now();
    #[cfg(not(windows))]
    let path = program;
    #[cfg(windows)]
    let path = executable(program).map_err(|error| format!("locate program: {error}"))?;
    let mut command = Command::new(path);
    command
        .args(args)
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .stdout(Stdio::piped());
    let mut child = RunningChild::spawn(&mut command)
        .map_err(|error| format!("start program: {error}; verify its installation"))?;
    let stdout = child
        .child
        .stdout
        .take()
        .ok_or("capture helper stdout: missing pipe")?;
    let collected = collect(&mut child, stdout, start, timeout).await;
    if let Err(error) = child.finish(false) {
        return Err(format!("terminate or reap helper: {error}"));
    }
    decode(&collected?).map_err(|reason| format!("helper exited successfully (status 0): {reason}"))
}

fn decode(bytes: &[u8]) -> std::result::Result<String, String> {
    let value = std::str::from_utf8(bytes).map_err(|_| "output is not UTF-8; print one API key")?;
    let value = value
        .strip_suffix("\r\n")
        .or_else(|| value.strip_suffix('\n'))
        .unwrap_or(value);
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err("print one nonempty API key without control characters".into());
    }
    Ok(value.into())
}

fn observed_status(status: Option<ExitStatus>) -> String {
    status.map_or_else(String::new, |exit| format!(" ({exit})"))
}

#[derive(Default)]
struct PollDelay {
    output_len: usize,
    millis: u64,
}

impl PollDelay {
    fn next(&mut self, output_len: usize) -> Duration {
        self.millis = if self.output_len == output_len {
            (self.millis * 2).clamp(1, 10)
        } else {
            1
        };
        self.output_len = output_len;
        Duration::from_millis(self.millis)
    }
}

async fn collect(
    child: &mut RunningChild,
    mut stdout: ChildStdout,
    start: Instant,
    timeout: Duration,
) -> std::result::Result<Vec<u8>, String> {
    pipe::prepare(&stdout).map_err(|error| format!("prepare stdout: {error}"))?;
    let mut bytes = Vec::new();
    let mut buffer = [0; 1024];
    let mut eof = false;
    let mut suspended = Duration::ZERO;
    let mut delay = PollDelay::default();
    loop {
        match child.follow_stop() {
            Ok(elapsed) => suspended += elapsed,
            Err(error) => {
                child
                    .finish(true)
                    .map_err(|error| format!("terminate or reap helper: {error}"))?;
                return Err(format!("follow helper suspension: {error}"));
            }
        }
        let status = child
            .status()
            .map_err(|error| format!("wait for helper: {error}"))?;
        if start.elapsed().saturating_sub(suspended) >= timeout {
            let observed = observed_status(status);
            child
                .finish(true)
                .map_err(|error| format!("terminate or reap helper: {error}"))?;
            return Err(format!(
                "timed out after {timeout:?}{observed}; unlock or check the helper"
            ));
        }
        if let Some(failed) = status.filter(|value| !value.success()) {
            return Err(format!("helper returned {failed}; check its configuration"));
        }
        if !eof {
            match pipe::read_available(&mut stdout, &mut buffer) {
                Ok(0) => eof = true,
                Ok(count) => {
                    if bytes.len() + count > MAX_BYTES {
                        let observed = observed_status(status);
                        return Err(format!(
                            "output exceeds {MAX_BYTES} bytes{observed}; print one API key"
                        ));
                    }
                    bytes.extend_from_slice(&buffer[..count]);
                    continue;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    return Err(format!("read stdout: {error}{}", observed_status(status)))
                }
            }
        }
        if eof && status.is_some_and(|exit: ExitStatus| exit.success()) {
            return Ok(bytes);
        }
        tokio::time::sleep(delay.next(bytes.len())).await;
    }
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
