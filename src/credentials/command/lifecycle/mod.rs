//! Invocation ownership, released only after collection has finished.
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

use std::io;
use std::process::{Child, Command, ExitStatus};
use std::time::Duration;

pub(super) struct RunningChild {
    pub(super) child: Child,
    containment: platform::Containment,
    armed: bool,
}

impl RunningChild {
    pub(super) fn spawn(command: &mut Command) -> io::Result<Self> {
        let (child, containment) = platform::spawn(command)?;
        Ok(Self {
            child,
            containment,
            armed: true,
        })
    }

    pub(super) fn status(&mut self) -> io::Result<Option<ExitStatus>> {
        #[cfg(unix)]
        {
            self.containment.status()
        }
        #[cfg(windows)]
        {
            self.child.try_wait()
        }
    }

    /// Propagates a helper stop to the invoking job; returns the time spent suspended.
    pub(super) fn follow_stop(&self) -> io::Result<Duration> {
        #[cfg(unix)]
        {
            self.containment.follow_stop()
        }
        #[cfg(windows)]
        {
            Ok(Duration::ZERO)
        }
    }

    pub(super) fn finish(&mut self, terminate_group: bool) -> io::Result<()> {
        if !self.armed {
            return Ok(());
        }
        // Never signal containment after reaping: its Unix identity could be reused.
        self.armed = false;
        let group = if terminate_group {
            self.containment.terminate()
        } else {
            Ok(())
        };
        #[cfg(unix)]
        let terminal = self.containment.restore();
        #[cfg(windows)]
        let terminal = Ok(());
        let child = terminate_direct(&mut self.child);
        group.and(terminal).and(child)
    }
}

fn terminate_direct(child: &mut Child) -> io::Result<()> {
    if child.try_wait()?.is_none() {
        child.kill()?;
        child.wait()?;
    }
    Ok(())
}

impl Drop for RunningChild {
    fn drop(&mut self) {
        if let Err(error) = self.finish(true) {
            // Cancellation has no return channel; diagnostics contain no helper output.
            tracing::warn!(%error, "credential helper cleanup failed");
        }
    }
}
