use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use rustix::fs::{open, openat, statat, AtFlags, Dir, FileType, Mode, OFlags};

const FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::CLOEXEC)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK);

pub(super) fn open_root(path: &Path) -> io::Result<File> {
    Ok(File::from(open(path, FLAGS, Mode::empty())?))
}

pub(super) fn child(parent: &File, name: &OsStr) -> io::Result<File> {
    let metadata = statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
    let kind = FileType::from_raw_mode(metadata.st_mode);
    if kind != FileType::RegularFile && kind != FileType::Directory {
        return Err(super::unsafe_entry());
    }
    match openat(parent, name, FLAGS, Mode::empty()) {
        Ok(fd) => Ok(File::from(fd)),
        Err(rustix::io::Errno::LOOP | rustix::io::Errno::NOTDIR) => Err(super::unsafe_entry()),
        Err(error) => Err(error.into()),
    }
}

pub(super) const fn is_reparse(_metadata: &Metadata) -> bool {
    false
}

pub(super) fn names(parent: &File) -> io::Result<Vec<OsString>> {
    let mut names = Vec::new();
    for entry in Dir::read_from(parent)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name != b"." && name != b".." {
            names.push(OsStr::from_bytes(name).to_os_string());
        }
    }
    Ok(names)
}
