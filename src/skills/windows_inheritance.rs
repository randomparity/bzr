//! Restore destination DACL inheritance on a confirmed skill installation.

use std::fs;
use std::io;
use std::os::windows::{ffi::OsStrExt as _, fs::MetadataExt as _};
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::Security::Authorization::{SetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{
    InitializeAcl, ACL, ACL_REVISION, DACL_SECURITY_INFORMATION,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

// Win32 requires DWORD alignment even though the ACL header contains only bytes and WORDs.
#[repr(C, align(4))]
struct EmptyAcl(ACL);

pub(super) fn apply(target: &Path) -> io::Result<()> {
    // Windows can propagate a directory DACL while setting it. Check the entire
    // installed tree before the first write under the single-writer contract.
    let mut entries = vec![target.to_path_buf()];
    let mut index = 0;
    while index < entries.len() {
        let path = &entries[index];
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "cannot reset inheritance across reparse point '{}'",
                    path.display()
                ),
            ));
        }
        if index == 0 {
            if !metadata.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::NotADirectory,
                    format!("expected installed directory '{}'", target.display()),
                ));
            }
            // read_dir will build all child paths from this verbatim Windows path.
            entries[0] = fs::canonicalize(target)?;
        }
        if metadata.is_dir() {
            for child in fs::read_dir(&entries[index])? {
                entries.push(child?.path());
            }
        }
        index += 1;
    }

    let mut empty = EmptyAcl(ACL::default());
    let header_size = u32::try_from(size_of::<ACL>()).map_err(io::Error::other)?;
    // SAFETY: empty.0 is writable, DWORD-aligned storage for an ACL with zero ACEs.
    let initialized = unsafe { InitializeAcl(&raw mut empty.0, header_size, ACL_REVISION) };
    if initialized == 0 {
        return Err(io::Error::last_os_error());
    }
    for path in entries {
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: wide and the empty (non-null) ACL live through this DACL-only call.
        let status = unsafe {
            SetNamedSecurityInfoW(
                wide.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | UNPROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &raw const empty.0,
                null(),
            )
        };
        if status != ERROR_SUCCESS {
            let error = io::Error::from_raw_os_error(status.cast_signed());
            return Err(io::Error::new(
                error.kind(),
                format!("reset inheritance on '{}': {error}", path.display()),
            ));
        }
    }
    Ok(())
}
