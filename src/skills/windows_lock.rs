//! Detach a Windows PID marker while its advisory lock still identifies this generation.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::AsRawHandle as _;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    FileIdInfo, GetFileInformationByHandleEx, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO,
    FILE_READ_ATTRIBUTES,
};

use super::windows_workspace;

fn identity(file: &File) -> io::Result<(u64, [u8; 16])> {
    let mut info = FILE_ID_INFO::default();
    // SAFETY: the file is open and info is a writable FILE_ID_INFO of the requested size.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&raw mut info).cast(),
            u32::try_from(size_of::<FILE_ID_INFO>()).map_err(io::Error::other)?,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((info.VolumeSerialNumber, info.FileId.Identifier))
}

pub(super) fn detach(lock: &Path, held: &File, cleanup: &Path) -> io::Result<()> {
    let marker = lock.join("pid");
    let current = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&marker)?;
    if identity(&current)? != identity(held)? {
        return Err(io::Error::other(format!(
            "destination lock marker '{}' changed; leaving its current owner in place",
            marker.display()
        )));
    }
    windows_workspace::create(cleanup)?;
    if let Err(error) = fs::rename(&marker, cleanup.join("pid")) {
        return match fs::remove_dir(cleanup) {
            Ok(()) => Err(error),
            Err(remove) => Err(io::Error::other(format!(
                "detach '{}': {error}; remove empty '{}': {remove}",
                marker.display(),
                cleanup.display()
            ))),
        };
    }
    // Contenders cannot occupy the canonical name until its empty directory is removed.
    fs::remove_dir(lock).map_err(|error| {
        io::Error::other(format!(
            "remove empty lock '{}': {error}; old marker retained in '{}'",
            lock.display(),
            cleanup.display()
        ))
    })
}
