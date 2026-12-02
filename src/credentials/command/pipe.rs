use std::io::{self, Read};
use std::process::ChildStdout;

#[cfg(unix)]
pub(super) fn prepare(stdout: &ChildStdout) -> io::Result<()> {
    use rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};
    Ok(fcntl_setfl(
        stdout,
        fcntl_getfl(stdout)? | OFlags::NONBLOCK,
    )?)
}

#[cfg(windows)]
pub(super) fn prepare(_: &ChildStdout) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
pub(super) fn read_available(stdout: &mut ChildStdout, buffer: &mut [u8]) -> io::Result<usize> {
    stdout.read(buffer)
}

#[cfg(windows)]
pub(super) fn read_available(stdout: &mut ChildStdout, buffer: &mut [u8]) -> io::Result<usize> {
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_BROKEN_PIPE;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;

    let mut available = 0;
    // SAFETY: stdout owns a live read handle and available is a writable DWORD.
    let ok = unsafe {
        PeekNamedPipe(
            stdout.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            &raw mut available,
            null_mut(),
        )
    };
    if ok == 0 {
        let error = io::Error::last_os_error();
        if error
            .raw_os_error()
            .and_then(|value| u32::try_from(value).ok())
            == Some(ERROR_BROKEN_PIPE)
        {
            return Ok(0);
        }
        return Err(error);
    }
    if available == 0 {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    // This is the sole reader, so the observed bytes remain available until read.
    let count = buffer.len().min(available as usize);
    stdout.read(&mut buffer[..count])
}
