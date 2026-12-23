use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::mem::{offset_of, size_of, size_of_val};
use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _};
use std::path::{Component, Path, Prefix};
use std::ptr::{null, null_mut};

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    NtOpenFile, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT,
};
use windows_sys::Win32::Foundation::{
    RtlNtStatusToDosError, ERROR_NO_MORE_FILES, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE,
    STATUS_REPARSE_POINT_ENCOUNTERED, STATUS_STOPPED_ON_SYMLINK, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, GetFileInformationByHandleEx,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_GENERIC_READ, FILE_ID_BOTH_DIR_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

pub(super) fn open_root(path: &Path) -> io::Result<File> {
    validate_root(path)?;
    OpenOptions::new()
        .access_mode(FILE_GENERIC_READ)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

pub(super) fn validate_root(path: &Path) -> io::Result<()> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(super::unsafe_entry());
    };
    match prefix.kind() {
        Prefix::Disk(_)
        | Prefix::VerbatimDisk(_)
        | Prefix::UNC(_, _)
        | Prefix::VerbatimUNC(_, _) => Ok(()),
        Prefix::DeviceNS(_) | Prefix::Verbatim(_) => Err(super::unsafe_entry()),
    }
}

pub(super) fn child(parent: &File, name: &OsStr) -> io::Result<File> {
    let mut wide: Vec<u16> = name.encode_wide().collect();
    let length = u16::try_from(wide.len() * 2).map_err(io::Error::other)?;
    if wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "component contains NUL",
        ));
    }
    let name = UNICODE_STRING {
        Length: length,
        MaximumLength: length,
        Buffer: wide.as_mut_ptr(),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: u32::try_from(size_of::<OBJECT_ATTRIBUTES>()).map_err(io::Error::other)?,
        RootDirectory: parent.as_raw_handle(),
        ObjectName: &raw const name,
        Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let mut handle = null_mut();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: one checked component and all pointed-to storage outlive the synchronous call.
    let status = unsafe {
        NtOpenFile(
            &raw mut handle,
            FILE_GENERIC_READ,
            &raw const attributes,
            &raw mut status_block,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
        )
    };
    if status == STATUS_REPARSE_POINT_ENCOUNTERED || status == STATUS_STOPPED_ON_SYMLINK {
        return Err(super::unsafe_entry());
    }
    if status < 0 {
        // SAFETY: status is the returned NTSTATUS, conversion has no pointer arguments.
        return Err(io::Error::from_raw_os_error(
            unsafe { RtlNtStatusToDosError(status) }.cast_signed(),
        ));
    }
    // SAFETY: a successful synchronous NtOpenFile transfers this new handle to File.
    Ok(unsafe { File::from_raw_handle(handle) })
}

pub(super) fn is_reparse(metadata: &Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub(super) fn names(parent: &File) -> io::Result<Vec<OsString>> {
    let mut buffer = vec![0u64; 8192];
    let mut class = FileIdBothDirectoryRestartInfo;
    let mut names = Vec::new();
    loop {
        // SAFETY: the aligned initialized buffer is writable for the supplied byte count.
        let success = unsafe {
            GetFileInformationByHandleEx(
                parent.as_raw_handle(),
                class,
                buffer.as_mut_ptr().cast(),
                65536,
            )
        };
        if success == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NO_MORE_FILES.cast_signed()) {
                return Ok(names);
            }
            return Err(error);
        }
        collect_names(&buffer, &mut names)?;
        class = FileIdBothDirectoryInfo;
    }
}

fn collect_names(buffer: &[u64], names: &mut Vec<OsString>) -> io::Result<()> {
    let mut offset = 0;
    loop {
        let (name, next) = directory_entry(buffer, offset)?;
        if name != "." && name != ".." {
            names.push(name);
        }
        if next == 0 {
            return Ok(());
        }
        offset += next;
    }
}

pub(super) fn directory_entry(buffer: &[u64], offset: usize) -> io::Result<(OsString, usize)> {
    let bytes = size_of_val(buffer);
    if offset + size_of::<FILE_ID_BOTH_DIR_INFO>() > bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid directory record",
        ));
    }
    // SAFETY: the header fits in initialized storage; unaligned reads avoid alignment assumptions.
    let entry = unsafe {
        buffer
            .as_ptr()
            .cast::<u8>()
            .add(offset)
            .cast::<FILE_ID_BOTH_DIR_INFO>()
            .read_unaligned()
    };
    let start = offset + offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
    let length = entry.FileNameLength as usize;
    if length % 2 != 0 || length > bytes - start {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid directory name",
        ));
    }
    let mut wide = Vec::with_capacity(length / 2);
    for index in 0..length / 2 {
        // SAFETY: every two-byte name unit fits in the validated record buffer.
        wide.push(unsafe {
            buffer
                .as_ptr()
                .cast::<u8>()
                .add(start + index * 2)
                .cast::<u16>()
                .read_unaligned()
        });
    }
    let next = entry.NextEntryOffset as usize;
    if next != 0
        && (next < offset_of!(FILE_ID_BOTH_DIR_INFO, FileName) + length || next > bytes - offset)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid directory offset",
        ));
    }
    Ok((OsString::from_wide(&wide), next))
}
