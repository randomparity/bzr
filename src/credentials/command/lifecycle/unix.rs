use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

use rustix::fs::{fstat, FileType};
use rustix::process::{self, Pid, Signal, WaitId, WaitIdOptions};
use rustix::termios::{tcgetpgrp, tcsetpgrp};

pub(super) struct Containment {
    group: Pid,
    terminal: Option<Terminal>,
}

struct Terminal {
    file: File,
    original: Pid,
}

impl Terminal {
    fn capture() -> io::Result<Option<Self>> {
        let input = io::stdin();
        let output = io::stdout();
        let error = io::stderr();
        for fd in [input.as_fd(), output.as_fd(), error.as_fd()] {
            match tcgetpgrp(fd) {
                Ok(original) => {
                    return Ok(Self::owned_foreground(
                        File::from(rustix::io::fcntl_dupfd_cloexec(fd, 0)?),
                        original,
                    ));
                }
                // macOS reports an AF_UNIX socket with EOPNOTSUPP rather than ENOTTY.
                Err(rustix::io::Errno::NOTTY | rustix::io::Errno::OPNOTSUPP) => {}
                // A socket is never a terminal; macOS reports other families with other
                // errnos, such as ENXIO for AF_INET.
                Err(_) if is_socket(fd) => {}
                Err(error) => return Err(error.into()),
            }
        }
        // Helpers may open /dev/tty even with redirected standard streams. If that
        // device is unavailable to this invocation, there is no accessible tty to hand off.
        let file = match OpenOptions::new().read(true).write(true).open("/dev/tty") {
            Ok(file) => file,
            Err(error)
                if [
                    rustix::io::Errno::NXIO,
                    rustix::io::Errno::NODEV,
                    rustix::io::Errno::NOTTY,
                    rustix::io::Errno::ACCESS,
                    rustix::io::Errno::PERM,
                ]
                .iter()
                .any(|errno| Some(errno.raw_os_error()) == error.raw_os_error()) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let original = tcgetpgrp(&file)?;
        Ok(Self::owned_foreground(file, original))
    }

    fn owned_foreground(file: File, original: Pid) -> Option<Self> {
        if original != process::getpgrp() {
            return None;
        }
        Some(Self { file, original })
    }

    fn restore(&self, helper_group: Option<Pid>) -> io::Result<()> {
        match tcgetpgrp(&self.file) {
            Ok(owner) if Some(owner) == helper_group => {}
            // A failed exec has already reaped the group leader before spawn returns.
            Ok(owner)
                if helper_group.is_none()
                    && process::test_kill_process_group(owner) == Err(rustix::io::Errno::SRCH) => {}
            // Some terminals report no foreground group once the last member exits.
            Err(rustix::io::Errno::OPNOTSUPP) => {}
            Ok(_) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
        transfer_foreground(&self.file, self.original)
    }
}

fn is_socket(fd: BorrowedFd<'_>) -> bool {
    fstat(fd).is_ok_and(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::Socket)
}

fn require_waitable_child() -> io::Result<()> {
    // SAFETY: zero is valid initial storage for this C struct, including reserved fields.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: a null new action queries the disposition; the output remains valid for the call.
    if unsafe { libc::sigaction(libc::SIGCHLD, std::ptr::null(), &raw mut action) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if action.sa_sigaction == libc::SIG_IGN || action.sa_flags & libc::SA_NOCLDWAIT != 0 {
        return Err(io::Error::other(concat!(
            "credential helper requires a waitable child. Launch bzr with SIGCHLD set to its ",
            "default or a non-reaping handler, and disable SA_NOCLDWAIT.",
        )));
    }
    Ok(())
}

pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Containment)> {
    require_waitable_child()?;
    let terminal = Terminal::capture()?;
    let original = process::getpgrp();
    let foreground = terminal
        .as_ref()
        .map(|tty| tty.file.try_clone())
        .transpose()?;
    // SAFETY: the closure uses only async-signal-safe process/terminal/signal syscalls.
    // The captured descriptor is owned and remains open throughout spawn.
    unsafe {
        command.pre_exec(move || {
            process::setpgid(None, None)?;
            if let Some(file) = &foreground {
                if tcgetpgrp(file)? == original {
                    transfer_foreground(file, process::getpid())?;
                }
            }
            Ok(())
        });
    }
    match command.spawn() {
        Ok(child) => {
            let group = Pid::from_child(&child);
            Ok((child, Containment { group, terminal }))
        }
        Err(error) => {
            // exec can fail after pre_exec transferred the terminal; no Child is returned.
            if let Some(terminal) = terminal {
                terminal.restore(None)?;
            }
            Err(error)
        }
    }
}

impl Containment {
    pub(super) fn status(&self) -> io::Result<Option<ExitStatus>> {
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        let status = process::waitid(WaitId::Pid(self.group), options)?;
        Ok(status.map(|status| {
            let raw = status.exit_status().map_or_else(
                || status.terminating_signal().unwrap_or(0) | if status.dumped() { 128 } else { 0 },
                |code| code << 8,
            );
            ExitStatus::from_raw(raw)
        }))
    }

    /// Suspends the invoking job while the helper is stopped, then resumes the helper.
    ///
    /// Returns how long this process stayed suspended, so the caller can exclude it
    /// from the helper deadline.
    pub(super) fn follow_stop(&self) -> io::Result<Duration> {
        let Some(terminal) = &self.terminal else {
            return Ok(Duration::ZERO);
        };
        let options = WaitIdOptions::STOPPED | WaitIdOptions::NOHANG;
        let stopped = match process::waitid(WaitId::Pid(self.group), options) {
            Ok(Some(stopped)) => stopped,
            // Linux reports ECHILD for an unreaped exited child unless WEXITED is requested;
            // `status` observes that exit.
            Ok(None) | Err(rustix::io::Errno::CHILD) => return Ok(Duration::ZERO),
            Err(error) => return Err(error.into()),
        };
        if tcgetpgrp(&terminal.file)? == self.group {
            transfer_foreground(&terminal.file, terminal.original)?;
        }
        let suspended = Instant::now();
        // Linux stops the caller before kill returns only on the thread-group leader; the
        // current-thread runtime keeps lookup there (`make check-no-spawn`).
        process::kill_current_process_group(job_stop_signal(stopped.stopping_signal()))?;
        let elapsed = suspended.elapsed();
        if tcgetpgrp(&terminal.file)? == terminal.original {
            transfer_foreground(&terminal.file, self.group)?;
        }
        self.signal_group(Signal::CONT)?;
        Ok(elapsed)
    }

    pub(super) fn terminate(&self) -> io::Result<()> {
        self.signal_group(Signal::KILL)
    }

    // The unreaped child still pins our group identity during signaling and inspection.
    fn signal_group(&self, signal: Signal) -> io::Result<()> {
        self.signal_result(process::kill_process_group(self.group, signal))
    }

    #[cfg_attr(
        not(target_os = "macos"),
        expect(
            clippy::unused_self,
            reason = "Only Darwin checks the group identity after EPERM"
        )
    )]
    fn signal_result(&self, result: rustix::io::Result<()>) -> io::Result<()> {
        match result {
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
            #[cfg(target_os = "macos")]
            Err(rustix::io::Errno::PERM) if exited_group(self.group) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn restore(&self) -> io::Result<()> {
        self.terminal
            .as_ref()
            .map_or(Ok(()), |tty| tty.restore(Some(self.group)))
    }
}

#[cfg(target_os = "macos")]
fn exited_group(group: Pid) -> bool {
    group_members(group, &mut [0; 64]).is_some_and(|members| stable_zombies(group, members))
}

#[cfg(target_os = "macos")]
fn stable_zombies(group: Pid, members: &[i32]) -> bool {
    members.iter().all(|pid| zombie(*pid, group))
        && group_members(group, &mut [0; 64]) == Some(members)
}

#[cfg(target_os = "macos")]
fn group_members(group: Pid, buffer: &mut [i32; 64]) -> Option<&[i32]> {
    // Darwin sys/proc_info.h. A full buffer may conceal more members.
    const PROC_PGRP_ONLY: u32 = 2;
    let group = group.as_raw_nonzero().get();
    let size = i32::try_from(std::mem::size_of_val(buffer)).ok()?;
    // SAFETY: buffer holds size writable bytes for the entire call.
    let bytes = unsafe {
        libc::proc_listpids(
            PROC_PGRP_ONLY,
            group.cast_unsigned(),
            buffer.as_mut_ptr().cast(),
            size,
        )
    };
    members(buffer, bytes, group)
}

#[cfg(target_os = "macos")]
fn members(buffer: &[i32], bytes: i32, group: i32) -> Option<&[i32]> {
    let bytes = usize::try_from(bytes).ok()?;
    if bytes >= std::mem::size_of_val(buffer) || bytes % size_of::<i32>() != 0 {
        return None;
    }
    let members = &buffer[..bytes / size_of::<i32>()];
    members.contains(&group).then_some(members)
}

#[cfg(target_os = "macos")]
fn zombie(pid: i32, group: Pid) -> bool {
    let Ok(size) = i32::try_from(size_of::<libc::proc_bsdinfo>()) else {
        return false;
    };
    // SAFETY: proc_bsdinfo holds plain integer fields and size writable bytes.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };

    // A nonzero argument includes unreaped zombies in PROC_PIDTBSDINFO.
    // SAFETY: info is live, aligned and uniquely borrowed for the call.
    let bytes =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 1, (&raw mut info).cast(), size) };
    bytes == size
        && info.pbi_status == libc::SZOMB
        && info.pbi_pid == pid.cast_unsigned()
        && info.pbi_pgid == group.as_raw_nonzero().get().cast_unsigned()
}

/// Terminal-access stops keep their meaning for the shell; any other stop is a suspension.
fn job_stop_signal(helper: Option<i32>) -> Signal {
    match helper {
        Some(libc::SIGTTIN) => Signal::TTIN,
        Some(libc::SIGTTOU) => Signal::TTOU,
        _ => Signal::TSTP,
    }
}

fn transfer_foreground(file: &File, group: Pid) -> io::Result<()> {
    // SAFETY: both signal sets are initialized before use. pthread_sigmask changes
    // only this thread's mask, and the exact previous mask is restored on both paths.
    unsafe {
        let mut blocked = std::mem::zeroed();
        let mut previous = std::mem::zeroed();
        if libc::sigemptyset(&raw mut blocked) != 0
            || libc::sigaddset(&raw mut blocked, libc::SIGTTOU) != 0
        {
            return Err(io::Error::last_os_error());
        }
        let result = libc::pthread_sigmask(libc::SIG_BLOCK, &raw const blocked, &raw mut previous);
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result));
        }
        let transfer = tcsetpgrp(file, group).map_err(io::Error::from);
        let result =
            libc::pthread_sigmask(libc::SIG_SETMASK, &raw const previous, std::ptr::null_mut());
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result));
        }
        transfer
    }
}

#[cfg(test)]
#[path = "unix_tests.rs"]
mod tests;
