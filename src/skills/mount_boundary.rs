//! Find storage mounted below a managed skill directory (ADR 0149).
//!
//! Cleanup owns the entries on the root's own mount. Linux also consults the mount
//! table, which lists same-filesystem bind mounts whose device ID matches the root.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The first entry at or below `root` that another mount owns, or `None` when the
/// tree is mount-free. An error means ownership could not be established.
pub(super) fn find(root: &Path) -> io::Result<Option<PathBuf>> {
    #[cfg(target_os = "linux")]
    {
        // The kernel escapes only four bytes, so a mount point anywhere may be non-UTF-8.
        let table = fs::read("/proc/self/mountinfo")?;
        if let Some(point) = mount_point_under(&table, &fs::canonicalize(root)?) {
            return Ok(Some(point));
        }
    }
    let root_metadata = fs::symlink_metadata(root)?;
    walk(root, &mut |entry| crosses(&root_metadata, entry))
}

/// Visit every entry below `root` without following links, returning the first one
/// `boundary` accepts. Directories that are not boundaries are descended into.
fn walk(
    root: &Path,
    boundary: &mut impl FnMut(&fs::Metadata) -> bool,
) -> io::Result<Option<PathBuf>> {
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let path = entry?.path();
            let metadata = fs::symlink_metadata(&path)?;
            if boundary(&metadata) {
                return Ok(Some(path));
            }
            if metadata.is_dir() {
                pending.push(path);
            }
        }
    }
    Ok(None)
}

#[cfg(unix)]
fn crosses(root: &fs::Metadata, entry: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    entry.is_dir() && entry.dev() != root.dev()
}

// A volume mounted in a folder is a directory reparse point. Junctions and directory
// links share the attribute and are treated the same without reading the reparse tag.
#[cfg(windows)]
fn crosses(_root: &fs::Metadata, entry: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    };
    let attributes = entry.file_attributes();
    attributes & FILE_ATTRIBUTE_DIRECTORY != 0 && attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(any(unix, windows)))]
fn crosses(_root: &fs::Metadata, _entry: &fs::Metadata) -> bool {
    false
}

/// The first mount point in a `mountinfo` table at or below `root`.
#[cfg(all(unix, any(target_os = "linux", test)))]
fn mount_point_under(table: &[u8], root: &Path) -> Option<PathBuf> {
    table
        .split(|byte| *byte == b'\n')
        .filter_map(|line| line.split(|byte| *byte == b' ').nth(4))
        .map(decode_mount_path)
        .find(|point| point.starts_with(root))
}

/// Undo `mountinfo`'s three-digit octal escapes for space, tab, newline and backslash.
#[cfg(all(unix, any(target_os = "linux", test)))]
fn decode_mount_path(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStringExt as _;
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escape = bytes.get(index + 1..index + 4).filter(|digits| {
            bytes[index] == b'\\' && digits.iter().all(|digit| (b'0'..=b'7').contains(digit))
        });
        if let Some(digits) = escape {
            let value = digits
                .iter()
                .fold(0u32, |value, digit| value * 8 + u32::from(digit - b'0'));
            decoded.push(u8::try_from(value).unwrap_or(b'?'));
            index += 4;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    PathBuf::from(std::ffi::OsString::from_vec(decoded))
}

#[cfg(test)]
#[path = "mount_boundary_tests.rs"]
mod tests;
