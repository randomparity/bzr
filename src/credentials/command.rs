//! A bounded, invocation-local credential command.
mod pipe;

use std::fmt;
use std::io;
#[cfg(windows)]
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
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

struct RunningChild(Child);

impl RunningChild {
    fn terminate(&mut self) -> io::Result<()> {
        if self.0.try_wait()?.is_none() {
            self.0.kill()?;
            self.0.wait()?;
        }
        Ok(())
    }
}

impl Drop for RunningChild {
    fn drop(&mut self) {
        // Cancellation has no result channel. Normal error exits report cleanup failures.
        let _ = self.terminate();
    }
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
    let child = Command::new(path)
        .args(args)
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("start program: {error}; verify its installation"))?;
    let mut child = RunningChild(child);
    let stdout = child
        .0
        .stdout
        .take()
        .ok_or("capture helper stdout: missing pipe")?;
    let collected = collect(&mut child.0, stdout, start, timeout).await;
    if let Err(error) = child.terminate() {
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

async fn collect(
    child: &mut Child,
    mut stdout: ChildStdout,
    start: Instant,
    timeout: Duration,
) -> std::result::Result<Vec<u8>, String> {
    pipe::prepare(&stdout).map_err(|error| format!("prepare stdout: {error}"))?;
    let mut bytes = Vec::new();
    let mut buffer = [0; 1024];
    let mut eof = false;
    loop {
        let status = child
            .try_wait()
            .map_err(|error| format!("wait for helper: {error}"))?;
        if start.elapsed() >= timeout {
            let observed = observed_status(status);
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
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
