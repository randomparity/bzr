//! Handle-based read-only access to installed skill entries.
use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::io::{self, Read as _};
use std::path::{Component, Path, PathBuf};

#[cfg(unix)]
#[path = "reader_unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "reader_windows.rs"]
mod platform;

pub(super) struct Reader(File);

impl Reader {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected absolute path",
            ));
        }
        #[cfg(windows)]
        let path = std::path::absolute(path)?;
        #[cfg(windows)]
        let path = path.as_path();
        let mut anchor = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Prefix(_) | Component::RootDir => anchor.push(component),
                Component::CurDir | Component::ParentDir | Component::Normal(_) => break,
            }
        }
        let mut reader = Self::checked(platform::open_root(&anchor)?)?;
        for component in path.components() {
            match component {
                Component::Normal(name) => reader = reader.child(name)?,
                Component::ParentDir => reader = reader.child(OsStr::new(".."))?,
                Component::Prefix(_) | Component::RootDir | Component::CurDir => {}
            }
        }
        Ok(reader)
    }

    #[cfg(test)]
    pub(super) fn from_file(file: File) -> io::Result<Self> {
        Self::checked(file)
    }

    fn checked(file: File) -> io::Result<Self> {
        let metadata = file.metadata()?;
        if platform::is_reparse(&metadata) || (!metadata.is_dir() && !metadata.is_file()) {
            return Err(unsafe_entry());
        }
        Ok(Self(file))
    }

    pub(super) fn child(&self, name: &OsStr) -> io::Result<Self> {
        if name != ".." && Path::new(name).file_name() != Some(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected one component",
            ));
        }
        if !self.metadata()?.is_dir() {
            return Err(unsafe_entry());
        }
        let file = platform::child(&self.0, name).map_err(mark_missing_lookup)?;
        Self::checked(file)
    }

    pub(super) fn metadata(&self) -> io::Result<Metadata> {
        self.0.metadata()
    }

    pub(super) fn names(&self) -> io::Result<Vec<OsString>> {
        let mut names = platform::names(&self.0)?;
        names.sort();
        Ok(names)
    }

    pub(super) fn read_limited(&self, limit: u64) -> io::Result<Vec<u8>> {
        if !self.metadata()?.is_file() {
            return Err(unsafe_entry());
        }
        let mut bytes = Vec::new();
        (&self.0).take(limit).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

#[derive(Debug)]
struct UnsafeEntry;
impl std::fmt::Display for UnsafeEntry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("linked or unsupported skill entry")
    }
}
impl std::error::Error for UnsafeEntry {}

pub(super) fn unsafe_entry() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, UnsafeEntry)
}

pub(super) fn is_unsafe(error: &io::Error) -> bool {
    let Some(cause) = error.get_ref() else {
        return false;
    };
    cause.is::<UnsafeEntry>()
}

#[derive(Debug)]
struct MissingEntry(io::Error);

impl std::fmt::Display for MissingEntry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, formatter)
    }
}
impl std::error::Error for MissingEntry {}

fn mark_missing_lookup(error: io::Error) -> io::Error {
    #[cfg(unix)]
    let missing = error.raw_os_error() == Some(rustix::io::Errno::NOENT.raw_os_error());
    #[cfg(windows)]
    let missing = {
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
        let code = error.raw_os_error();
        code == Some(ERROR_FILE_NOT_FOUND.cast_signed())
            || code == Some(ERROR_PATH_NOT_FOUND.cast_signed())
    };
    if missing {
        io::Error::new(io::ErrorKind::NotFound, MissingEntry(error))
    } else {
        error
    }
}

pub(super) fn is_missing(error: &io::Error) -> bool {
    let Some(cause) = error.get_ref() else {
        return false;
    };
    cause.is::<MissingEntry>()
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
