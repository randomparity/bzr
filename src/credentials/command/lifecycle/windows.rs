use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::ptr::null;

use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    GetProcessIdOfThread, OpenThread, ResumeThread, CREATE_SUSPENDED,
    THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};

pub(super) struct Containment(OwnedHandle);

pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Containment)> {
    spawn_with_setup(command, Containment::attach_and_resume)
}

fn spawn_with_setup(
    command: &mut Command,
    setup: impl FnOnce(&Containment, &Child) -> io::Result<()>,
) -> io::Result<(Child, Containment)> {
    // SAFETY: null security attributes make this unnamed job handle non-inheritable.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateJobObjectW returned a new, valid handle owned here.
    let containment = Containment(unsafe { OwnedHandle::from_raw_handle(job) });
    let mut child = command.creation_flags(CREATE_SUSPENDED).spawn()?;
    if let Err(error) = setup(&containment, &child) {
        // Assignment/resumption failed: the suspended child must never escape cleanup.
        let group = containment.terminate();
        let direct = super::terminate_direct(&mut child);
        group.and(direct).map_err(|cleanup| {
            io::Error::other(format!(
                "contain helper: {error}; clean up suspended helper: {cleanup}"
            ))
        })?;
        return Err(error);
    }
    Ok((child, containment))
}

impl Containment {
    fn attach_and_resume(&self, child: &Child) -> io::Result<()> {
        self.assign(child)?;
        let thread = primary_thread(child.id())?;
        // SAFETY: the handle was checked against the still-owned suspended child.
        let previous = unsafe { ResumeThread(thread.as_raw_handle()) };
        if previous == u32::MAX {
            return Err(io::Error::last_os_error());
        }
        if previous != 1 {
            return Err(io::Error::other(
                "helper primary thread had an unexpected suspend count",
            ));
        }
        Ok(())
    }

    fn assign(&self, child: &Child) -> io::Result<()> {
        // SAFETY: both handles are live and owned throughout assignment.
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn terminate(&self) -> io::Result<()> {
        // SAFETY: this job handle is owned and contains only invocation descendants.
        if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

fn primary_thread(child_id: u32) -> io::Result<OwnedHandle> {
    // SAFETY: snapshot flags require no pointers; INVALID_HANDLE_VALUE is checked.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: snapshot is a new valid handle, closed once when this owner drops.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = THREADENTRY32 {
        dwSize: u32::try_from(std::mem::size_of::<THREADENTRY32>())
            .map_err(|_| io::Error::other("thread entry size overflow"))?,
        ..Default::default()
    };
    let mut selected = None;
    // SAFETY: entry is correctly sized writable storage and snapshot remains live.
    let mut found = unsafe { Thread32First(snapshot.as_raw_handle(), &raw mut entry) };
    while found != 0 {
        if entry.th32OwnerProcessID == child_id {
            if selected.is_some() {
                return Err(io::Error::other(
                    "ambiguous suspended helper primary thread",
                ));
            }
            selected = Some(open_verified_thread(entry.th32ThreadID, child_id)?);
        }
        entry.dwSize = u32::try_from(std::mem::size_of::<THREADENTRY32>())
            .map_err(|_| io::Error::other("thread entry size overflow"))?;
        // SAFETY: entry and snapshot remain valid throughout enumeration.
        found = unsafe { Thread32Next(snapshot.as_raw_handle(), &raw mut entry) };
    }
    let error = io::Error::last_os_error();
    if error
        .raw_os_error()
        .and_then(|code| u32::try_from(code).ok())
        != Some(ERROR_NO_MORE_FILES)
    {
        return Err(error);
    }
    selected.ok_or_else(|| io::Error::other("cannot find suspended helper primary thread"))
}

fn open_verified_thread(thread_id: u32, child_id: u32) -> io::Result<OwnedHandle> {
    // SAFETY: no pointers; request only query and resume access, without inheritance.
    let thread = unsafe {
        OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
            0,
            thread_id,
        )
    };
    if thread.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: OpenThread returned a new valid handle owned by this function.
    let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
    // SAFETY: querying the held handle prevents a recycled thread ID from being resumed.
    let owner = unsafe { GetProcessIdOfThread(thread.as_raw_handle()) };
    if owner == 0 {
        return Err(io::Error::last_os_error());
    }
    if owner != child_id {
        return Err(io::Error::other("helper thread owner changed"));
    }
    Ok(thread)
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
